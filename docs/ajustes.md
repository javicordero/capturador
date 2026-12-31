# Guía de Ajustes de Capturador

Este documento reúne el **detalle técnico** que se ha retirado de la ventana de
Ajustes. En la interfaz solo quedan etiquetas cortas y, cuando aporta, una pista
de una línea; el texto largo de cada opción vive en
[`src/settings_texts.rs`](../src/settings_texts.rs) (`detail_es` / `detail_en`)
y aquí, para que un tooltip pueda enlazar o un usuario pueda consultarlo sin
abrir código.

- Uso normal **sin administrador** y **sin conexión**: nada se envía a la red.
- Todas las opciones se aplican por una acción explícita y se pueden deshacer
  desde la propia app. **Impr Pant no se toma al arrancar**: el arranque solo
  mantiene o libera lo que Capturador ya posee, y la toma requiere tu
  aprobación (la tarea del instalador o el botón de Ajustes).
- Documento de usuario, no de desarrollo. El contrato de claves está al final.

## Dónde se guarda todo

| Dato | Ubicación | Notas |
|---|---|---|
| Ajustes | `%LOCALAPPDATA%\Capturador\preferences.json` | JSON versionado (`version` = 1), escrito de forma atómica. Un archivo ilegible o de una versión más nueva **no se sobrescribe**: la app avisa y conserva el original. |
| Historial | Carpeta local de datos del usuario (por defecto bajo `%LOCALAPPDATA%\Capturador`) | Copias gestionadas, con metadatos e identificadores estables. Independiente del portapapeles. |
| Inicio automático | Windows: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, valor `Capturador`. Linux: `$XDG_CONFIG_HOME/autostart/capturador.desktop` (`~/.config/autostart` por defecto) | Solo tu cuenta. Desactivarlo borra únicamente esa entrada. |
| Impr Pant | `HKCU\Control Panel\Keyboard`, DWORD `PrintScreenKeyForSnippingEnabled` | `1` o ausente: Impr Pant abre Recortes. `0`: la tecla queda disponible para Capturador. Solo cambia con tu aprobación (tarea del instalador o acción en Ajustes), nunca al arrancar por su cuenta. Para deshacerlo sin la app, usa Configuración de Windows (Accesibilidad → Teclado). |
| Respaldo de Impr Pant | `HKCU\Software\Capturador\PrintScreen` (registro de propiedad) y espejo en `preferences.json` | Guarda el valor anterior, el valor que escribió Capturador y quién lo cambió. Es el respaldo canónico: sobrevive al borrado de `%LOCALAPPDATA%\Capturador`. Solo se restaura si el valor actual sigue siendo el escrito por Capturador. |

Ninguna opción escribe en `HKLM` ni cambia ajustes del sistema fuera de tu
cuenta: el inicio automático (la clave `Run` en Windows o el autostart XDG en
Linux), el interruptor de Impr Pant
(`HKCU\Control Panel\Keyboard`) y su respaldo
(`HKCU\Software\Capturador\PrintScreen`). La política de equipo de Impr Pant se
lee, nunca se escribe. Si un archivo de preferencias está dañado, la app no lo
reescribe a ciegas: conserva una copia y avisa.

## General

### Idioma
Cambia el idioma del panel y del indicador entre español e inglés. Se aplica al
instante y se guarda en `preferences.json` (`language`). Sin idioma guardado se
usa el de la interfaz de Windows: español si el locale primario es `es`
(`es-ES`, `es-MX`…) e inglés para cualquier otro; un valor guardado se respeta
y no se migra. Las secciones que aún no estén traducidas conservan el texto en
español hasta completarse; no hay recarga ni reinicio.

### Inicio automático (Windows y Linux)
En Windows la opción se llama «Iniciar con Windows» / *Start with Windows* y
añade o quita la entrada de inicio de tu cuenta
(`HKCU\...\Run\Capturador`, cadena `REG_SZ` con la ruta del ejecutable). En

Linux se llama «Abrir al iniciar sesión» / *Launch at login* y escribe o borra
`$XDG_CONFIG_HOME/autostart/capturador.desktop` (`~/.config/autostart` por
defecto) con `Exec` apuntando al ejecutable actual. La entrada incluye el
argumento `--background`: al entrar en la sesión Capturador queda residente en
la bandeja con el panel oculto, sin abrir ni enfocar ninguna ventana; abrirlo a
mano (o desde el menú) sigue mostrando el panel. La app relee la entrada tras
escribir para verificar y, si falla, revierte el estado visible. **No** se
activa sola al arrancar ni en el primer inicio; el instalador puede ofrecerla,
pero solo con consentimiento explícito. Si ya existía una entrada del formato
anterior que apunta exactamente a este ejecutable, la app le añade
`--background` una sola vez sin activar ni desactivar el inicio. Desactivar
borra solo esa entrada; si no existía, la operación termina correctamente.

### Ocultar al cambiar de app
Oculta el panel cuando otra ventana recibe el foco. Nunca se oculta mientras hay
una captura, un guardado o un diálogo en curso. La app sigue residente en la
bandeja del sistema y se reabre desde allí o con su atajo. Se guarda como
`auto_hide_panel` y está apagado por defecto.

### Tema
`system` (predeterminado), `light` o `dark`. Se guarda el código estable, no el
color resuelto: «sistema» se resuelve en cada arranque consultando el tema de
Windows, así que cambiar el tema del sistema se refleja sin tocar Capturador.
Un valor ya guardado no se migra. Revertir: elige «Sistema», «Claro» u «Oscuro».

### Sonido al capturar
Interruptor **activado por defecto**. Reproduce un aviso sonoro breve solo
cuando una captura termina correctamente: no suena al cancelar ni si la captura
falla. Suena una vez por captura completada (con un debounce de 400 ms para las
ráfagas), también durante una sesión. Se guarda como `capture_sound` y se puede
apagar aquí.

### Guardar original HDR (Windows)
El PNG se guarda, copia y pega siempre en SDR, con los colores que se ven en la
pantalla. Con este interruptor, **apagado por defecto**, una captura de un
monitor HDR con brillos o colores que no caben en SDR añade además un JPEG XR
sin pérdida (`.jxr`) con el mismo nombre. Si todo cabe en SDR no se crea. Al
guardar la captura se copian los dos archivos; el portapapeles y el arrastre
llevan solo el PNG. Mientras dura la captura retiene 8 bytes por píxel de los
monitores HDR (unos 66 MB en 4K). La captura con scroll conserva los
colores de la pantalla, pero ni ella ni las imágenes combinadas dejan original
HDR. Se guarda como `keep_hdr_original`.

### Estado de los atajos
Es información que aporta la app tras llamar a `RegisterHotKey`: el panel no
registra atajos por su cuenta. Si el registro falla (por ejemplo, porque otra
aplicación ya usa esa combinación), la app avisa y revierte el cambio, y el
panel vuelve al último valor confirmado. La tarjeta de Impr Pant sí muestra y
cambia el interruptor de Windows, siempre con confirmación y respaldo (ver
«Impr Pant»).

### Restablecer valores
Devuelve tema del sistema, español, atajos de fábrica y el sonido al capturar
activado. No borra capturas, archivos, historial ni ajustes de Windows, y
conserva el respaldo de Impr Pant (no lo restaura ni lo toma por su cuenta).
Exige una segunda pulsación (o Enter) para confirmar; Esc o cambiar de
apartado lo cancela. El botón solo toma el color de peligro mientras espera
esa segunda pulsación. La confirmación se arma solo en
memoria: no se guarda nada hasta la segunda pulsación.

## Atajos de teclado

Cuatro acciones principales: **Capturar** (sustituye el lote), **Iniciar o
capturar en sesión**, **Finalizar sesión** y **Guardar captura o lote**
(diálogo de guardado desde cualquier aplicación). La tarjeta **Atajo de
captura** permite editar el atajo principal y su alternativa. El atajo de sesión inicia la sesión si
no la hay (con su primera captura) y, con sesión activa, captura y añade al
lote: **nunca la finaliza**. Para terminarla están su propio atajo, el botón
del panel, la bandeja y el botón Detener del indicador. La bandeja y el botón
del panel siguen alternando iniciar/finalizar. Capturar con una sesión activa
añade al lote automáticamente; no hay un atajo aparte para «Capturar y añadir».

- Valores de fábrica: `Impr Pant`, `Ctrl+Impr Pant`, `Ctrl+Mayús+Impr Pant`
  (finalizar) y `Ctrl+Mayús+S` (guardado). Los atajos son cadenas opacas en
  `preferences.json` (`hotkeys.capture`, `hotkeys.session_toggle`,
  `hotkeys.session_finish`, `hotkeys.save_batch`). Un archivo antiguo con
  `hotkeys.capture_append` carga sin error: esa clave se ignora y se borra al
  guardar. El antiguo valor de sesión `Ctrl+Mayús+Impr Pant` se migra a
  `Ctrl+Impr Pant`; si choca con otro atajo, la sesión pasa a
  `Ctrl+Alt+Impr Pant` y se conserva el atajo del usuario. Un archivo sin
  `hotkeys.session_finish` recibe el defecto `Ctrl+Mayús+Impr Pant`: la
  combinación que antes finalizaba sigue finalizando, ahora en su ranura.
- Finalizar sin sesión activa no hace nada (sin aviso).
- Al pulsar una fila se espera la combinación; Esc cancela y conserva la
  anterior. Valen letras, F1–F24 e Impr Pant; no valen modificadores solos ni
  teclas multimedia.
- Dos acciones con la misma combinación se avisan pero no se bloquean en el
  panel: quien puede registrar y revertir es la app.
- Revertir: vuelve a escribir el atajo anterior o restablece los valores.

## Captura

### Modos
Región (recuadro libre sobre el escritorio congelado), ventana visible elegida,
monitor bajo el puntero, monitor principal y escritorio virtual completo. Impr
Pant siempre lanza **región**; los demás modos se eligen de forma explícita en el
panel. Las ventanas ocluidas no se capturan.

### Formato
PNG sin pérdida. Fijar o combinar nunca modifica la captura original: el
resultado se crea en memoria como una captura nueva y, al guardar, se escribe un
archivo nuevo sin sobrescribir.

### Exclusión
El panel, el indicador, la galería y las ventanas fijadas se excluyen del motor
de captura propio (exclusión de captura de Windows, en uso normal). Una captura
del escritorio completo no incluye esas superficies.

### Impr Pant
La casilla «Usar Capturador como aplicación predeterminada para Impr Pant» se
ofrece **solo en el instalador**, marcada por defecto, con consentimiento
visible, verificación física y reversión. Es independiente del atajo elegido en
la app: la tarea del instalador decide si se toma Impr Pant al instalar y la
fila «Capturar» de Ajustes decide qué atajo registra Capturador después.

En **Ajustes → Atajos de teclado** estas tarjetas permiten configurar Impr Pant:

- **Atajo de captura**: pulsa «Capturar» o «Atajo alternativo» y escribe la
  combinación. Si Impr Pant no está disponible, se usa la alternativa
  (`Ctrl+Alt+C` de fábrica) y, si está ocupada, se prueba `Ctrl+Alt+X`.
- **Impr Pant en Windows**: el **estado** (quién abre Impr Pant), la **entrega**
  (registro aceptado o verificada) y el **respaldo** (valor anterior y su
  origen), con las acciones **Usar Capturador**, **Restaurar ajuste** y
  **Comprobar entrega** según el estado.

Tomar Impr Pant es siempre **explícito**: se pide confirmación, se guarda el
valor actual y solo entonces se escribe `0` en el DWORD. El **arranque no toma
Impr Pant por su cuenta**: si ya hay un cambio de Capturador pendiente, lo
mantiene o lo libera según el atajo elegido; si no lo hay, no escribe nada. Sin
aprobación, la captura usa `Ctrl+Alt+C` (o `Ctrl+Alt+X` si está ocupado).

Restaurar también es condicional: solo se devuelve el valor anterior si el
actual sigue siendo exactamente el que escribió Capturador. Si cambió (por
ejemplo, desde Configuración de Windows), se avisa y **no se toca** para no
pisar tu cambio. Al desinstalar se aplica la misma regla, sin preguntar.

La **entrega de la tecla no se presume**: que Windows acepte el registro no
significa que la tecla llegue a Capturador. Tras registrarla, la app pide
pulsar Impr Pant y lo comprueba durante 15 s; si no llega, lo dice y sugiere
otra combinación. Windows puede pedir **cerrar sesión** y volver a entrar para
que la tecla cambie de dueño.

### Impr Pant bloqueado
Si la política de equipo `MakePrintScreenKeyYieldable` (en `HKLM`, Explorer)
está en `0`, Windows retiene la tecla y ninguna aplicación puede
interceptarla. Capturador **no** cambia políticas de equipo (requeriría
administrador y no es reversible de forma segura): usa **Ctrl+Alt+C** como
alternativa por defecto y **Ctrl+Alt+X** como reserva ya probada cuando el
atajo principal no está disponible.

## Archivos

### Carpeta de datos
`%LOCALAPPDATA%\Capturador`. Contiene `preferences.json`, el historial y las
copias gestionadas. Es por usuario: no hay ajustes globales del sistema.

## Historial

### Conservar durante, máximo de capturas, espacio máximo
Límites de retención en días, número de copias y MB totales. Guardar la
retención **no borra nada**: solo cambia la política que usará la vista previa de
limpieza. «Sin límite» desactiva ese límite concreto.

### Proteger las más recientes
Reserva las N copias más nuevas aunque superen los demás límites. «Ninguna»
desactiva la reserva y deja que los límites liberen lo que corresponda.

### Limpieza / Revisar / Borrar
Solo se actúa sobre copias **gestionadas** por Capturador, nunca sobre archivos
ajenos, importados o activos, ni siguiendo enlaces o uniones fuera del almacén.
La vista previa calcula qué se liberaría; la confirmación borra únicamente esas
candidatas. Sin vista previa pendiente, el botón de borrar no hace nada.

### Historial local
Al entrar se consulta el historial salvo que haya una revisión pendiente.
«Actualizar» vuelve a leer las copias y muestra su número y el tamaño de sus
PNG. «Abrir» muestra la carpeta del historial en el gestor de archivos.
Las capturas del lote actual y los PNG temporales del portapapeles se
gestionan por separado.

## Privacidad

### Red
Sin telemetría, sin cuentas y sin envío de imágenes o texto. La app funciona
completamente sin conexión.

### Permisos
Todo corre con tu cuenta de usuario. Usar la app no requiere elevación; solo el
instalador puede pedir permisos si eliges una carpeta protegida como destino.

## Avisos y estados

| Aviso | Qué significa | Qué hacer |
|---|---|---|
| Tecla no válida como atajo | Modificador solo o tecla multimedia | Pulsa una letra, F1–F24 o Impr Pant |
| Atajo vacío no válido | Se intentó guardar una combinación en blanco | Pulsa una combinación real |
| Atajo en uso | Dos acciones comparten combinación | Cambia una de las dos |
| Atajo no aplicado | Windows rechazó la combinación | Elige otra; se conserva la anterior |
| Impr Pant bloqueado | Una política de equipo retiene la tecla | Usa Ctrl+Alt+C (o Ctrl+Alt+X si está ocupada) |
| Impr Pant ocupado | Otra aplicación ya usa esa combinación | Elige otra; la anterior sigue activa |
| Entrega sin verificar | Windows aceptó el registro, pero la tecla no llegó en 15 s | Pulsa Impr Pant para comprobar o elige otra combinación |
| Impr Pant cambiado por otro | El valor actual no es el que escribió Capturador | No se restaura para no pisar tu cambio; revísalo en Configuración de Windows o vuelve a tomar el atajo |
| Respaldo de Impr Pant incompleto | El registro no permite restaurar con seguridad | No se revierte a ciegas; descarta el respaldo o vuelve a tomar |
| Cierre de sesión pendiente | Windows puede seguir usando la tecla hasta una sesión nueva | Cierra sesión y vuelve a entrar si Impr Pant no llega a Capturador |
| Cambio revertido por la app | El anfitrión no pudo aplicar o guardar | Revisa el aviso; el valor anterior sigue activo |

El aviso flotante de cada captura suelta se oculta solo a los **4,5 s** y las
tarjetas de texto también caducan por su cuenta. Durante una sesión de
capturas las capturas **no caducan por tiempo**: se apilan hasta cuatro y solo
se retira la más antigua cuando una nueva supera ese tope. Al iniciar cualquier
captura (en sesión o fuera de ella) el aviso se oculta momentáneamente y su
reloj se congela; al terminar o cancelar reaparece con el tiempo restante
exacto. El hueco entre tarjetas se mantiene.
La barra de acciones de cada captura solo aparece al mover el puntero por
encima, superpuesta a la miniatura y sin agrandar la tarjeta; si el aviso
aparece bajo un puntero quieto, no se muestra hasta que este se mueve.

## Contrato de claves (para la vista y ui.rs)

- Catálogo: `crate::settings_texts::TEXTS`, ordenado por `key`.
- API: `get(key)`, `all()`, `label(key, Lang)` (fallback a la clave),
  `label_or_key`, `hint(key, Lang)`, `detail(key, Lang)`, `has_key`, `keys`.
- Claves: `settings.<apartado>.<id de fila>` para las filas de cada apartado,
  `settings.section.<apartado>` para títulos con su pista y detalle,
  `settings.retention.*` para etiquetas de opción y `settings.status.*` para
  estados y errores visibles.
- Las etiquetas no llevan rutas de registro, nombres de archivo de preferencias
  ni formatos internos: eso vive en `detail_es`/`detail_en` (tooltip) y en este
  documento.
