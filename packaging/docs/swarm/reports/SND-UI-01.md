# SND-UI-01 · Sonido de obturador y X del aviso

Lote paralelo de un solo escritor. Sin compilar: la verificación única
(`cargo check --tests`, suite completa y build debug) la hace el hub al final.

## Entregado

### Sonido (`src/sound.rs`, nuevo)

- **Diseño**: WAV PCM 16 bits, mono, 44,1 kHz, ~30 ms, sintetizado en memoria
  una vez y guardado en un `OnceLock` que vive todo el proceso. Dos
  transitorios de ruido (clic y rebote del espejo) sobre un cuerpo grave, con
  caída exponencial y normalizado a media escala.
- **Reproducción**: `PlaySoundW(..., SND_MEMORY | SND_ASYNC | SND_NODEFAULT)`
  desde un hilo corto propio (`capturador-sound`). `SND_ASYNC` ya no bloquea;
  el hilo mantiene Win32 fuera del despacho de la captura y de la UI. El
  `OnceLock` es obligatorio: con `SND_MEMORY` + `SND_ASYNC` Windows sigue
  leyendo la memoria después de volver.
- **Sin dependencias nuevas ni assets**: no hay WAV que empaquetar ni buscar en
  disco; el timbre vive en el código. Se añadió la feature
  `Win32_Media_Audio` de `windows-sys` (y `Win32_Globalization`, pedida para
  otro worker).
- **Ráfagas/sesión**: compuerta `Gate` con debounce de **400 ms**. Dos capturas
  en menos de 400 ms suenan una sola vez: evita solapes (`PlaySound` corta el
  anterior) y el efecto repetitivo en ráfaga o sesión. Un ajuste apagado no
  consume el debounce. La compuerta vive en el hilo de UI (thread-local), que es
  donde terminan las capturas vía `handle.update`; las pruebas paralelas no
  comparten estado.

### Cableado (`src/main.rs`, `src/ui.rs`)

- `mod sound` declarado con `#[allow(unsafe_code)]` (el crate es
  `#![deny(unsafe_code)]`; el único `unsafe` es la llamada Win32, documentada).
- La captura exitosa pide el sonido **una vez**, en la rama
  `Ok(result) => handle.update` del worker, antes del `match`:
  `Self::request_capture_sound(&result, s.preferences.capture_sound, ...)`.
  Cancelar (`Ok(None)`), fallar (`Err`) y recuperar un pánico no pasan por la
  costura.
- `apply_settings_action`: brazo
  `Action::SetCaptureSound(on) => prefs.capture_sound = *on`.
- `sync_hud` propaga el idioma al aviso (`ToastStack::set_language`) igual que
  el tema.
- `apply_toast_action`: `Dismiss(id)` ahora hace `dismiss(id)` +
  `sync_window()` (oculta la ventana si queda vacía). La X responde incluso
  con `busy`: solo retira su tarjeta, no toca lote, portapapeles ni archivos;
  Copiar/Guardar siguen sujetos a la guarda.

### Aviso (`src/toast.rs`)

- `AUTO_DISMISS_MS`: 5 500 → **4 500**; actualizados el doc del módulo y todas
  las pruebas derivadas (expira a los 4 500, no antes; 4 720 tras el
  desvanecido de 220 ms). La sesión sigue sin expirar sola.
- **X de cerrar en todas las tarjetas**, también de sesión y de texto: 24×24 pt
  (zona de pulsación suficiente), arriba a la derecha, con etiqueta accesible
  `crate::i18n::tr(language, "toast.dismiss")`. Emite `Action::Dismiss(id)`;
  descarta solo esa tarjeta y, si era la última, `sync_window` oculta la
  ventana.
- `ToastStack::set_language(Language)` (por defecto `Es`) y `language()`.
- La tarjeta de captura pasa de rol `img` a `group` para que la X sea un botón
  accesible de verdad, no un hijo presentacional de una imagen.
- Se mantienen vidrio, sin fondo común, abajo-derecha creciendo hacia arriba,
  1 tarjeta fuera de sesión / pila en sesión, hueco y carreras existentes.

### no_activate / WM_MOUSEACTIVATE

No se subclasifica el wndproc. Evidencia:

- `WS_EX_NOACTIVATE` impide **activar** la ventana, no recibir el clic. El
  `WM_MOUSEACTIVATE` por defecto devuelve `MA_ACTIVATE`, que **no descarta**
  el mensaje del ratón; el estilo solo cancela la activación.
- El panel de la propia aplicación usa el mismo `WS_EX_NOACTIVATE` y sus
  controles responden.
- La X se prueba pulsándola en la vista headless (down + up), así que el
  despacho de la vista está cubierto. Rune no expone un hook de mensajes para
  devolver `MA_NOACTIVATE` sin duplicar su bucle de mensajes; hacerlo sería
  código nativo extra sin un síntoma que arreglar. La decisión queda documentada
  en `toast::windows_options`.

## Pruebas añadidas

- `sound.rs`: cabecera y duración del WAV (30 ms, mono, PCM, 16 bits), timbre
  audible pero discreto con caída, un solo WAV por proceso, petición encendida
  una vez, apagada muda, dos capturas en <400 ms suenan una vez y el ajuste
  apagado no consume el debounce.
- `ui.rs`: costura `request_capture_sound` con éxito → una reproducción,
  cancelar/fallar → ninguna, apagado → ninguna; estructura que comprueba que la
  petición aparece una sola vez y en la rama `Ok`, no en la del pánico; el
  descarte del aviso usa `dismiss` + `sync_window`; `SetCaptureSound`
  actualiza la preferencia y `ResetDefaults` la devuelve al valor por defecto.
- `toast.rs`: expiración suelta a 4 500 y no antes, sesión fija, X presente en
  cada tarjeta (captura, sesión y texto) con 24×24 pt, etiqueta ES/EN, pulsación
  que descarta solo su tarjeta y última X que oculta la ventana.

Ninguna prueba reproduce audio real: la costura `play` es un contador.

## Pendiente / riesgos

- **Sin compilar ni ejecutar la suite** por instrucción del lote; el hub debe
  correr `cargo check --tests`, la suite completa y el build debug.
- Depende del contrato del otro worker: `Preferences.capture_sound`,
  `SettingsAction::SetCaptureSound` y la clave `toast.dismiss`. Si ese lote no
  llega, estos puntos no compilan (son la única dependencia cruzada).

## Archivos

`src/sound.rs` (nuevo), `src/main.rs`, `src/ui.rs`, `src/toast.rs`,
`Cargo.toml`.
