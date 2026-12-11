//! Servicio de historial para el worker de la aplicación.
//!
//! Este módulo es el puente entre [`crate::history`] y la app. No implementa un
//! formato nuevo, no toca el portapapeles, no toca el almacén del lote y no
//! modifica originales: delega cada operación en `History` y añade las
//! garantías que necesita un worker de aplicación.
//!
//! # Modelo de uso
//!
//! - [`HistoryService`] es `Send`: se crea con [`HistoryService::open`] y puede
//!   moverse a un hilo worker. La UI no debe llamar a `History` directamente.
//! - Solo puede existir **un servicio vivo por raíz** en este proceso. Abrir
//!   dos veces la misma raíz devuelve [`HistoryRuntimeError::AlreadyOpen`].
//!   Esa exclusividad es lo que permite que los leases de limpieza cubran
//!   todas las lecturas de la app: dos instancias de `History` tendrían dos
//!   registros de leases distintos y la limpieza de una no vería la otra.
//! - La exclusividad se mantiene mientras exista el servicio **o cualquier
//!   [`HistoryLease`] emitido por él**. Soltar el servicio con un lease vivo
//!   deja la raíz reservada hasta que el lease se libere; es intencionado.
//! - Cada lease es un contador por id: varios componentes (fijada,
//!   transferencia…) pueden proteger el mismo id a la vez y solo se libera la
//!   protección cuando el último lease del id desaparece (RAII).
//!
//! # Importación
//!
//! [`HistoryService::import_png`] es la escritura del servicio: copia bytes
//! PNG verificados y no deshace nada si falla. El PNG original del lote, la
//! publicación del portapapeles y cualquier exportación quedan intactos.
//!
//! # Búsqueda y restauración
//!
//! [`HistoryService::search`] filtra la vista verificada con
//! [`HistoryFilter`] y una consulta de texto (id, nombre de origen o
//! dimensiones) en una sola pasada, de más reciente a más antigua; las
//! entradas dañadas se omiten sin impedir que el resto aparezca.
//!
//! [`HistoryService::restore_bytes`] (todo o nada) y
//! [`HistoryService::restore_report`] (tolerante) devuelven bytes y rutas
//! verificados de ids concretos, en el orden exacto de la lista pedida,
//! listos para `Store::import_png` + `Batch::adopt`. Restaurar solo lee: no
//! mueve, reescribe ni borra la copia gestionada y no altera leases; la UI
//! debe adquirir `UsageKind::Transfer`/`Batch` si quiere protegerla.
//!
//! # Limpieza conservadora
//!
//! La limpieza es siempre en dos fases y nunca automática:
//!
//! 1. [`HistoryService::preview_delete`] o [`HistoryService::preview_cleanup`]
//!    calculan un `CleanupPlan` sin mutar nada y emiten una vista previa
//!    (ticket) de un solo uso.
//! 2. [`HistoryService::execute_cleanup`] exige además un
//!    `ConfirmExplicitDeletion` del llamador. Un plan que no fue emitido por
//!    este servicio, o cuya vista previa ya se consumió, es rechazado.
//!
//! Cualquier mutación (importar, reparar, ejecutar una limpieza) invalida las
//! vistas previas pendientes. La política [`RetentionPolicy`] conserva siempre
//! al menos la copia más reciente y no selecciona nada por defecto. Los ids con
//! lease activo quedan protegidos en la vista previa **y** se vuelven a
//! comprobar al ejecutar, también si el lease se adquirió después.
//!
//! La limpieza nunca puede tocar nada fuera de `images/<id>.png` y
//! `metadata/<id>.meta` de esta raíz: originales, archivos del lote o del
//! portapapeles, exportaciones del usuario, archivos desconocidos y otras
//! raíces quedan fuera por construcción de `History`. El servicio añade la
//! obligación de declarar como «en uso» lo que la app esté leyendo; ver
//! [`UsageKind`].
//!
//! # Límites
//!
//! Los leases coordinan solo llamadores de este proceso a través de este
//! servicio. No descubren otros procesos, archivos mapeados ni lectores que no
//! cooperen. La eliminación sigue siendo un `remove_file` conservador: si el
//! sistema la bloquea, falla y el archivo permanece.

#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "API del servicio de historial ejercitada por las pruebas; la UI usa un subconjunto"
    )
)]
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Component, Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use crate::{
    history::{
        CleanupPlan, CleanupPolicy, CleanupReport, ConfirmExplicitDeletion, History, HistoryEntry,
        HistoryError, LeaseGuard, RecoveryReport, ScanIssue,
    },
    preferences::HistoryRetention,
};

/// Copias más recientes que la política de retención protege como mínimo.
pub const MIN_KEEP_LATEST: usize = 1;

/// Milisegundos de un día: conversión de `HistoryRetention::max_age_days`.
pub const DAY_MS: u64 = 24 * 60 * 60 * 1_000;

/// Bytes de un mebibyte: conversión de `HistoryRetention::max_total_mb`.
pub const MIB: u64 = 1024 * 1024;

/// Raíces de historial vivas en este proceso. Evita dos servicios con
/// registros de leases separados sobre la misma raíz.
static OPEN_ROOTS: LazyLock<Mutex<BTreeSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(BTreeSet::new()));

/// Servicio `Send` que envuelve un [`History`] para el worker de la app.
///
/// Mantiene la exclusividad de la raíz, los leases de uso y las vistas previas
/// de limpieza. No crea hilos ni temporizadores: el worker lo llama cuando la
/// app se lo pide.
pub struct HistoryService {
    history: History,
    leases: Arc<LeaseRegistry>,
    tickets: BTreeSet<u64>,
    next_ticket: u64,
}

impl HistoryService {
    /// Abre (o inicializa) el historial en `root`.
    ///
    /// La raíz no puede solaparse con `Capturador/Clipboard` ni ser un enlace;
    /// las comprobaciones las hace `History::open`. Además, esta llamada
    /// reserva la raíz para este proceso.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, HistoryRuntimeError> {
        let claim = RootClaim::acquire(root.as_ref())?;
        let history = History::open(root.as_ref()).map_err(HistoryRuntimeError::History)?;
        Ok(Self {
            history,
            leases: Arc::new(LeaseRegistry {
                _claim: claim,
                slots: Mutex::new(BTreeMap::new()),
            }),
            tickets: BTreeSet::new(),
            next_ticket: 1,
        })
    }

    /// Raíz normalizada del historial.
    pub fn root(&self) -> &Path {
        self.history.root()
    }

    /// Entradas verificadas en orden de id ascendente.
    pub fn list(&self) -> Result<Vec<HistoryEntry>, HistoryRuntimeError> {
        Ok(self.history.list()?)
    }

    /// Entradas verificadas de más reciente a más antigua, para la UI.
    pub fn list_newest_first(&self) -> Result<Vec<HistoryEntry>, HistoryRuntimeError> {
        let mut entries = self.list()?;
        entries.sort_by_key(|entry| Reverse((entry.created_unix_ms, entry.id)));
        Ok(entries)
    }

    /// Foto de solo lectura para la vista del historial.
    ///
    /// Combina cada entrada verificada con la ruta de su copia gestionada y
    /// las ordena de más reciente a más antigua. Una entrada dañada, ausente o
    /// desconocida se informa en [`HistoryView::issues`] sin impedir que el
    /// resto del historial se liste: solo falla un problema estructural de la
    /// raíz (enlace, marcador no soportado, E/S del directorio).
    pub fn view(&self) -> Result<HistoryView, HistoryRuntimeError> {
        let report = self.history.scan()?;
        let mut items = Vec::with_capacity(report.entries.len());
        for entry in report.entries {
            let png_path = self.history.png_path(entry.id)?;
            items.push(HistoryItem { entry, png_path });
        }
        items.sort_by_key(|item| Reverse((item.entry.created_unix_ms, item.entry.id)));
        Ok(HistoryView {
            items,
            issues: report.issues,
        })
    }

    /// Entrada intacta concreta (metadatos + ruta), de forma tolerante:
    /// devuelve `Ok(None)` si el id no existe o su copia/sidecar no verifica
    /// (faltante, corrupta, truncada o con checksum distinto). Un problema de
    /// seguridad de la raíz, una versión no soportada o un fallo de E/S se
    /// propaga como error.
    pub fn item(&self, id: u64) -> Result<Option<HistoryItem>, HistoryRuntimeError> {
        match self.history.read_metadata(id) {
            Ok(entry) => Ok(Some(HistoryItem {
                png_path: self.history.png_path(id)?,
                entry,
            })),
            Err(HistoryError::NotFound { .. } | HistoryError::Corrupt { .. }) => Ok(None),
            Err(error) => Err(HistoryRuntimeError::History(error)),
        }
    }

    /// Búsqueda y filtros sobre el historial verificado, de más reciente a
    /// más antigua.
    ///
    /// Hace **un único** `scan()` (una pasada para leer y verificar índice,
    /// sidecars y estructura de los PNG, sin decodificar píxeles ni releer los
    /// que no cambiaron) y filtra en memoria: no hay E/S adicional por
    /// entrada ni una lectura por resultado. Las entradas dañadas, ausentes o
    /// desconocidas se omiten igual que en [`Self::view`] y no hacen fallar al
    /// resto; solo un problema estructural de la raíz (enlace, marcador no
    /// soportado, E/S del directorio) se propaga.
    ///
    /// `query` vacía (o solo espacios) coincide con todo. Si no lo está, se
    /// compara en minúsculas contra el nombre de origen (subcadena), contra el
    /// id decimal (igualdad exacta cuando la consulta es solo dígitos) y
    /// contra las dimensiones, que deben coincidir exactamente en alguna de
    /// las formas `anchoxalto`, `ancho×alto` o `ancho alto`.
    /// `filter` se aplica antes de ordenar. El orden final es
    /// `(created_unix_ms, id)` descendente, el mismo de [`Self::view`].
    pub fn search(
        &self,
        query: &str,
        filter: &HistoryFilter,
    ) -> Result<Vec<HistoryEntry>, HistoryRuntimeError> {
        let report = self.history.scan()?;
        let query = query.trim().to_lowercase();
        let mut entries: Vec<HistoryEntry> = report
            .entries
            .into_iter()
            .filter(|entry| filter.matches(entry) && entry_matches_query(entry, &query))
            .collect();
        entries.sort_by_key(|entry| Reverse((entry.created_unix_ms, entry.id)));
        Ok(entries)
    }

    /// Lee y verifica las copias de `ids` y las devuelve **en el orden exacto
    /// de la lista dada**, listas para que la UI las copie al lote con
    /// [`crate::batch::Store::import_png`].
    ///
    /// Cada elemento incluye los metadatos verificados, la ruta gestionada
    /// (`images/<id>.png`, derivada sin E/S) y los bytes PNG verificados
    /// (firma, estructura, longitud, dimensiones y CRC-32 del sidecar). No se
    /// mueve, reescribe, renombra ni borra nada del historial: restaurar es
    /// solo leer. Tampoco adquiere ni libera leases; si la UI necesita
    /// proteger esos ids de una limpieza concurrente en este proceso, debe
    /// pedir [`Self::lease_many`] y mantener los leases vivos durante la
    /// restauración.
    ///
    /// Es todo o nada: si un id no existe, está dañado o cambia entre la
    /// verificación de metadatos y la de bytes, devuelve
    /// [`HistoryRuntimeError::RestoreFailed`] con su posición en la lista y no
    /// entrega resultados parciales. Para continuar tras un fallo, usar
    /// [`Self::restore_report`]. La lista puede repetir ids y cada aparición
    /// se restaura en su posición.
    ///
    /// Conserva en memoria todos los bytes restaurados hasta devolver; para
    /// selecciones grandes usar [`Self::restore_stream`], que los libera
    /// entrada a entrada.
    pub fn restore_bytes(&self, ids: &[u64]) -> Result<Vec<RestoredCapture>, HistoryRuntimeError> {
        let mut restored = Vec::with_capacity(ids.len());
        for (index, id) in ids.iter().copied().enumerate() {
            let capture = self
                .restore_one(id)
                .map_err(|error| HistoryRuntimeError::RestoreFailed { id, index, error })?;
            restored.push(capture);
        }
        Ok(restored)
    }

    /// Variante tolerante de [`Self::restore_bytes`]: intenta todos los ids en
    /// orden y separa los restaurados de los fallidos, sin detenerse en el
    /// primero ni deshacer lecturas. El orden de `restored` es el de la lista
    /// original, omitiendo los fallidos.
    ///
    /// También acumula los bytes restaurados; para grandes selecciones usar
    /// [`Self::restore_stream`].
    pub fn restore_report(&self, ids: &[u64]) -> RestoreReport {
        let mut report = RestoreReport::default();
        for (index, id) in ids.iter().copied().enumerate() {
            match self.restore_one(id) {
                Ok(capture) => report.restored.push(capture),
                Err(error) => report.failed.push(RestoreFailure { id, index, error }),
            }
        }
        report
    }

    /// Restauración en streaming: cada copia verificada se entrega al
    /// consumidor y se libera antes de leer la siguiente, así el pico de
    /// memoria es como mucho un PNG. El orden es el de `ids` y un fallo no
    /// detiene al resto.
    ///
    /// El consumidor decide qué hacer con cada captura (por ejemplo,
    /// importarla al lote y quedarse solo con el `Capture` resultante). El
    /// resumen no retiene bytes: solo ids entregados y fallos de verificación.
    pub fn restore_stream<F>(&self, ids: &[u64], mut consume: F) -> RestoreSummary
    where
        F: FnMut(RestoredCapture),
    {
        let mut summary = RestoreSummary::default();
        for (index, id) in ids.iter().copied().enumerate() {
            match self.restore_one(id) {
                Ok(capture) => {
                    summary.restored_ids.push(id);
                    consume(capture);
                }
                Err(error) => summary.failed.push(RestoreFailure { id, index, error }),
            }
        }
        summary
    }

    fn restore_one(&self, id: u64) -> Result<RestoredCapture, HistoryError> {
        // Ambas lecturas verifican de forma independiente (sidecar/PNG); no
        // son una instantánea atómica, pero ningún resultado se entrega sin
        // verificar ni se escribe nada.
        let entry = self.history.read_metadata(id)?;
        let bytes = self.history.read_png(id)?;
        Ok(RestoredCapture {
            png_path: self.history.png_path(id)?,
            entry,
            bytes,
        })
    }

    /// Ruta de la copia de historial para un id; no lee ni escribe.
    pub fn png_path(&self, id: u64) -> Result<PathBuf, HistoryRuntimeError> {
        Ok(self.history.png_path(id)?)
    }

    /// Lee y verifica una copia de historial. No repara ni borra.
    pub fn read_png(&self, id: u64) -> Result<Vec<u8>, HistoryRuntimeError> {
        Ok(self.history.read_png(id)?)
    }

    /// Reconstruye solo los datos derivados (sidecars/índice) de PNGs intactos.
    /// Nunca elimina ni cuarentena archivos; informa lo irrecuperable.
    pub fn repair(&mut self) -> Result<RecoveryReport, HistoryRuntimeError> {
        let report = self.history.recover()?;
        self.invalidate_previews();
        Ok(report)
    }

    /// Copia un PNG elegido explícitamente. El origen no se toca.
    pub fn import_png(
        &mut self,
        source: impl AsRef<Path>,
    ) -> Result<HistoryEntry, HistoryRuntimeError> {
        let entry = self.history.import_png(source.as_ref())?;
        self.invalidate_previews();
        Ok(entry)
    }

    /// Protege un id mientras dure el uso declarado en `usage`.
    ///
    /// La protección se libera al soltar el [`HistoryLease`] (RAII). Varios
    /// leases sobre el mismo id se cuentan por separado. Mantener el lease
    /// vivo mientras se lee, edita, fija, copia o exporta la copia es lo que
    /// impide que una limpieza la seleccione. El id no necesita existir aún;
    /// la ejecución de la limpieza vuelve a comprobar validez y checksum.
    pub fn lease(&self, id: u64, usage: UsageKind) -> Result<HistoryLease, HistoryRuntimeError> {
        self.leases.acquire(id, &self.history)?;
        Ok(HistoryLease {
            id,
            usage,
            registry: Arc::clone(&self.leases),
        })
    }

    /// Previsualiza el borrado explícito de ids concretos. No muta nada.
    pub fn preview_delete(&mut self, ids: &[u64]) -> Result<CleanupPreview, HistoryRuntimeError> {
        let plan = self.history.preview_delete(ids)?;
        Ok(self.issue(plan))
    }

    /// Previsualiza la retención según `policy`. No muta nada y exige al menos
    /// una copia reciente protegida (ver [`RetentionPolicy`]).
    pub fn preview_cleanup(
        &mut self,
        policy: RetentionPolicy,
    ) -> Result<CleanupPreview, HistoryRuntimeError> {
        let plan = self.history.plan_cleanup(policy.cleanup_policy())?;
        Ok(self.issue(plan))
    }

    /// Previsualiza la retención configurada del historial.
    ///
    /// Es la llamada que debe usar la UI cuando no hay una selección explícita:
    /// convierte `HistoryRetention` (días, entradas, MiB y conservar las N más
    /// recientes) con [`RetentionPolicy::from_history_retention`] y delega en
    /// [`Self::preview_cleanup`]. No borra nada: la confirmación explícita sigue
    /// siendo [`Self::execute_cleanup`].
    ///
    /// Las capturas fijadas o del lote activo se protegen con leases
    /// (`UsageKind::Pin`, `UsageKind::Batch`) mantenidos por quien las usa.
    pub fn preview_retention(
        &mut self,
        retention: HistoryRetention,
    ) -> Result<CleanupPreview, HistoryRuntimeError> {
        self.preview_cleanup(RetentionPolicy::from_history_retention(retention))
    }

    /// Ejecuta una vista previa emitida por este servicio.
    ///
    /// Requiere `confirmation` explícita. La vista previa es de un solo uso:
    /// ejecutar cualquier limpieza invalida además las demás pendientes. Los
    /// leases se vuelven a comprobar dentro de `History` justo antes de borrar.
    pub fn execute_cleanup(
        &mut self,
        preview: CleanupPreview,
        confirmation: ConfirmExplicitDeletion,
    ) -> Result<CleanupReport, HistoryRuntimeError> {
        let CleanupPreview { plan, ticket } = preview;
        if plan.root != *self.history.root() {
            return Err(HistoryRuntimeError::History(
                HistoryError::CleanupRejected {
                    reason: "la vista previa pertenece a otra raíz de historial".into(),
                },
            ));
        }
        if !self.tickets.remove(&ticket) {
            return Err(HistoryRuntimeError::PreviewNotIssued { ticket });
        }
        // Cualquier ejecución cambia el historial; las demás vistas previas
        // quedan obsoletas para este servicio.
        self.invalidate_previews();
        Ok(self.history.execute_cleanup(plan, confirmation)?)
    }

    fn issue(&mut self, plan: CleanupPlan) -> CleanupPreview {
        let ticket = self.next_ticket;
        // Saturar en `u64::MAX` requeriría 2^64 vistas previas; el ticket se
        // reutilizaría solo en ese caso inalcanzable.
        self.next_ticket = self.next_ticket.saturating_add(1);
        self.tickets.insert(ticket);
        CleanupPreview { plan, ticket }
    }

    fn invalidate_previews(&mut self) {
        self.tickets.clear();
    }
}

impl fmt::Debug for HistoryService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryService")
            .field("root", &self.history.root())
            .field("pending_previews", &self.tickets.len())
            .finish_non_exhaustive()
    }
}

/// Una entrada intacta del historial tal como la consume la UI: metadatos
/// verificados, id estable y ruta de la copia gestionada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryItem {
    pub entry: HistoryEntry,
    /// Ruta absoluta dentro de la raíz (`images/<id>.png`).
    pub png_path: PathBuf,
}

impl HistoryItem {
    pub fn id(&self) -> u64 {
        self.entry.id
    }

    pub fn created_unix_ms(&self) -> u64 {
        self.entry.created_unix_ms
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.entry.width, self.entry.height)
    }

    pub fn bytes(&self) -> u64 {
        self.entry.bytes
    }

    pub fn origin_name(&self) -> &str {
        &self.entry.origin_name
    }

    /// Ruta de la copia gestionada; sirve para exportar con
    /// `batch::save_one` o para abrir la imagen bajo un lease.
    pub fn png_path(&self) -> &Path {
        &self.png_path
    }
}

/// Foto de solo lectura del historial para listar, seleccionar y recuperar.
///
/// `items` contiene solo entradas que verifican (sidecar, cabecera y
/// estructura PNG; el checksum completo se contrasta cuando ya se calculó y se
/// reverifica al leer/restaurar); `issues` conserva el diagnóstico de las que
/// no, sin descartar el resto.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HistoryView {
    /// Entradas intactas, de más reciente a más antigua.
    pub items: Vec<HistoryItem>,
    /// Entradas dañadas, ausentes o desconocidas; nunca son objetivos de
    /// limpieza automática.
    pub issues: Vec<ScanIssue>,
}

impl HistoryView {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `true` si hay algo que el usuario debería revisar/reparar.
    pub fn has_damage(&self) -> bool {
        !self.issues.is_empty()
    }

    pub fn total_bytes(&self) -> u64 {
        self.items
            .iter()
            .map(|item| item.entry.bytes)
            .fold(0_u64, u64::saturating_add)
    }

    /// Ids intactos en el mismo orden que [`Self::items`].
    pub fn ids(&self) -> Vec<u64> {
        self.items.iter().map(HistoryItem::id).collect()
    }

    pub fn find(&self, id: u64) -> Option<&HistoryItem> {
        self.items.iter().find(|item| item.entry.id == id)
    }

    pub fn newest(&self) -> Option<&HistoryItem> {
        self.items.first()
    }
}

/// Filtros numéricos opcionales para [`HistoryService::search`].
///
/// Todos los campos son `None` por defecto: un `HistoryFilter::default()` no
/// descarta nada. Los límites son **inclusivos** (`>=`/`<=`). El filtro se
/// evalúa solo con los metadatos verificados del `scan`, sin leer cada PNG.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    /// Ancho mínimo en píxeles.
    pub min_width: Option<u32>,
    /// Alto mínimo en píxeles.
    pub min_height: Option<u32>,
    /// Fecha de creación mínima, en milisegundos Unix (incluida).
    pub since_unix_ms: Option<u64>,
    /// Fecha de creación máxima, en milisegundos Unix (incluida).
    pub until_unix_ms: Option<u64>,
    /// Tamaño mínimo del PNG en bytes (incluido).
    pub min_bytes: Option<u64>,
}

impl HistoryFilter {
    /// `true` si ningún criterio está activo.
    pub fn is_active(&self) -> bool {
        self.min_width.is_some()
            || self.min_height.is_some()
            || self.since_unix_ms.is_some()
            || self.until_unix_ms.is_some()
            || self.min_bytes.is_some()
    }

    /// `true` si `entry` satisface todos los criterios activos.
    pub fn matches(&self, entry: &HistoryEntry) -> bool {
        self.min_width.is_none_or(|min| entry.width >= min)
            && self.min_height.is_none_or(|min| entry.height >= min)
            && self
                .since_unix_ms
                .is_none_or(|since| entry.created_unix_ms >= since)
            && self
                .until_unix_ms
                .is_none_or(|until| entry.created_unix_ms <= until)
            && self.min_bytes.is_none_or(|min| entry.bytes >= min)
    }

    pub fn with_min_width(mut self, min_width: u32) -> Self {
        self.min_width = Some(min_width);
        self
    }

    pub fn with_min_height(mut self, min_height: u32) -> Self {
        self.min_height = Some(min_height);
        self
    }

    pub fn with_since_unix_ms(mut self, since_unix_ms: u64) -> Self {
        self.since_unix_ms = Some(since_unix_ms);
        self
    }

    pub fn with_until_unix_ms(mut self, until_unix_ms: u64) -> Self {
        self.until_unix_ms = Some(until_unix_ms);
        self
    }

    pub fn with_min_bytes(mut self, min_bytes: u64) -> Self {
        self.min_bytes = Some(min_bytes);
        self
    }
}

/// Copia de historial verificada y lista para incorporar al lote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoredCapture {
    /// Metadatos verificados de la copia (`id` es el id de historial).
    pub entry: HistoryEntry,
    /// Ruta gestionada `images/<id>.png`; no se lee ni modifica al restaurar.
    pub png_path: PathBuf,
    /// Bytes PNG verificados, idénticos a los de la copia gestionada.
    pub bytes: Vec<u8>,
}

impl RestoredCapture {
    pub fn id(&self) -> u64 {
        self.entry.id
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.entry.width, self.entry.height)
    }

    pub fn png_path(&self) -> &Path {
        &self.png_path
    }
}

/// Resultado de [`HistoryService::restore_report`].
#[derive(Debug, Default)]
pub struct RestoreReport {
    /// Copias restauradas, en el orden de la lista de ids solicitada.
    pub restored: Vec<RestoredCapture>,
    /// Ids que no se pudieron verificar, con su posición original.
    pub failed: Vec<RestoreFailure>,
}

impl RestoreReport {
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty()
    }

    pub fn total(&self) -> usize {
        self.restored.len() + self.failed.len()
    }

    /// Ids restaurados, en orden.
    pub fn ids(&self) -> Vec<u64> {
        self.restored.iter().map(RestoredCapture::id).collect()
    }
}

/// Resumen de una restauración en streaming: ids entregados al consumidor y
/// fallos de verificación, sin retener ningún byte PNG.
#[derive(Debug, Default)]
pub struct RestoreSummary {
    /// Ids cuya copia verificó y se entregó al consumidor, en orden.
    pub restored_ids: Vec<u64>,
    /// Ids que no se pudieron verificar, con su posición original.
    pub failed: Vec<RestoreFailure>,
}

impl RestoreSummary {
    pub fn is_complete(&self) -> bool {
        self.failed.is_empty()
    }

    pub fn total(&self) -> usize {
        self.restored_ids.len() + self.failed.len()
    }
}

/// Un id de restauración que no verificó.
#[derive(Debug)]
pub struct RestoreFailure {
    pub id: u64,
    /// Posición en la lista de ids solicitada (0-based).
    pub index: usize,
    pub error: HistoryError,
}

/// Uso declarado por la app para un id del historial.
///
/// La limpieza conservadora no puede adivinar qué está usando la app; cada
/// lector debe adquirir un lease con el motivo correcto y mantenerlo vivo
/// mientras use la copia.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UsageKind {
    /// Elemento referenciado por el lote actual.
    Batch,
    /// Mostrado en una ventana fijada.
    Pin,
}

impl UsageKind {
    /// Etiqueta estable en español para mensajes de UI o registro local.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Batch => "lote",
            Self::Pin => "fijada",
        }
    }
}

impl fmt::Display for UsageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Lease RAII de un id del historial. `Send` para que la UI pueda conservarlo
/// mientras el worker sigue vivo.
pub struct HistoryLease {
    id: u64,
    usage: UsageKind,
    registry: Arc<LeaseRegistry>,
}

impl HistoryLease {}

impl fmt::Debug for HistoryLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryLease")
            .field("id", &self.id)
            .field("usage", &self.usage)
            .finish_non_exhaustive()
    }
}

impl Drop for HistoryLease {
    fn drop(&mut self) {
        self.registry.release(self.id);
    }
}

/// Política de retención del servicio.
///
/// Por defecto no selecciona nada ([`Self::disabled`]) y siempre protege al
/// menos la copia verificada más reciente: aunque el llamador pida
/// `keep_latest = 0`, la conversión a `CleanupPolicy` lo eleva a
/// [`MIN_KEEP_LATEST`]. Para borrar ids concretos, usar
/// [`HistoryService::preview_delete`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetentionPolicy {
    /// Selecciona copias con al menos esta antigüedad.
    pub max_age_ms: Option<u64>,
    /// Retiene como máximo esta cantidad de copias verificadas (nunca menos
    /// que `keep_latest`).
    pub max_entries: Option<usize>,
    /// Selecciona las copias más antiguas hasta encajar en este presupuesto.
    pub max_total_bytes: Option<u64>,
    /// Copias más recientes siempre protegidas; se eleva a
    /// [`MIN_KEEP_LATEST`] al convertir la política.
    pub keep_latest: usize,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self::disabled()
    }
}

impl RetentionPolicy {
    /// Ningún criterio activo: la vista previa queda vacía.
    pub fn disabled() -> Self {
        Self {
            max_age_ms: None,
            max_entries: None,
            max_total_bytes: None,
            keep_latest: MIN_KEEP_LATEST,
        }
    }

    /// Construye la política desde la retención configurada y persistida.
    ///
    /// - `max_age_days` → `max_age_ms` (días × [`DAY_MS`]).
    /// - `max_entries` → `max_entries`.
    /// - `max_total_mb` → `max_total_bytes` (MiB × [`MIB`]).
    /// - `keep_latest` se eleva a [`MIN_KEEP_LATEST`], igual que el resto de
    ///   conversiones.
    pub fn from_history_retention(retention: HistoryRetention) -> Self {
        Self {
            max_age_ms: retention.max_age_days.map(|days| u64::from(days) * DAY_MS),
            max_entries: retention
                .max_entries
                .map(|entries| usize::try_from(entries).unwrap_or(usize::MAX)),
            max_total_bytes: retention.max_total_mb.map(|mb| u64::from(mb) * MIB),
            keep_latest: usize::try_from(retention.keep_latest)
                .unwrap_or(usize::MAX)
                .max(MIN_KEEP_LATEST),
        }
    }

    /// Política equivalente para `History::plan_cleanup`.
    pub fn cleanup_policy(&self) -> CleanupPolicy {
        CleanupPolicy {
            max_age_ms: self.max_age_ms,
            max_entries: self.max_entries,
            max_total_bytes: self.max_total_bytes,
            keep_latest: self.keep_latest.max(MIN_KEEP_LATEST),
        }
    }

    /// `true` si la política no puede seleccionar nada por sí sola.
    pub fn selects_nothing(&self) -> bool {
        self.max_age_ms.is_none() && self.max_entries.is_none() && self.max_total_bytes.is_none()
    }
}

/// Vista previa emitida por el servicio. No autoriza nada por sí sola: hay que
/// pasarla a [`HistoryService::execute_cleanup`] junto con la confirmación
/// explícita.
#[derive(Debug)]
pub struct CleanupPreview {
    plan: CleanupPlan,
    ticket: u64,
}

impl CleanupPreview {
    /// Plan calculado; solo lectura.
    pub fn plan(&self) -> &CleanupPlan {
        &self.plan
    }

    pub fn candidate_ids(&self) -> Vec<u64> {
        self.plan
            .candidates
            .iter()
            .map(|candidate| candidate.id)
            .collect()
    }

    pub fn bytes_to_free(&self) -> u64 {
        self.plan.bytes_to_free
    }

    pub fn is_empty(&self) -> bool {
        self.plan.candidates.is_empty()
    }
}

/// Error del servicio de historial.
#[derive(Debug)]
pub enum HistoryRuntimeError {
    /// Error propagado de `History`.
    History(HistoryError),
    /// Ya hay un servicio vivo en este proceso para la misma raíz.
    AlreadyOpen { root: PathBuf },
    /// La restauración se detuvo en un id no verificado; no se entrega nada
    /// parcial y no se ha modificado ni borrado ninguna copia.
    RestoreFailed {
        id: u64,
        index: usize,
        error: HistoryError,
    },
    /// El plan no fue emitido por este servicio o ya se consumió.
    PreviewNotIssued { ticket: u64 },
    /// Registro interno de raíces abiertas bloqueado por un pánico.
    LockPoisoned,
}

impl From<HistoryError> for HistoryRuntimeError {
    fn from(error: HistoryError) -> Self {
        Self::History(error)
    }
}

impl fmt::Display for HistoryRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::History(error) => write!(f, "{error}"),
            Self::AlreadyOpen { root } => write!(
                f,
                "el historial {} ya está abierto en este proceso; usa un único servicio por raíz",
                root.display()
            ),
            Self::RestoreFailed { id, index, error } => write!(
                f,
                "no se pudo restaurar el id {id} (posición {index}): {error}"
            ),
            Self::PreviewNotIssued { ticket } => write!(
                f,
                "la vista previa {ticket} no pertenece a este servicio o ya fue consumida"
            ),
            Self::LockPoisoned => write!(
                f,
                "el registro de historiales abiertos está bloqueado por un pánico previo"
            ),
        }
    }
}

impl std::error::Error for HistoryRuntimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::History(error) => Some(error),
            Self::RestoreFailed { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Coincidencia de `query` (ya recortada y en minúsculas) contra los campos
/// visibles de una entrada: id decimal, nombre de origen y dimensiones.
fn entry_matches_query(entry: &HistoryEntry, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let id = entry.id.to_string();
    if query.bytes().all(|byte| byte.is_ascii_digit()) && id == query {
        return true;
    }
    if entry.origin_name.to_lowercase().contains(query) {
        return true;
    }
    let width = entry.width.to_string();
    let height = entry.height.to_string();
    [
        format!("{width}x{height}"),
        format!("{width}×{height}"),
        format!("{width} {height}"),
    ]
    .iter()
    .any(|dimensions| dimensions == query)
}

/// Reserva de una raíz para este servicio. Se libera al soltar el último
/// `Arc` (servicio y leases vivos).
struct RootClaim {
    key: PathBuf,
}

impl RootClaim {
    fn acquire(root: &Path) -> Result<Arc<Self>, HistoryRuntimeError> {
        let key = identity_key(root)?;
        let mut open = OPEN_ROOTS
            .lock()
            .map_err(|_| HistoryRuntimeError::LockPoisoned)?;
        if !open.insert(key.clone()) {
            return Err(HistoryRuntimeError::AlreadyOpen { root: key });
        }
        Ok(Arc::new(Self { key }))
    }
}

impl Drop for RootClaim {
    fn drop(&mut self) {
        if let Ok(mut open) = OPEN_ROOTS.lock() {
            open.remove(&self.key);
        }
    }
}

/// Clave de identidad de la raíz: absoluta, lexicalmente normalizada y, en
/// Windows, insensible a mayúsculas. `History::open` rechaza componentes
/// symlink/junction, así que no hace falta resolver enlaces para evitar
/// aperturas duplicadas.
fn identity_key(root: &Path) -> Result<PathBuf, HistoryRuntimeError> {
    let absolute = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|source| HistoryError::Io {
                path: root.to_path_buf(),
                source,
            })?
            .join(root)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::Normal(value) => normalized.push(value),
        }
    }
    Ok(case_folded(normalized))
}

#[cfg(windows)]
fn case_folded(path: PathBuf) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

#[cfg(not(windows))]
fn case_folded(path: PathBuf) -> PathBuf {
    path
}

/// Guard por id más contador de lectores. El primer lease crea el `LeaseGuard`
/// real en `History`; los siguientes solo incrementan el contador, de modo que
/// soltar un componente no libera la protección de los demás.
struct LeaseSlot {
    /// Se mantiene solo por RAII: al soltarlo se libera el lease en `History`.
    _guard: LeaseGuard,
    holders: usize,
}

struct LeaseRegistry {
    /// Mantiene reservada la raíz mientras queden leases vivos, incluso si el
    /// `HistoryService` ya se soltó.
    _claim: Arc<RootClaim>,
    slots: Mutex<BTreeMap<u64, LeaseSlot>>,
}

impl LeaseRegistry {
    fn acquire(&self, id: u64, history: &History) -> Result<(), HistoryRuntimeError> {
        let mut slots = self
            .slots
            .lock()
            .map_err(|_| HistoryRuntimeError::LockPoisoned)?;
        if let Some(slot) = slots.get_mut(&id) {
            slot.holders = slot.holders.saturating_add(1);
            return Ok(());
        }
        // Mantener el orden de bloqueo registro -> History. Ninguna ruta toma
        // primero el mutex de leases de `History` y luego este registro.
        let guard = history.lease(id)?;
        slots.insert(
            id,
            LeaseSlot {
                _guard: guard,
                holders: 1,
            },
        );
        Ok(())
    }

    fn release(&self, id: u64) {
        let Ok(mut slots) = self.slots.lock() else {
            // Registro envenenado: se conserva la protección hasta que el
            // servicio termine, en vez de liberar un id en uso.
            return;
        };
        let Some(slot) = slots.get_mut(&id) else {
            return;
        };
        slot.holders = slot.holders.saturating_sub(1);
        if slot.holders == 0 {
            // `guard` se suelta con la entrada; eso libera el lease en
            // `History` mientras mantenemos el registro bloqueado.
            slots.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{CleanupBlock, CleanupReason};
    use image::{ExtendedColorType, ImageEncoder};
    use std::{
        fs,
        io::{self, Write},
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Directorio de prueba propio bajo `%TEMP%\opencode`; nunca toca datos
    /// reales del usuario.
    struct TestTemp {
        path: PathBuf,
    }

    impl TestTemp {
        fn new(test_name: &str) -> Self {
            let unique = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let base = std::env::temp_dir().join("opencode");
            fs::create_dir_all(&base).unwrap();
            let path = base.join(format!(
                "capturador-history-runtime-{test_name}-{}-{nanos}-{unique}",
                std::process::id()
            ));
            fs::create_dir(&path).unwrap();
            Self { path }
        }

        fn root(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TestTemp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path); // árbol único de la prueba
        }
    }

    fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let file = fs::File::create(path).unwrap();
        let mut writer = io::BufWriter::new(file);
        image::codecs::png::PngEncoder::new(&mut writer)
            .write_image(rgba, width, height, ExtendedColorType::Rgba8)
            .unwrap();
        writer.flush().unwrap();
    }

    fn service(temp: &TestTemp) -> HistoryService {
        HistoryService::open(temp.root("history")).unwrap()
    }

    fn import(service: &mut HistoryService, temp: &TestTemp, name: &str) -> HistoryEntry {
        let source = temp.root(name);
        write_png(&source, 2, 1, &[1, 2, 3, 255, 4, 5, 6, 255]);
        service.import_png(&source).unwrap()
    }

    /// Importa un PNG sintético con nombre y dimensiones controladas.
    fn import_named(
        service: &mut HistoryService,
        temp: &TestTemp,
        name: &str,
        width: u32,
        height: u32,
    ) -> HistoryEntry {
        let source = temp.root(name);
        let count = usize::try_from(u64::from(width) * u64::from(height)).unwrap();
        let mut rgba = Vec::with_capacity(count * 4);
        for index in 0..count {
            rgba.extend_from_slice(&[(index % 251) as u8, 1, 2, 255]);
        }
        write_png(&source, width, height, &rgba);
        service.import_png(&source).unwrap()
    }

    fn ids(entries: &[HistoryEntry]) -> Vec<u64> {
        entries.iter().map(|entry| entry.id).collect()
    }

    /// Orden esperado de la vista: `(created_unix_ms, id)` descendente.
    fn assert_newest_first(entries: &[HistoryEntry]) {
        assert!(
            entries.windows(2).all(|pair| {
                (pair[0].created_unix_ms, pair[0].id) > (pair[1].created_unix_ms, pair[1].id)
            }),
            "orden inesperado: {:?}",
            ids(entries)
        );
    }

    /// Ids esperados para `filter` calculados con los metadatos reales, de
    /// forma independiente del reloj de la máquina.
    fn expected_ids(entries: &[HistoryEntry], filter: &HistoryFilter) -> Vec<u64> {
        let mut matching: Vec<_> = entries
            .iter()
            .filter(|entry| filter.matches(entry))
            .collect();
        matching.sort_by_key(|entry| Reverse((entry.created_unix_ms, entry.id)));
        matching.iter().map(|entry| entry.id).collect()
    }

    fn assert_send<T: Send>() {}

    #[test]
    fn service_and_lease_are_send() {
        assert_send::<HistoryService>();
        assert_send::<HistoryLease>();
        assert_send::<CleanupPreview>();
        assert_send::<HistoryView>();
        assert_send::<HistoryItem>();
        assert_send::<HistoryFilter>();
        assert_send::<RestoredCapture>();
        assert_send::<RestoreReport>();
    }

    #[test]
    fn view_keeps_intact_entries_when_one_entry_is_corrupt() {
        let temp = TestTemp::new("view-partial");
        let mut service = service(&temp);
        let first = import(&mut service, &temp, "first.png");
        let second = import(&mut service, &temp, "second.png");
        let third = import(&mut service, &temp, "third.png");

        // Corrompe solo el sidecar de la entrada central.
        let corrupt_meta = service
            .root()
            .join("metadata")
            .join(format!("{}.meta", second.id));
        fs::write(&corrupt_meta, b"corrupt sidecar").unwrap();
        let corrupt_png = service.png_path(second.id).unwrap();
        let corrupt_bytes = fs::read(&corrupt_png).unwrap();

        let view = service.view().unwrap();
        assert_eq!(view.len(), 2);
        assert!(view.has_damage());
        assert!(!view.is_empty());
        let ids = view.ids();
        assert!(ids.contains(&first.id));
        assert!(ids.contains(&third.id));
        assert!(!ids.contains(&second.id));
        assert_eq!(view.total_bytes(), first.bytes.saturating_add(third.bytes));
        assert!(view.find(first.id).is_some());
        assert!(view.find(second.id).is_none());
        // Orden: más reciente primero (por fecha y, a igualdad, id mayor).
        assert!(ids.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(view.newest().map(HistoryItem::id), ids.first().copied());

        // La copia corrupta se conserva para reparación manual; nada se borra.
        assert_eq!(fs::read(&corrupt_png).unwrap(), corrupt_bytes);
        assert!(service.repair().is_ok());
        assert_eq!(fs::read(&corrupt_png).unwrap(), corrupt_bytes);
        // Tras reparar el sidecar, la entrada vuelve a la vista.
        assert!(service.view().unwrap().find(second.id).is_some());
    }

    #[test]
    fn item_returns_intact_entry_path_and_tolerates_missing_or_corrupt_entries() {
        let temp = TestTemp::new("item");
        let mut service = service(&temp);
        let entry = import(&mut service, &temp, "capture.png");

        let item = service.item(entry.id).unwrap().expect("intact entry");
        assert_eq!(item.id(), entry.id);
        assert_eq!(item.dimensions(), (2, 1));
        assert_eq!(item.bytes(), entry.bytes);
        assert_eq!(item.origin_name(), "capture.png");
        assert_eq!(item.png_path(), service.png_path(entry.id).unwrap());
        assert_eq!(item.created_unix_ms(), entry.created_unix_ms);

        assert!(service.item(999_999).unwrap().is_none());

        fs::write(service.png_path(entry.id).unwrap(), b"not a png").unwrap();
        assert!(service.item(entry.id).unwrap().is_none());
    }

    #[test]
    fn unicode_origin_names_roundtrip_through_view() {
        let temp = TestTemp::new("unicode");
        let mut service = service(&temp);
        let source = temp.root("ñandú 100% & captura.png");
        write_png(&source, 1, 1, &[9, 9, 9, 255]);
        let entry = service.import_png(&source).unwrap();
        assert_eq!(entry.origin_name, "ñandú 100% & captura.png");
        let view = service.view().unwrap();
        let item = view.find(entry.id).expect("entry listed");
        assert_eq!(item.origin_name(), "ñandú 100% & captura.png");
    }

    #[test]
    fn search_matches_origin_name_id_and_dimensions_newest_first() {
        let temp = TestTemp::new("search-text");
        let mut service = service(&temp);
        let alpha = import_named(&mut service, &temp, "Alfa captura.png", 2, 1);
        let beta = import_named(&mut service, &temp, "beta VENTANA.png", 3, 2);
        let gamma = import_named(&mut service, &temp, "gamma.png", 4, 3);

        let by_name = service
            .search("ventana", &HistoryFilter::default())
            .unwrap();
        assert_eq!(ids(&by_name), vec![beta.id]);
        assert_eq!(by_name[0], beta);
        let by_dimensions = service.search("3X2", &HistoryFilter::default()).unwrap();
        assert_eq!(ids(&by_dimensions), vec![beta.id]);
        let by_times = service.search("4×3", &HistoryFilter::default()).unwrap();
        assert_eq!(ids(&by_times), vec![gamma.id]);
        let by_id = service
            .search(&gamma.id.to_string(), &HistoryFilter::default())
            .unwrap();
        assert_eq!(ids(&by_id), vec![gamma.id]);

        // La consulta se recorta; vacía enumera todo en orden reciente primero.
        let all = service.search("   ", &HistoryFilter::default()).unwrap();
        assert_eq!(all.len(), 3);
        assert_newest_first(&all);
        let mut expected = vec![alpha, beta, gamma];
        expected.sort_by_key(|entry| Reverse((entry.created_unix_ms, entry.id)));
        assert_eq!(all, expected);
    }

    #[test]
    fn search_combines_dimension_date_and_size_filters() {
        let temp = TestTemp::new("search-filter");
        let mut service = service(&temp);
        let alpha = import_named(&mut service, &temp, "alpha.png", 2, 1);
        let beta = import_named(&mut service, &temp, "beta.png", 3, 2);
        let gamma = import_named(&mut service, &temp, "gamma.png", 4, 3);
        let entries = vec![alpha.clone(), beta.clone(), gamma.clone()];

        let min_width = HistoryFilter::default().with_min_width(3);
        assert_eq!(
            ids(&service.search("", &min_width).unwrap()),
            expected_ids(&entries, &min_width)
        );
        assert!(expected_ids(&entries, &min_width).contains(&gamma.id));
        assert!(!expected_ids(&entries, &min_width).contains(&alpha.id));

        let min_height = HistoryFilter::default().with_min_height(3);
        assert_eq!(
            ids(&service.search("", &min_height).unwrap()),
            vec![gamma.id]
        );

        // El PNG mayor define el mínimo; con max+1 no queda ninguno.
        let max_bytes = entries.iter().map(|entry| entry.bytes).max().unwrap();
        let size = HistoryFilter::default().with_min_bytes(max_bytes);
        assert_eq!(
            ids(&service.search("", &size).unwrap()),
            expected_ids(&entries, &size)
        );
        let none_size = HistoryFilter::default().with_min_bytes(max_bytes + 1);
        assert!(service.search("", &none_size).unwrap().is_empty());

        let dates = HistoryFilter::default()
            .with_since_unix_ms(beta.created_unix_ms)
            .with_until_unix_ms(gamma.created_unix_ms);
        assert_eq!(
            ids(&service.search("", &dates).unwrap()),
            expected_ids(&entries, &dates)
        );

        // Filtros combinados: se aplican todos (AND), conservando el orden.
        let combined = HistoryFilter::default()
            .with_min_width(3)
            .with_min_bytes(beta.bytes)
            .with_since_unix_ms(alpha.created_unix_ms)
            .with_until_unix_ms(gamma.created_unix_ms);
        let combined_ids = ids(&service.search("beta", &combined).unwrap());
        assert_eq!(combined_ids, vec![beta.id]);
        let wider = ids(&service.search("", &combined).unwrap());
        assert_eq!(wider, expected_ids(&entries, &combined));
        assert_newest_first(&service.search("", &combined).unwrap());

        // Rango imposible: no falla, devuelve vacío.
        let impossible = HistoryFilter::default()
            .with_since_unix_ms(gamma.created_unix_ms)
            .with_until_unix_ms(alpha.created_unix_ms);
        if gamma.created_unix_ms > alpha.created_unix_ms {
            assert!(service.search("", &impossible).unwrap().is_empty());
        }
    }

    #[test]
    fn search_skips_partially_corrupt_entries_without_failing_the_rest() {
        let temp = TestTemp::new("search-corrupt");
        let mut service = service(&temp);
        let first = import_named(&mut service, &temp, "primera.png", 2, 1);
        let second = import_named(&mut service, &temp, "segunda.png", 3, 2);
        let third = import_named(&mut service, &temp, "tercera.png", 4, 3);
        let corrupt_meta = service
            .root()
            .join("metadata")
            .join(format!("{}.meta", second.id));
        fs::write(&corrupt_meta, b"corrupt sidecar").unwrap();

        let all = service.search("", &HistoryFilter::default()).unwrap();
        assert_eq!(ids(&all), vec![third.id, first.id]);
        assert_newest_first(&all);
        // La búsqueda por el nombre de la entrada dañada no la resucita ni falla.
        assert!(
            service
                .search("segunda", &HistoryFilter::default())
                .unwrap()
                .is_empty()
        );
        // El daño se sigue reportando en la vista sin impedir listar el resto.
        let view = service.view().unwrap();
        assert!(view.has_damage());
        assert_eq!(view.len(), 2);
        // La copia dañada no se toca.
        assert_eq!(fs::read(&corrupt_meta).unwrap(), b"corrupt sidecar");
    }

    #[test]
    fn restore_returns_verified_bytes_in_the_requested_order() {
        let temp = TestTemp::new("restore-order");
        let mut service = service(&temp);
        let first = import_named(&mut service, &temp, "uno.png", 2, 1);
        let second = import_named(&mut service, &temp, "dos.png", 3, 2);
        let third = import_named(&mut service, &temp, "tres.png", 4, 3);

        let restored = service
            .restore_bytes(&[third.id, first.id, second.id])
            .unwrap();
        assert_eq!(
            restored.iter().map(RestoredCapture::id).collect::<Vec<_>>(),
            vec![third.id, first.id, second.id]
        );
        for (capture, expected) in restored.iter().zip([&third, &first, &second]) {
            assert_eq!(&capture.entry, expected);
            assert_eq!(capture.png_path(), service.png_path(capture.id()).unwrap());
            assert_eq!(
                capture.bytes,
                fs::read(service.png_path(capture.id()).unwrap()).unwrap()
            );
            assert_eq!(capture.dimensions(), (expected.width, expected.height));
        }

        // La lista puede repetir ids: cada aparición conserva su posición.
        let duplicated = service
            .restore_bytes(&[second.id, first.id, second.id])
            .unwrap();
        assert_eq!(
            duplicated
                .iter()
                .map(RestoredCapture::id)
                .collect::<Vec<_>>(),
            vec![second.id, first.id, second.id]
        );

        // Restaurar solo lee: todas las copias siguen existiendo intactas.
        for entry in [&first, &second, &third] {
            assert_eq!(
                fs::read(service.png_path(entry.id).unwrap()).unwrap(),
                service.read_png(entry.id).unwrap()
            );
        }
    }

    #[test]
    fn restore_reports_unknown_or_corrupt_ids_without_deleting_anything() {
        let temp = TestTemp::new("restore-missing");
        let mut service = service(&temp);
        let first = import_named(&mut service, &temp, "uno.png", 2, 1);
        let second = import_named(&mut service, &temp, "dos.png", 3, 2);
        let first_bytes = fs::read(service.png_path(first.id).unwrap()).unwrap();

        let error = service.restore_bytes(&[first.id, 999_999]).unwrap_err();
        match error {
            HistoryRuntimeError::RestoreFailed { id, index, error } => {
                assert_eq!(id, 999_999);
                assert_eq!(index, 1);
                assert!(
                    matches!(error, HistoryError::NotFound { id: missing } if missing == 999_999)
                );
            }
            other => panic!("error inesperado: {other:?}"),
        }

        // Variante tolerante: restaura los válidos en orden y conserva el fallo.
        let report = service.restore_report(&[999_999, second.id, first.id]);
        assert!(!report.is_complete());
        assert_eq!(report.total(), 3);
        assert_eq!(report.ids(), vec![second.id, first.id]);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].id, 999_999);
        assert_eq!(report.failed[0].index, 0);
        assert_eq!(
            report.restored[1].bytes, first_bytes,
            "los bytes restaurados son los verificados"
        );

        // Una copia corrupta también falla sin borrar el archivo ni el resto.
        let corrupt = service.png_path(first.id).unwrap();
        fs::write(&corrupt, b"no es un png").unwrap();
        let report = service.restore_report(&[first.id, second.id]);
        assert_eq!(report.ids(), vec![second.id]);
        assert_eq!(report.failed[0].id, first.id);
        assert_eq!(report.failed[0].index, 0);
        assert!(
            report.failed[0]
                .error
                .to_string()
                .contains(&first.id.to_string())
        );
        assert_eq!(fs::read(&corrupt).unwrap(), b"no es un png");
        assert!(service.png_path(second.id).unwrap().is_file());
    }

    #[test]
    fn restore_stream_delivers_in_order_and_reports_missing_files_per_entry() {
        let temp = TestTemp::new("restore-stream");
        let mut service = service(&temp);
        let first = import_named(&mut service, &temp, "uno.png", 2, 1);
        let second = import_named(&mut service, &temp, "dos.png", 3, 2);
        let third = import_named(&mut service, &temp, "tres.png", 4, 3);

        let mut seen = Vec::new();
        let summary = service.restore_stream(&[third.id, first.id, second.id], |capture| {
            assert_eq!(
                capture.bytes,
                fs::read(capture.png_path()).unwrap(),
                "bytes verificados"
            );
            seen.push(capture.id());
            // `capture` y sus bytes se sueltan al terminar esta llamada.
        });
        assert!(summary.is_complete());
        assert_eq!(summary.total(), 3);
        assert_eq!(summary.restored_ids, vec![third.id, first.id, second.id]);
        assert_eq!(seen, vec![third.id, first.id, second.id]);

        // Archivo ausente: falla solo esa entrada y el resto continúa.
        fs::remove_file(service.png_path(second.id).unwrap()).unwrap();
        let summary = service.restore_stream(&[first.id, second.id, third.id], |_| {});
        assert!(!summary.is_complete());
        assert_eq!(summary.restored_ids, vec![first.id, third.id]);
        assert_eq!(summary.failed.len(), 1);
        assert_eq!(summary.failed[0].id, second.id);
        assert_eq!(summary.failed[0].index, 1);
        assert!(matches!(
            &summary.failed[0].error,
            HistoryError::NotFound { id } if *id == second.id
        ));
    }

    #[test]
    fn cleanup_ignores_foreign_files_and_leased_entries() {
        let temp = TestTemp::new("cleanup-guard");
        let mut service = service(&temp);
        let oldest = import_named(&mut service, &temp, "oldest.png", 2, 1);
        let newest = import_named(&mut service, &temp, "newest.png", 4, 3);

        // Archivos ajenos: uno en la raíz y otro dentro de `images/`.
        let foreign_root = service.root().join("nota-del-usuario.txt");
        fs::write(&foreign_root, b"ajeno").unwrap();
        let foreign_images = service.root().join("images").join("captura-usuario.png");
        fs::write(&foreign_images, b"ajeno").unwrap();

        // La entrada más antigua está en uso (lease activo).
        let lease = service.lease(oldest.id, UsageKind::Batch).unwrap();
        let preview = service.preview_delete(&[oldest.id, newest.id]).unwrap();
        assert_eq!(preview.candidate_ids(), vec![newest.id]);
        let report = service
            .execute_cleanup(preview, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert_eq!(report.deleted_ids, vec![newest.id]);
        assert_eq!(report.bytes_freed, newest.bytes);

        // El lease protegió la copia en uso; los archivos ajenos siguen ahí.
        assert!(service.png_path(oldest.id).unwrap().is_file());
        assert_eq!(fs::read(&foreign_root).unwrap(), b"ajeno");
        assert_eq!(fs::read(&foreign_images).unwrap(), b"ajeno");
        assert!(!service.png_path(newest.id).unwrap().exists());
        drop(lease);
    }

    #[test]
    fn history_retention_converts_to_a_cleanup_policy() {
        let retention = HistoryRetention {
            max_age_days: Some(30),
            max_entries: Some(100),
            max_total_mb: Some(500),
            keep_latest: 20,
        };
        let policy = RetentionPolicy::from_history_retention(retention);
        assert_eq!(policy.max_age_ms, Some(30 * DAY_MS));
        assert_eq!(policy.max_entries, Some(100));
        assert_eq!(policy.max_total_bytes, Some(500 * MIB));
        assert_eq!(policy.keep_latest, 20);
        assert!(!policy.selects_nothing());

        let disabled = RetentionPolicy::from_history_retention(HistoryRetention::default());
        assert!(disabled.selects_nothing());
        // `0` en preferencias se eleva al mínimo de copias recientes.
        assert_eq!(disabled.keep_latest, MIN_KEEP_LATEST);
        assert_eq!(disabled.cleanup_policy().keep_latest, MIN_KEEP_LATEST);
    }

    #[test]
    fn retention_preview_respects_pinned_and_batch_leases_and_reports_removals() {
        let temp = TestTemp::new("retention");
        let mut service = service(&temp);
        let first = import(&mut service, &temp, "first.png");
        let second = import(&mut service, &temp, "second.png");
        let third = import(&mut service, &temp, "third.png");
        let fourth = import(&mut service, &temp, "fourth.png");
        let fifth = import(&mut service, &temp, "fifth.png");

        // Una captura fijada y otra del lote activo: leases vivos durante la
        // vista previa y la ejecución.
        let pinned = service.lease(fourth.id, UsageKind::Pin).unwrap();
        let batched = service.lease(second.id, UsageKind::Batch).unwrap();

        let retention = HistoryRetention {
            max_entries: Some(2),
            keep_latest: 1,
            ..HistoryRetention::default()
        };
        let preview = service.preview_retention(retention).unwrap();
        // 5 copias y objetivo 2: sobran 3. La más reciente y las dos en uso no
        // se ofrecen; solo la primera y la tercera.
        assert_eq!(preview.candidate_ids(), vec![first.id, third.id]);
        assert_eq!(preview.bytes_to_free(), first.bytes + third.bytes);
        let protected: Vec<_> = preview
            .plan()
            .protected
            .iter()
            .map(|entry| (entry.id, entry.reason))
            .collect();
        assert_eq!(
            protected,
            vec![
                (Some(second.id), CleanupBlock::Leased),
                (Some(fourth.id), CleanupBlock::Leased)
            ]
        );

        let report = service
            .execute_cleanup(preview, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert_eq!(report.deleted_ids, vec![first.id, third.id]);
        assert_eq!(report.bytes_freed, first.bytes + third.bytes);
        assert!(report.skipped.is_empty());
        assert!(!service.png_path(first.id).unwrap().exists());
        assert!(!service.png_path(third.id).unwrap().exists());
        assert!(service.png_path(second.id).unwrap().is_file());
        assert!(service.png_path(fourth.id).unwrap().is_file());
        assert!(service.png_path(fifth.id).unwrap().is_file());

        // Al soltar los leases, la misma política puede recortar el siguiente
        // más antiguo: fijadas y lote solo lo aplazan mientras están vivos.
        drop(pinned);
        drop(batched);
        let preview = service.preview_retention(retention).unwrap();
        assert_eq!(preview.candidate_ids(), vec![second.id]);
        let report = service
            .execute_cleanup(preview, ConfirmExplicitDeletion::explicit())
            .unwrap();
        assert_eq!(report.deleted_ids, vec![second.id]);
    }

    #[test]
    fn retention_preview_applies_age_and_size_limits_with_keep_latest() {
        let temp = TestTemp::new("retention-criteria");
        let mut service = service(&temp);
        for name in ["a.png", "b.png", "c.png", "d.png"] {
            import(&mut service, &temp, name);
        }

        let by_age = service
            .preview_retention(HistoryRetention {
                max_age_days: Some(0),
                keep_latest: 2,
                ..HistoryRetention::default()
            })
            .unwrap();
        assert_eq!(by_age.candidate_ids().len(), 2);
        assert!(
            by_age
                .plan()
                .candidates
                .iter()
                .all(|candidate| candidate.reason == CleanupReason::MaxAge)
        );

        let by_size = service
            .preview_retention(HistoryRetention {
                max_total_mb: Some(0),
                keep_latest: 2,
                ..HistoryRetention::default()
            })
            .unwrap();
        assert_eq!(by_size.candidate_ids().len(), 2);
        assert!(
            by_size
                .plan()
                .candidates
                .iter()
                .all(|candidate| candidate.reason == CleanupReason::MaxTotalBytes)
        );
    }
}
