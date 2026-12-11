# DOC-FINAL · Cierre documental de la ronda Impr Pant

**Proyecto:** Capturador · **Fecha:** 2026-12-11
**Tipo:** documentación (subagente). Sin cambios en `src/` ni en `packaging/`.
**Estado:** documentos asignados revisados y alineados con el contrato implementado
en el working tree. Nada se marca como probado.

## Contexto leído

`AGENTS.md`; `docs/swarm/reports/impr-pant-design.md` completo (incluidas
«Decisiones confirmadas por el usuario»); los informes `F1-PREF`, `F2-RECORD`,
`F3-TAKE`, `F4-SETTINGS`, `F5-INSTALLER`, `DOC-M01` y `DOC-AJUSTES`; y los
documentos del repo (`README.md`, `docs/*.md`, `packaging/README.md`) más
`src/settings_texts.rs`, `src/settings_view.rs`, `src/settings.rs`,
`src/ui/printscreen_setting.rs` y `packaging/capturador.iss` en solo lectura
para comprobar etiquetas y acciones reales.

No se ejecutó la app ni `cargo` en esta tarea: las cifras citadas (882/0/3) son la
última pasada registrada por F4-SETTINGS, no una medición nueva. No se compiló el
instalador ni se ejecutó la matriz M-06.

## Afirmaciones corregidas por archivo

### `README.md`
- La banda del panel ya no se describe con «Ajustes → General: Usar, Revertir y
  Ctrl+Alt+X». Ahora: **Arreglar Impr Pant** (confirmación, respaldo, solo el
  ajuste propio) y **Por qué** (abre Ajustes).
- Se retiran la vista «legacy» y **Reintentar registro** (no son acciones de la
  UI actual) y se documentan las tarjetas **Atajo de captura** (interruptor
  derivado **Usar Impr Pant**, alternativa `Ctrl+Alt+C` con reserva
  `Ctrl+Alt+X`) e **Impr Pant en Windows** (estado, entrega, respaldo;
  **Usar Capturador**, **Restaurar ajuste**, **Comprobar entrega** según estado).
- La reversión desde Ajustes pasa de «Revertir en Ajustes → General» a
  **Restaurar ajuste** en Ajustes → Atajos de teclado (más el interruptor de
  Windows).
- Se mantiene que el instalador es un script y que su `.exe` **no está compilado
  ni probado**; no se promete validación inexistente.

### `docs/fase-1.md`
- Punto 7 de Fase 1: decía que el panel solo abre la página de teclado y «no lee
  ni modifica la preferencia», con «el reintento repite solo los fallidos». Ahora
  describe la banda **Arreglar Impr Pant**/**Por qué**, las tarjetas de Ajustes,
  la toma explícita con confirmación, el arranque sin toma silenciosa y
  **Reintentar** (lectura o comprobación de entrega).
- La sección «Decisión aprobada para el futuro instalador: Impr Pant» ya estaba
  alineada; no se tocó.

### `docs/plan.md`
- «Estado de la última ejecución» pasa a la ronda del 2026-12-11: suite
  **882 passed, 0 failed, 3 ignored**; `cargo check` y `--tests` con 0 avisos;
  release e instalador **sin recompilar**; F1–F5 implementado en el working tree;
  pendientes manuales (M-06, entrega física, AltGr, política en VM, capturas
  visuales); verificación final independiente **pendiente**.
- Pendiente 1: el `fallback Ctrl+Alt+X` pasa a alternativa `Ctrl+Alt+C` con
  reserva `Ctrl+Alt+X` y matriz M-06.
- «Modos de captura del panel»: `Ctrl+Impr Pant` ya no se describe como
  interruptor que inicia y termina la sesión; inicia/captura y
  `Ctrl+Mayús+Impr Pant` finaliza (coherente con SESSION-FINISH-KEY-01).

### `docs/swarm-status.md`
- Cabecera: ronda actual (Impr Pant F1–F5, DOC-M01/DOC-AJUSTES, DOC-FINAL).
- Decisión 2: respaldo canónico `HKCU\Software\Capturador\PrintScreen` + espejo,
  arranque sin toma propia y restauración condicionada.
- Propiedad de archivos: `preferences.rs` (F1-PREF), `printscreen.rs`
  (F3-TAKE/F2-RECORD, sin `StartupGate`), `settings*.rs` (F4-SETTINGS),
  módulos `ui`, `capturador.iss` (F5-INSTALLER), documentación y `README.md`.
- `PS-AUTO-01` queda marcado como **histórico/sustituido**; se añaden filas para
  F1-PREF, F2-RECORD, F3-TAKE, F4-SETTINGS, F5-INSTALLER, DOC-M01, DOC-AJUSTES y
  DOC-FINAL.
- Verificación vigente: 882/0/3, 0 avisos, instalador no compilado, sin
  validación física; **verificación final independiente pendiente**.
- Pendiente 1: toma explícita, entrega, restauración condicionada, alternativa y
  reserva, AltGr, política en VM y M-06.

### `docs/pruebas.md`
- «Suite vigente»: 819 → **882** y se retira el detalle del relink bloqueado por
  el PID; se conserva que no hay release ni instalador recompilados.
- «Estado del contrato en este árbol»: la implementación ya no «está en curso»,
  está en el working tree (sin release recompilada).
- M-01: «contrato definido; implementación en curso» → «implementado en el
  working tree [C]; sin ejecutar».
- Checklist manual: se retira «reintenta los registros fallidos» (acción
  inexistente) y se deja «revisa el estado».
- M-02: «Ocultar el panel automáticamente» → etiqueta real **«Ocultar al perder
  foco»**.
- M-06: ruta de `ISCC.exe` corregida a
  `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe` y `packaging\dist` →
  `packaging\out` (dos apariciones).

### `docs/instalador.md`
- Paso 3 de verificación física: «usar **Reintentar registro**» (no existe) →
  revisar estado/entrega en Ajustes y elegir otro atajo si falló.
- Reversión: se elimina «No hay reversión desde Ajustes de Capturador: esa
  tarjeta se retiró»; ahora **Restaurar ajuste** en Ajustes → Atajos de teclado →
  Impr Pant en Windows aplica la misma regla condicionada, además del
  interruptor de Windows.
- El resto (registro canónico, tabla de escrituras, migración de la clave
  antigua como compatibilidad, restauración solo si `actual == WrittenValue`,
  `[Registry]` ausente) ya coincidía con `packaging/capturador.iss`.

### `docs/ajustes.md`
- Único resto: el encabezado «Estado de los atajos / Atajos en Windows» se deja
  en «Estado de los atajos» (la sección «Atajos en Windows» no existe). El resto
  del documento ya describía las tarjetas, la alternativa con reserva, el
  respaldo canónico y la restauración condicionada.

## Búsqueda realizada

Sobre `README.md`, `docs/*.md` y `packaging/README.md`: «se aplica al
arrancar», «al arrancar se pone en 0», «cambio automático», «StartupGate»,
«PS-AUTO-01», «Ajustes → General», «Arreglar Impr Pant», «Usar»/«Revertir» de la
tarjeta retirada, «HKCU\Software\Capturador\Installer» como respaldo vigente,
«Ctrl+Alt+X» como única alternativa, «la tarjeta se retiró», «no hay reversión
desde Ajustes», «Reintentar registro», «packaging\dist» y «ProgramFiles\Inno».
Tras los cambios solo quedan menciones válidas (clave antigua como
compatibilidad/migración, ruta alternativa de ISCC que no existe en este
entorno y `Ctrl+Alt+X` como reserva).

## Pendientes

1. **`packaging/README.md`** (fuera de los archivos asignados): conserva «No hay
   reversión desde Ajustes de Capturador» en la sección del flujo de Impr Pant.
   Requiere el mismo cambio que `docs/instalador.md`.
2. **`docs/investigacion.md`** (fuera de los archivos asignados): cita
   **Reintentar registro** y describe la Fase 1 como si la app no leyera ni
   escribiera la preferencia de Impr Pant. Es un documento histórico; conviene
   revisarlo antes de publicar.
3. **Validación manual pendiente:** matriz M-06 (a–k), entrega física de la
   tecla, AltGr real, política bloqueante en VM y capturas visuales de las dos
   tarjetas en ES/EN.
4. **Compilación del instalador con ISCC:** pendiente de autorización del
   usuario. La revisión estática no sustituye al compilador.
5. **Verificación final independiente:** pendiente; este tablero no la marca
   como hecha.
