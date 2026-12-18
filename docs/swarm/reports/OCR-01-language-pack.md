# OCR-01 — Paquete de idioma inglés: diagnóstico accionable

**Tarea:** detectar que falta el paquete OCR de inglés y mostrar un mensaje
accionable, manteniendo español probado.
**Archivos editados:** `src/ocr.rs`, `src/ocr_worker.rs` (únicos .rs) y este
informe. No se tocó ningún otro archivo, ni `Cargo.toml`, ni el registro, ni
preferencias del sistema.

## Resumen (10 líneas)

1. `crate::ocr` expone `availability() -> OcrAvailability`, caché de un único
   sondeo por proceso (`OnceLock` + `Mutex`), sin hilo ni temporizador.
2. `OcrAvailability` trae `spanish.available`, `english.available`,
   `observed_languages`, `query_error` y `backend` (WinRt/Disabled/Unsupported).
3. `message()`/`message_for(lang)` redactan en español la ruta exacta de
   Configuración: Hora e idioma → Idioma y región → Agregar idioma → Inglés
   (Estados Unidos) → Características opcionales → Reconocimiento óptico.
4. El texto declara que Capturador no abre Configuración, no instala ni descarga
   y **no puede confirmar** que el paquete se haya añadido; no promete éxito.
5. `LanguagePackMissing` conserva sus campos y ahora `Display` y
   `message_es()` incluyen el motivo accionable; `ui_message` lo reutiliza.
6. Español sigue funcionando sin inglés; inglés falla con `LanguagePackMissing`
   accionable, no con un error genérico.
7. Se corrigió un fallo reproducido: alternar `RoInitialize`/`RoUninitialize`
   entre consulta y reconocimiento abortaba el proceso (`STATUS_ACCESS_VIOLATION`);
   ahora COM/WinRT MTA se inicializa una vez por hilo y no se libera.
8. En este equipo `availability()` = WinRt, observados `["es-ES"]`, sin error;
   `en-US` ausente (no se instala nada).
9. 37 pruebas OCR (36 activas + 1 real ignorada preexistente); `cargo check`
   pasa con y sin la feature `ocr`.
10. Pendiente del hub: cablear la acción OCR/ajustes (hoy `State::ocr_last` no se
    invoca) y revisar la decisión COM documentada en §4.

## 1. API pública nueva (`src/ocr.rs`)

```rust
pub enum AvailabilityBackend { WinRt, Disabled, UnsupportedPlatform }

pub struct LanguageAvailability {
    pub language: OcrLanguage,   // Spanish | English
    pub tag: &'static str,       // "es-ES" | "en-US"
    pub available: bool,         // etiqueta exacta observada
}

pub struct OcrAvailability {
    pub backend: AvailabilityBackend,
    pub spanish: LanguageAvailability,
    pub english: LanguageAvailability,
    pub observed_languages: Vec<String>, // AvailableRecognizerLanguages, tal cual
    pub query_error: Option<String>,
}

impl OcrAvailability {
    pub fn from_observed_languages<I, S>(languages: I) -> Self; // pura, sin Windows
    pub fn unavailable(backend: AvailabilityBackend, query_error: impl Into<String>) -> Self;
    pub fn is_available(&self, language: OcrLanguage) -> bool;
    pub fn missing_languages(&self) -> Vec<OcrLanguage>; // orden ES, EN
    pub fn observed_label(&self) -> String;              // "es-ES" o "ninguno"
    pub fn message(&self) -> String;                     // motivo accionable global
    pub fn message_for(&self, language: OcrLanguage) -> String;
}

pub fn availability() -> OcrAvailability;          // cacheada, 1 sondeo/proceso
pub fn cached_availability() -> Option<OcrAvailability>; // sin tocar Windows

pub const ENGLISH_INSTALL_STEPS: &str;
pub const SPANISH_INSTALL_STEPS: &str;
impl OcrLanguage { pub const fn label_es(self) -> &'static str;
                   pub const fn install_steps_es(self) -> &'static str; }
impl LanguagePackMissing { pub fn message_es(&self) -> String;
                           pub fn install_steps_es(&self) -> &'static str; }
```

Comportamiento:

- `available` exige la **etiqueta completa** (`en`, `en-GB`, `es-MX` no
  cuentan); comparación sin distinguir mayúsculas; deduplica conservando orden.
- `from_observed_languages` es puro y se prueba con listas inyectadas.
- Sin `mod ocr` no hay API (main.rs lo gatea con `cfg(all(windows, feature="ocr"))`);
  dentro del módulo todas las ramas de plataforma/feature compilan.
- `availability()` no recibe imagen, no crea motores ni reconoce texto: sólo
  enumera `OcrEngine::AvailableRecognizerLanguages` dentro de un apartamento MTA.

### Coste y caché (declarado en el docstring)

La primera llamada —única del proceso— paga COM/WinRT MTA más la enumeración
(una llamada WinRT y dos por idioma: `GetAt`, `LanguageTag`). **No se ha medido**
su duración exacta; es coste de arranque de WinRT, no de OCR. Después sólo se
clona un vector pequeño. `Mutex` serializa el sondeo para que dos hilos no lo
repitan. Si se instala un idioma con Capturador abierto, la caché no lo ve hasta
reiniciar; el reconocimiento no usa la caché, así que reintentar OCR sí funciona.

## 2. Mensaje exacto

Texto de `availability().message()` en este equipo (una línea):

> Falta el paquete OCR de inglés (Estados Unidos) (en-US). Para añadirlo:
> Configuración → Hora e idioma → Idioma y región → Agregar idioma → Inglés
> (Estados Unidos) → Características opcionales → Reconocimiento óptico de
> caracteres (OCR / Optical character recognition). Paquetes OCR observados en
> este equipo: es-ES. Capturador no abre Configuración, no instala ni descarga
> nada y no puede confirmar que el paquete se haya añadido; tras instalarlo
> manualmente, cierra y vuelve a abrir Capturador y repite el reconocimiento.

Texto de `ocr_worker::ui_message(&LanguagePackMissing{English, "en-US", ["es-ES"]})`:

> Falta el paquete de OCR de Windows para inglés (Estados Unidos) (en-US). Para
> añadirlo: Configuración → Hora e idioma → Idioma y región → Agregar idioma →
> Inglés (Estados Unidos) → Características opcionales → Reconocimiento óptico
> de caracteres (OCR / Optical character recognition). Paquetes OCR observados
> en este equipo: es-ES. Capturador no abre Configuración, no instala ni
> descarga nada y no puede confirmar que el paquete se haya añadido; tras
> instalarlo manualmente, cierra y vuelve a abrir Capturador y repite el
> reconocimiento.

`Display` de `OcrError::LanguagePackMissing` conserva el prefijo
«faltan recursos OCR para English (en-US); paquetes disponibles: [es-ES]; no se
instala ni sustituye idioma» y añade los pasos y la nota de no automatización.
Ninguna variante abre ventanas, descarga, instala, pide admin ni envía telemetría.

## 3. Tarea 2: motivo accionable en el error propagado

- No se añadieron campos a `LanguagePackMissing` (los struct literals de otros
  módulos y tests siguen compilando); el motivo se deriva del idioma y de la
  lista observada con `message_es()`.
- `ocr_worker::ui_message` delega en `message_es()`; desaparece la ruta antigua
  «Configuración > Hora e idioma … con Reconocimiento óptico» sin pasos.
- Comportamiento preservado: ES reconoce sin inglés (probado con la prueba real
  ignorada: `es-ES -> "MUNDO"`); EN sigue devolviendo `LanguagePackMissing`
  (`available = ["es-ES"]`), ahora con motivo accionable y reintentable.
- No hay fallback a otro idioma, ni normalización de `en`/`en-GB`.

## 4. Cambio de contrato COM (decisión que el hub debe conocer)

Durante las pruebas se reprodujo un aborto real del proceso:

- `availability()` (inicializa, enumera, `RoUninitialize`) y después un
  reconocimiento → `exit code 0xc0000005 STATUS_ACCESS_VIOLATION`.
- Dos reconocimientos `en-US` seguidos (el primero enumera para el error) →
  el segundo abortaba.
- Dos reconocimientos `es-ES` seguidos → OK.

Arreglo aplicado en `ocr.rs`: COM/WinRT MTA se inicializa **una vez por hilo**
(`thread_local Cell<bool>`) y **no se llama `RoUninitialize`**. No hay objetos COM
propios que liberar; el proceso termina el apartamento al salir. Con esto:
disponibilidad + reconocimiento, y dos intentos `en-US`, ya no abortan (prueba
`real_availability_and_repeated_english_attempts_do_not_abort`).

Consecuencias documentadas en el módulo: el hilo que llama queda en MTA hasta
que termina; si el hilo ya estaba en STA, `RoInitialize` puede devolver
`RPC_E_CHANGED_MODE` y `availability()` lo informa en `query_error` sin evadirse
(por eso conviene llamarla desde el worker OCR, no desde el hilo Rune/UI). El
contrato anterior («guard RAII balanceado por llamada») queda sustituido; si el
hub prefiere el contrato antiguo, hay que revisar antes el origen del aborto
(runtime/binding/máquina), no se ha determinado.

## 5. Pruebas añadidas

`src/ocr.rs` (puras de clasificación, sin Windows):

| Prueba | Qué fija |
|---|---|
| `availability_classifies_only_spanish` | ES sí, EN no, faltantes = [English] |
| `availability_classifies_only_english` | EN sí, ES no; mensaje con pasos ES |
| `availability_classifies_both_and_none` | ambos / ninguno; «ninguno» visible |
| `availability_requires_the_exact_tag_not_a_region_or_case_variant` | `en`/`en-GB` no sustituyen; dedupe/case |
| `english_message_names_the_exact_windows_path_without_promising_success` | ruta exacta, `en-US`, `es-ES`, sin promesas |
| `unavailable_backends_say_so_without_inventing_install_steps` | Disabled/Unsupported/error de consulta |
| `language_pack_error_carries_the_actionable_reason_and_keeps_spanish_working` | `Display` y `message_es`; ES disponible no habilita EN |

Pruebas con entorno real (Windows + feature, no ignoradas):

| Prueba | Resultado en este equipo |
|---|---|
| `real_environment_reports_missing_english_with_actionable_steps` | WinRt, observados `["es-ES"]`, `query_error=None`; mensaje EN con ruta |
| `real_availability_and_repeated_english_attempts_do_not_abort` | 2 intentos EN devuelven `LanguagePackMissing`, sin aborto |

`src/ocr_worker.rs`:

| Prueba | Qué fija |
|---|---|
| `language_pack_message_names_the_exact_language_and_never_offers_fallback` (ampliada) | pasos completos, «Optical character recognition», «no puede confirmar», sin fallback |
| `current_environment_offers_actionable_english_steps_without_promises` | mensaje de UI real con `availability()`: ruta exacta, sin promesa |

Se mantienen todas las pruebas OCR ES preexistentes (validación RGBA, límites,
taxonomía, alpha, trabajador FIFO, mensajes, `real_ocr` ignorada).

## 6. Verificación real (comandos y resultados)

| Comando | Resultado |
|---|---|
| `cargo check --locked` | OK (`Finished dev profile`) |
| `cargo check --locked --features ocr` | OK |
| `cargo test --locked --features ocr ocr` | **36 passed, 0 failed, 1 ignored** (repetido 5 veces, estable) |
| `cargo test --locked ocr` | OK, 0 pruebas (sin la feature `mod ocr` no se compila) |
| `cargo test --locked` | **571 passed, 0 failed, 3 ignored** (instantánea; el árbol crece por otros workers) |
| `cargo test --locked --features ocr` | **607 passed, 0 failed, 4 ignored** (instantánea) |
| `cargo test --locked --features ocr real_ocr -- --ignored --nocapture` | OK: `es-ES -> "MUNDO"`; `en-US no disponible; observados: ["es-ES"]` |
| `rustfmt --edition 2024 --check src/ocr.rs src/ocr_worker.rs` | sin diferencias |

Idiomas observados en esta máquina: **`es-ES` solamente** (`en`, `en-GB`,
`en-US` ausentes). No se descargó, instaló ni aprovisionó nada; no se abrió
Configuración.

Notas de fidelidad:

- `cargo test --lib` **no es aplicable**: el paquete no tiene target de
  biblioteca (`no library targets found`). Se usó el target binario por defecto,
  que es el que ejecuta las pruebas del crate.
- El encargo citaba baseline 404/429. Esos números ya no describen el árbol: al
  empezar esta tarea la compilación estaba rota por cambios en curso de otros
  workers (`src/preferences.rs`: campos `printscreen_*`; después `src/ui.rs`:
  préstamos en `set_color_scheme`). Mientras duró esa ventana no se pudo medir un
  baseline estable. Los conteos actuales incluyen pruebas nuevas de otros
  workers; el filtro `ocr` es el número comparable de esta tarea.

## 7. Contrato para `settings.rs` / `ui.rs` (integra el hub)

1. Gatear cualquier uso con `#[cfg(all(windows, feature = "ocr"))]`; con la
   feature apagada `mod ocr` no existe en `main.rs` (no cambiar ese gate).
2. Diagnóstico previo (panel de ajustes o menú OCR):

   ```rust
   let availability = crate::ocr::availability(); // una vez por proceso
   let texto = availability.message();            // ya accionable, sin promesas
   let en_ok = availability.english.available;    // botón «Reconocer en inglés»
   ```

   Llamarla preferiblemente desde el worker OCR; si se llama desde un hilo STA,
   `backend` será `WinRt` con `query_error` y el mensaje dirá que no pudo
   consultar (no finge disponibilidad).
3. No mostrar «instalado» ni «disponible» como éxito garantizado: `available`
   sólo significa que la etiqueta aparece en la lista de Windows. Para el fallo
   real se sigue usando el error.
4. Flujo de error existente sin cambios: `run_ocr(...)` +
   `ocr_worker::ui_message(&error)`; el mensaje ya incluye la ruta exacta.
5. No ejecutar la ruta de Configuración ni `ms-settings:` desde la app: el texto
   es informativo (la tarea prohíbe abrir ventanas). Si más adelante se decide
   ofrecer un botón, debe ser una tarea aparte con consentimiento explícito.
6. Tras instalar el paquete, reiniciar Capturador para refrescar `availability()`;
   el reintento de OCR no necesita reinicio.
7. Para públicos no-Windows o sin feature, mostrar el mensaje de
   `AvailabilityBackend::Disabled`/`UnsupportedPlatform` (no inventar pasos).

## 8. Bloqueos y decisiones pendientes

- **Bloqueo de compilación ajeno (transitorio):** al inicio, `preferences.rs`
  (`printscreen_backup_active`, `printscreen_changed_at`,
  `printscreen_last_change`) y después `ui.rs` (E0373/E0502) rompían el build.
  No se editó ninguno; se reintentó hasta que el árbol compiló. Si otra tarea
  vuelve a romperlo, la verificación de este informe debe repetirse.
- **Decisión pendiente (hub):** aceptar el nuevo contrato COM (init MTA una vez
  por hilo, sin `RoUninitialize`). Es necesario para que `availability()` no
  aborte el siguiente OCR en este equipo; alternativa: investigar el origen del
  `STATUS_ACCESS_VIOLATION` en una tarea específica.
- **Cableado UI:** `State::ocr_last` existe pero no se invoca desde el panel
  actual, así que el flujo OCR (y este mensaje) no es alcanzable por el usuario
  hasta que el hub lo cablee. No se tocó `ui.rs`.
- **Semántica de `observed_languages`:** sigue siendo la instantánea de
  `AvailableRecognizerLanguages` (mismo criterio que el error actual). Si se
  prefiere «idiomas con motor creado», es un cambio de una función, pero altera
  el texto diagnóstico.
- No se probó en otra máquina, otra build de Windows ni con `en-US` instalado;
  las pruebas reales son de este equipo.
