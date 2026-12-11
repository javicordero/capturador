# SET-PRINTSCREEN-NOTICE · Aviso honesto de Impr Pant en Ajustes

Fecha: 2026-12-09. Contrato leído en `docs/swarm/reports/PS-LIVE-01.md`.
Escritor único de `src/settings_view.rs`, `src/settings_texts.rs` y
`src/i18n.rs` (este último no necesitó cambios). No se editaron `ui.rs`,
`hotkeys.rs`, `hotkey_host.rs` ni `printscreen.rs`. Sin release, instalador,
registro real ni preferencias del usuario.

## Cambios

- `src/settings_view.rs:1734` y `:1829-1930` — `printscreen_advice` decide el
  aviso de la tarjeta Impr Pant con prioridad: aviso del anfitrión > error de
  lectura > política de equipo > ajuste pendiente (Recortes/indefinido) >
  disponible. Devuelve una línea visible y, si aporta, detalle para el tooltip.
- `src/settings_view.rs:1700-1732` — botón de la fila: «Usar Capturador» para
  arreglar, «Revertir ajuste de Impr Pant» solo con `can_revert`,
  «Ya está configurado», «No disponible» o «Bloqueado por política» cuando no
  hay acción posible. Con política bloqueante queda deshabilitado.
- `src/settings_view.rs:1891` — `alternate_capture_available`: Ctrl+Alt+X solo
  se ofrece si es el atajo de captura confirmado. `RuntimeStatus` no publica
  `alternate_capture()` y `ui.rs` no es editable en esta tarea, así que la
  vista no puede afirmar que el registro automático exista; queda documentado
  como contrato pendiente del anfitrión.
- `src/settings_view.rs:1902` — el error de lectura conserva el dato del
  anfitrión y solo traduce al inglés la parte fija.
- `src/settings_texts.rs:619-671` — claves nuevas `settings.printscreen.*`
  (alternate, available, blocked, fix, turn_off, unreadable) en ES/EN.
- `src/settings_texts.rs:871-877` — el texto de política ya no promete el atajo
  alternativo: solo se ofrece si está registrado.
- `src/settings.rs:4268,4294,4314,4339` (solo pruebas) — etiquetas nuevas y la
  prueba de política actualizada: la vista ya la respeta y deshabilita el cambio.

## Textos finales (ES / EN)

- Bloqueado: «Impr Pant lo recibe Recortes de Windows. Mientras siga así,
  Capturador no verá la tecla.» / «Print Screen goes to Snipping Tool. While
  that stays on, Capturador will not see the key.»
- Salida visible: «Desactívalo en Windows.» / «Turn it off in Windows.»
- Detalle (tooltip): «Puedes desactivarlo para Capturador (se guarda el valor
  anterior para revertir). Windows puede pedir cerrar sesión y volver a entrar.»
  + «Desactívalo en Configuración de Windows: Accesibilidad → Teclado → «Usar
  el botón Impr Pant para abrir Recortes»».
- Alternativa, solo si está confirmada: «Usar Ctrl+Alt+X.» / «Use Ctrl+Alt+X.»
- Disponible (valor 0): «Impr Pant está disponible para Capturador (la entrega
  real no se comprueba).»
- No disponible/sin leer: se conserva el mensaje del anfitrión; en inglés se
  traduce el prefijo «No se pudo leer el ajuste de Impr Pant:» por «Could not
  read the Print Screen setting:».

## Pruebas

- `src/settings_view.rs:5947` — decisión mostrar/ocultar por estado, política,
  prioridad del aviso del anfitrión y que **no** se promete Ctrl+Alt+X sin
  registrarlo; con Ctrl+Alt+X confirmado sí aparece.
- `src/settings_view.rs:6006` — paridad ES/EN: el inglés no deja frases
  españolas del aviso y difiere del español en los tres estados.
- Actualizadas las pruebas de botones y nota de Impr Pant.

## Verificación

- `cargo check --locked --tests` → OK.
- `cargo test --locked` → **795 passed, 0 failed, 3 ignored**.
- `cargo build --locked` → OK; binario en `target\debug\capturador.exe`.

## Qué debe ver el usuario

En Ajustes → Capturas, con Impr Pant en Recortes: el estado «Windows usa
Recortes», el botón «Usar Capturador» y una nota que dice que Recortes recibe la
tecla y Capturador no la verá, con la indicación de desactivarlo en Windows. Si
Ctrl+Alt+X está confirmado como atajo, la nota añade «Usar Ctrl+Alt+X.»; si no,
no lo promete.

## Pendiente

- Validación manual en pantalla real (DPI 175 %) y con Recortes activo.
- Exponer `alternate_capture()` en `RuntimeStatus` (o en el estado de la
  ventana) para poder ofrecer también el alternativo automático de `ui.rs`;
  hoy solo se ofrece cuando es el atajo de captura confirmado.
