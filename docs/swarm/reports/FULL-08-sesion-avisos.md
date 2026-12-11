# FULL-08 · Sesión y sus avisos

- **Tarea:** FULL-08, subagente de revisión de solo lectura.
- **Alcance:** `src/panel_state.rs`, `toggle_session`/`finish` y el HUD en
  `src/ui.rs` y `src/view.rs`, insignia/botón/línea de estado del panel
  (`src/panel_view.rs`), tarjetas de texto del aviso (`src/toast.rs`) y sus
  textos (`src/i18n.rs`), además de la documentación y pruebas que los afirman.
- **Reglas cumplidas:** solo lectura de `src/`, `docs/` y `packaging/`; no se
  ejecutó `cargo`, ni la app, ni pruebas; no se tocó el registro de Windows ni
  preferencias reales. Este informe es el único archivo escrito.
- **Aviso:** los hallazgos «Comprobado» lo son por lectura de código o cálculo
  geométrico; ninguno se observó en pantalla (ver Límites).

## Resumen

La sesión tiene una sola fuente de verdad (`Batch::session`) y todas las
entradas de usuario terminan en `State::toggle_session`/`State::finish`
(`src/ui.rs:223`, `:3839-3841`, `src/panel_view.rs:889`, `src/ui.rs:522-526`),
así que el estado mostrado por panel, HUD, bandeja y aviso no puede divergir por
una entrada que se salte el flujo. La emisión de los avisos de sesión está
centralizada y probada en piezas aisladas.

Las incoherencias encontradas son de acabado y de cobertura, no de lógica
central: el aviso flotante se superpone al panel abierto (ambos abajo a la
derecha), el mismo texto de sesión se emite dos veces (aviso + línea de estado),
el aviso puede ser sustituido por la captura siguiente, la garantía «una sola
emisión» se prueba contando literales en el fuente, y varios textos y la
documentación de la sesión siguen en español fijo o desfasados.

## Superficies que anuncian la sesión

| Superficie | Qué muestra | Código |
|---|---|---|
| HUD (persistente, arriba-derecha) | «Sesión de capturas activa», contador, atajo y Detener | `src/view.rs:493-571` |
| Insignia del panel | «Sesión» / «Session» | `src/panel_view.rs:631-638` |
| Botón del panel | icono sesión/detener y etiqueta iniciar/finalizar | `src/panel_view.rs:875-890` |
| Línea de estado del panel | `message.session_started/finished` | `src/ui.rs:1648`, `:1663`; `src/panel_view.rs:901-932` |
| Aviso flotante | una tarjeta de texto `toast.session_started/finished` | `src/ui.rs:1451-1460`; `src/toast.rs:586-603` |
| Bandeja | «Iniciar/Finalizar sesión» y tooltip con el estado | `src/tray_runtime.rs:216-235` |

## Hallazgos

### H1 · Media · Comprobado (geometría) · El aviso flotante se superpone al panel abierto; en sesión puede taparlo de forma persistente

- **Evidencia:** panel y aviso se anclan los dos a la esquina inferior derecha
  del monitor activo: panel con margen e inset de 28 pt (`src/ui.rs:45-46`,
  `:1851-1853`, `:4025-4042`), aviso con 16 pt (`src/toast.rs:113-116`,
  `:1041-1048`). El aviso es `always_on_top` (`src/toast.rs:1140-1149`) y su
  ventana intercepta el ratón (es la misma ventana que tiene los botones de las
  tarjetas de captura). Iniciar o finalizar sesión **no oculta el panel**
  (`src/ui.rs:1619-1665`) y abrir el panel no toca el aviso
  (`src/ui.rs:2321-2326`).
- **Cálculo a 1920×1080, escala 1:** panel 628×198 en
  (1264, 854)–(1892, 1052); aviso de texto 300×60 en
  (1604, 1004)–(1904, 1064). Se solapan 288×48 pt: casi el 77 % de la tarjeta
  de texto cae encima de la zona inferior derecha del panel (barra de acciones y
  línea de estado). Con una pila de capturas fijada en sesión (hasta 372×232,
  `src/toast.rs:2193-2194`) el solape es mucho mayor y **no caduca**: las
  tarjetas de sesión no tienen plazo (`src/toast.rs:546-579`).
- **Consecuencia:** durante 2,8 s tras cada cambio de sesión (o mientras haya
  tarjetas fijas), los controles del panel bajo el aviso no reciben el clic; se
  pierde el clic en el botón de sesión o en las acciones.
- **Propuesta:** coordinar las dos superficies: ocultar el aviso al mostrar el
  panel, colocar el aviso por encima del panel cuando esté visible, u ocultar el
  panel al cambiar de sesión. No tocar el anclaje del aviso sin decidir qué pasa
  cuando el panel está oculto (el caso normal).

### H2 · Baja · Comprobado · Doble aviso al iniciar/finalizar: la misma frase en el aviso y en la línea de estado, más el HUD

- **Evidencia:** `toggle_session` empuja el aviso y además fija
  `self.message` (`src/ui.rs:1635` + `:1648`); `finish` hace lo mismo
  (`src/ui.rs:1662` + `:1663`). Los textos de inicio son idénticos en ES y EN
  (`message.session_started`, `src/i18n.rs:544-547`, y `toast.session_started`,
  `:754-757`). La línea de estado del panel pinta `s.message` en cuanto el panel
  está visible (`src/panel_view.rs:901-932`) y el HUD añade una tercera
  indicación persistente («Sesión de capturas activa», `src/view.rs:524`).
- **Consecuencia:** al iniciar la sesión con el panel abierto se ven a la vez
  tres mensajes del mismo cambio y dos con el texto exacto. Para un lector de
  pantalla, el aviso (`role("status")`, `src/toast.rs:1394-1395`) y la línea de
  estado (`role("status")`, `src/panel_view.rs:912`) anuncian lo mismo dos veces.
- **Propuesta:** una sola superficie de aviso por cambio: p. ej., fijar
  `message` solo si el panel está oculto (`panel_visibility.is_visible()`), o
  quitar el aviso flotante cuando el panel está visible, o hacer los textos
  complementarios en vez de idénticos.

### H3 · Baja · Comprobado · El aviso de sesión puede desaparecer antes de leerse: la captura siguiente lo sustituye

- **Evidencia:** `ToastStack::push` retira las tarjetas de texto antes de empujar
  una captura (`src/toast.rs:544-555`) y `push_message` es exclusivo
  (`:586-602`). La finalización de una captura empuja su tarjeta
  (`src/ui.rs:2659`).
- **Reproducción por código:** iniciar sesión y, en menos de 2,8 s (plazo de
  `MESSAGE_DISMISS_MS`, `src/toast.rs:599`), completar una captura no interactiva
  (Monitor/Principal/Escritorio desde el panel): la tarjeta de la captura
  reemplaza al aviso «Sesión iniciada». También puede ocurrir al terminar la
  sesión con trabajo en curso (permitido: `finish` no mira `busy`,
  `src/ui.rs:1651-1665`): el aviso de fin se emite y la captura que termina
  después lo sustituye. El atajo de sesión **no** puede hacerlo durante la
  selección de región: el bucle modal del selector descarta `WM_HOTKEY`
  (`src/capture.rs:26`, `:2842-2847`); la bandeja sí podría despacharlo, pero no
  se ha verificado en vivo.
- **Consecuencia:** el aviso de sesión no está garantizado; solo la línea de
  estado del panel lo conserva (que es justo la redundancia de H2). Es una
  decisión documentada (`docs/swarm/reports/TOAST-GLASS-01.md:61-68`), pero el
  encargo pide valorar «avisos perdidos».
- **Propuesta:** si el aviso importa, permitir que la tarjeta de texto conviva
  hasta su plazo (o encolar la captura detrás) en vez de retirarla; si no
  importa, quitar el aviso y dejar solo la línea de estado.

### H4 · Media · Comprobado · La garantía «una sola emisión por cambio» se prueba contando literales en el fuente, no comportamiento

- **Evidencia:** `session_notice_is_emitted_exactly_once_per_change`
  (`src/ui.rs:4110-4124`) corta `ui.rs` en el primer `#[cfg(test)]` y cuenta
  `show_session_notice(true/false)`. No comprueba desde qué función se emite, ni
  que `finish()` fuera de sesión no emita nada, ni que `toggle_session` no emita
  al rechazar el inicio por `busy`, ni que el aviso llegue a la pila del `toast`
  real. En estados unitarios `State::toast` es `None` (`src/ui.rs:175-176`), así
  que `show_session_notice` sale sin efecto (`:1451-1452`) y no hay prueba de
  integración estado→aviso.
- **Consecuencia:** mover una llamada de `finish` a `toggle_session` (o dejarla
  en una rama muerta) sigue pasando la prueba mientras el comportamiento cambia.
- **Propuesta:** extraer una función pura
  `session_notice(change: SessionChange) -> Option<&'static str>` usada por
  ambas entradas y probarla (incluido «sin cambio no hay aviso»), o inyectar un
  sumidero de avisos en `State` para la prueba.

### H5 · Baja · Comprobado · Sin pruebas de la insignia/botón de sesión del panel ni del botón Detener del HUD

- **Evidencia:**
  - `panel_view.rs` decide insignia y botón según `batch.in_session()`
    (`:631-638`, `:875-890`), pero ninguna prueba del módulo usa una `State` en
    sesión (no hay coincidencias de `in_session` en su módulo de pruebas).
  - La prueba del HUD solo comprueba que existen las claves
    `session-active/count/shortcut/stop` (`src/view.rs:663-673`), nunca una
    pulsación.
  - `Hud::finish` (`src/ui.rs:522-526`) no tiene prueba; con `Hud::default()`
    `panel` es `None` (`:504-514`) y el botón Detener es un no-op silencioso en
    todos los estados headless/demo. Solo el arranque real lo conecta
    (`:3902-3905`).
  - `hud_keeps_the_dark_default_and_follows_light_preferences`
    (`src/ui.rs:5113-5120`) solo mira valores por defecto.
- **Propuesta:** prueba headless de panel en sesión (insignia «Sesión» presente,
    etiqueta del botón «Finalizar sesión», y ausente al terminar) y una prueba
    del HUD con manejador real o, como mínimo, de una función pura
    `hud_stop_action()` que no dependa del `AppHandle`.

### H6 · Baja · Comprobado · El punto de la línea de estado es verde para cualquier mensaje, también errores

- **Evidencia:** `src/panel_view.rs:917-925` pinta `palette.accent` si `busy` y
  `palette.success` en cualquier otro caso, mire el texto que mire. La línea
  muestra mensajes de error reales: `message.capture_failed`
  (`src/ui.rs:2666`), fallo de copia (`:2730`, `:2776`), de guardado
  (`:2865`), «No se pudo aplicar» (`:3277`) o los del pin (`:3872-3878`). La
  paleta tiene `danger` (`src/panel_theme.rs:136-138`, `:197-198`,
  `:230-231`) que `panel_view` no usa. El rediseño prometía línea de estado
  «ocupado/éxito/aviso» (`docs/swarm/reports/W3-visual-redesign.md:22`).
- **Consecuencia:** un error se presenta con el mismo indicador visual que una
  confirmación.
- **Propuesta:** añadir una severidad al mensaje (`MessageKind`) o clasificarlo
  al pintar; usar `danger` para errores y `success` solo para confirmaciones.

### H7 · Baja · Comprobado · La línea de estado mezcla mensajes traducidos con español fijo

- **Evidencia:** `panel_view` pinta `s.message` sin traducir (`:906`), y varias
  fuentes escriben español directo en `message`: «Aviso descartado.»
  (`src/ui.rs:1537` en `apply_toast_action`), «Se liberó la captura …
  reintentando.» (`:2532-2534`), «Guardado cancelado.» (`:2870`), «No se pudo
  aplicar: …» (`:3277`) y los del pin («Captura fijada en pantalla.», etc.,
  `:3872-3878`). Los de sesión sí están traducidos (`:1648`, `:1663`).
- **Propuesta:** mover esos literales a `i18n.rs` como los de sesión, o
  documentar que solo una parte de la línea de estado es bilingüe.

### H8 · Baja · Comprobado · Los textos de sesión de la bandeja no siguen el idioma

- **Evidencia:** las etiquetas «Iniciar sesión»/«Finalizar sesión»
  (`src/tray_runtime.rs:93-96`) y el tooltip («Capturador — sesión activa · …»,
  `:230-242`) son constantes en español; `TrayStatus` solo lleva
  `session_active` y `captures` (`:188-194`), no idioma. Panel, HUD y aviso sí
  son ES/EN (`src/i18n.rs:663-687`, `:748-757`).
- **Propuesta:** pasar el `Language` en `TrayStatus` y resolver las etiquetas con
  `i18n`, o documentar explícitamente que la bandeja queda en español.

### H9 · Baja · Comprobado · `panel_state`: la restauración tras captura y `reveal_after_capture` son inalcanzables en producción

- **Evidencia:** `Event::CaptureFinished` restaura el panel si `visible`
  (`src/panel_state.rs:313-328`), pero `start_capture` oculta el panel por
  intención (`HideRequested(AutoHide)`) justo antes de `CaptureStarted`
  (`src/ui.rs:2556-2561`). Mientras `capturing` es true, ningún evento puede
  volver a poner `visible` (show/reveal/tray se ignoran y el toggle no abre,
  `src/panel_state.rs:264-308`, `:344-358`). Además
  `set_reveal_after_capture` (`:199-209`) no se llama en producción: solo en
  pruebas (`:541`, `:571`, `:580`).
- **Consecuencia:** la rama `Effect::Show` de `CaptureFinished` y el campo
  `reveal_after_capture` parecen código muerto; las pruebas `:551-575` cubren
  caminos que la app no puede recorrer.
- **Propuesta:** decidir si se quiere «reabrir tras captura» (conectar la
  preferencia) o retirar la rama y el campo; documentar que, por AVI-01, el panel
  no reaparece tras una captura.

### H10 · Baja · Sospecha · El HUD iniciado desde la bandeja puede colocarse en el monitor de la barra de tareas

- **Evidencia:** al iniciar sesión el HUD se coloca con
  `platform::active_display()` (`src/ui.rs:1636-1646`), que resuelve el monitor
  de `GetForegroundWindow` (`src/platform.rs:508-523`). Al pulsar la bandeja, la
  ventana en primer plano pasa a ser la barra de tareas/menú (normalmente monitor
  primario), no la app donde trabajaba el usuario. La prueba manual espera «monitor
  de la ventana activa» (`docs/pruebas.md:59`).
- **Estado:** no comprobado en vivo; depende de qué devuelve Windows tras el
  clic en la bandeja.
- **Propuesta:** recordar el monitor activo antes de abrir el menú de bandeja (o
  usar el del panel) y colocarlo después; mantener `UnderPointer` como reserva.
  Nota: `show_panel` arrastra la misma inconsistencia de comentario «under the
  pointer» (`src/ui.rs:2319-2320`) frente a `active_display` (`:1845-1855`), ya
  señalada en `docs/swarm/reports/REV-09-ventanas.md:53`.

### H11 · Baja · Sospecha · El botón Detener del HUD es enfocable, pero la ventana no recibe foco de teclado

- **Evidencia:** el HUD se crea `no_activate(true)` (`src/ui.rs:101-106`), así
  que no se activa al mostrarse ni al clicarse; el botón se declara
  `focusable(true)` (`src/view.rs:545-557`). El panel resolvió ese problema con
  `PanelActivationPolicy` (armar teclado solo tras un clic deliberado,
  `src/panel_activation.rs:85`, `src/ui.rs:1697-1702`), pero el HUD no tiene
  mecanismo equivalente. El atajo global de sesión sí permite parar sin ratón.
- **Propuesta:** quitar `focusable(true)` al ser un indicador pasivo, o darle el
  mismo armado por clic que el panel, o documentar que Detener es solo ratón.

### H12 · Baja · Comprobado · Documentación desfasada: tamaños del panel/HUD y aviso de sesión ausente de las pruebas manuales

- **Evidencia:**
  - `docs/capturas/README.md:295-308` sigue diciendo panel 660×230/280 y HUD
    350×84 (y `:324`), mientras `src/ui.rs:41-51` define 628×198/248 y 334×68.
  - `docs/capturas/README.md:339-341` describe un botón OCR `(o)` que ya no
    existe en `panel_view` (las pruebas `src/panel_view.rs:1782-1808` impiden
    que vuelva).
  - `docs/pruebas.md:59-60` prueba el HUD, el contador y Detener, pero no
    menciona ni el aviso «Sesión iniciada/finalizada» ni la insignia de sesión
    del panel, que sí existen (`src/ui.rs:1635`, `:1662`;
    `src/panel_view.rs:631-638`).
- **Propuesta:** regenerar/actualizar el README de capturas con las constantes
  actuales y añadir a la lista manual: «al iniciar y al terminar sesión aparece
  una única tarjeta de texto efímera, en el idioma activo, que no se apila; el
  panel muestra la insignia y la línea de estado».

## Coherencias confirmadas (sin acción)

- Una sola fuente del estado de sesión: `Batch::session`; todas las entradas
  (atajo, bandeja, botón del panel, HUD) pasan por `State::toggle_session` o
  `State::finish` (`src/ui.rs:223`, `:522-526`, `:1619-1665`, `:3839-3841`;
  `src/panel_view.rs:889`).
- Emisión única en el código de producción por cambio:
  `show_session_notice(true)` en `src/ui.rs:1635` y `(false)` en `:1662`.
- El aviso de texto es exclusivo, siempre efímero y no se fija en sesión
  (`src/toast.rs:586-621`; prueba `:1932-1956`); una captura lo retira
  (`:1958-1970`).
- `finish` se permite durante una captura y conserva el lote; no cancela el
  trabajo en curso (`src/ui.rs:1651-1665`; prueba `:4048-4068`).
- El HUD se oculta para la instantánea y solo se restaura si la sesión sigue
  activa (`src/ui.rs:2609-2621`, `:2673-2680`), así que terminar la sesión
  mientras el HUD está oculto por una captura no lo resucita.
- Insignia y botón del panel, y estado de la bandeja, derivan del mismo
  `batch.in_session()` (`src/panel_view.rs:631-638`, `:878-890`;
  `src/ui.rs:1345-1350`; `src/tray_runtime.rs:216-235`).
- Los textos de sesión de panel/HUD/aviso existen en ES y EN, con paridad y
  plural (`src/i18n.rs:539-547`, `:643-687`, `:748-757`; pruebas
  `:943-984` y `src/ui.rs:4072-4143`).
- `panel_state` sigue sus reglas documentadas: captura bloquea revelaciones,
  auto-ocultado no actúa durante captura o Ajustes, salir es terminal
  (`src/panel_state.rs:249-388`, pruebas `:390-727`).

## Pruebas existentes y huecos

**Existentes (leídas, no ejecutadas):**

- `src/ui.rs:4048-4068` detener sesión con trabajo en curso conserva el lote.
- `src/ui.rs:4072-4106` una tarjeta de texto por cambio, idioma ES/EN, sin
  apilarse.
- `src/ui.rs:4110-4124` una llamada literal de inicio y otra de cierre.
- `src/ui.rs:4128-4143` mensaje del panel en ES/EN.
- `src/toast.rs:1932-1956`, `:1958-1970`, `:2799-2805` texto efímero,
  exclusivo y sustituido por captura.
- `src/view.rs:663-673` el HUD contiene etiqueta, contador, atajo y Detener.
- `src/tray_runtime.rs:972-993` tooltip según sesión y capturas.

**Huecos:**

1. Ninguna prueba cruza `State::toggle_session/finish` con una pila `toast`
   real: `State::toast` es `None` en las pruebas unitarias
   (`src/ui.rs:175-176`), así que H3 y la integración de H2/H4 no se cubren.
2. La prueba de «una sola emisión» es textual y no comprueba asociación (H4).
3. Sin pruebas de insignia/botón de sesión del panel ni de la pulsación del
   botón Detener del HUD (H5).
4. Sin prueba de que `finish()` sin sesión no emita aviso ni cambie el mensaje.
5. Sin prueba del solape de ventanas (H1) ni de la colocación del HUD por
   monitor (H10): solo se puede verificar en vivo.

## Verificación propuesta (no ejecutada)

Con perfil aislado, para no tocar preferencias reales:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\full-08\LocalAppData"
cargo test --locked ui::tests::session
cargo test --locked toast::tests::message
cargo test --locked panel_state::tests
cargo test --locked panel_view::tests
```

Y la comprobación visual del solape (H1), con la app y preferencias en ese
mismo perfil aislado: abrir el panel, iniciar sesión (Ctrl+Mayús+Impr Pant) y
observar si la tarjeta de texto cubre la barra de acciones del panel; repetir
con varias capturas en sesión y el panel abierto.

## Límites

- No se compiló, no se corrieron pruebas y no se abrió la app: H1 se deduce de
  medidas y anclajes del código, H10/H11 dependen de comportamiento de Windows
  que solo se ve en vivo.
- La implementación de Rune (dependencia git) solo se consultó de forma puntual
  para entender el orden `poll`→`update`; no se revisó su parte de ventanas, así
  que H10/H11 siguen siendo sospechas.
- No se tocaron registro, preferencias reales ni `LOCALAPPDATA` real; todos los
  comandos propuestos usan un perfil aislado bajo `%TEMP%\opencode`.
