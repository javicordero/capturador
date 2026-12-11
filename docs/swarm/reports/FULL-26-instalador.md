# FULL-26 · Instalador y desinstalación

- **Proyecto:** Capturador (Rust 2024, Windows, GUI Rune).
- **Alcance:** `packaging/capturador.iss`, `packaging/impr-pant-guia.txt`,
  `packaging/README.md`, `docs/instalador.md`, coherencia con
  `src/printscreen_setup.rs`, `src/printscreen.rs`, `src/ui.rs`,
  `src/settings_view.rs` y `docs/ajustes.md`.
- **Método:** revisión estática de solo lectura. No se compiló con ISCC, no se
  ejecutó el instalador ni el desinstalador, no se lanzó la app y no se tocó el
  registro ni preferencias reales. Los hallazgos son de código/documentación,
  no de ejecución.
- **Contexto de decisión:** `docs/swarm/reports/ISS-PS-01.md` registra que la
  escritura incondicional de `[Registry]` fue una decisión explícita del
  usuario. Este informe no la revierte a ciegas: señala las contradicciones de
  consentimiento, reversión y documentación que siguen abiertas.

## Resumen

| ID | Severidad | Tipo | Tema |
|---|---|---|---|
| H-01 | Alta | Comprobado | La casilla de Impr Pant no condiciona la escritura del registro (tampoco en instalación silenciosa) |
| H-02 | Alta | Comprobado | La guía instalada/mostrada afirma que el instalador no cambia preferencias y que desinstalar no cambia el interruptor |
| H-03 | Media | Comprobado | `docs/instalador.md` y `packaging/README.md` describen el instalador como si no tuviera `[Registry]` |
| H-04 | Media | Comprobado | Desinstalar borra el valor en vez de restaurar el anterior; se pierde el valor previo |
| H-05 | Media | Comprobado | Actualizar reinstala y vuelve a escribir `0`, pisando la reversión del usuario |
| H-06 | Media | Comprobado | No hay verificación tras escribir ni comprobación de la directiva de equipo |
| H-07 | Media | Comprobado | La reversión «desde Ajustes de Capturador» ya no existe en la UI; el arranque vuelve a aplicar el ajuste |
| H-08 | Media | Comprobado | `printscreen_setup.rs` afirma que Capturador no puede cambiar ni lee/escribe la preferencia |
| H-09 | Baja | Comprobado | `docs/ajustes.md` dice que el instalador puede pedir permisos para una carpeta protegida, pero la ruta es fija |
| H-10 | Baja | Sospecha | Una ejecución elevada o con credenciales de otro administrador instalaría en el perfil de esa cuenta |
| H-11 | Baja | Comprobado | El comentario del `.iss` apunta a un `ISCC.exe` de `Program Files` que no existe en este entorno |

## Hallazgos

### H-01 · La casilla de Impr Pant no controla la escritura del registro

- **Archivo:línea:** `packaging/capturador.iss:131`, con
  `packaging/capturador.iss:98`, `:120`, `:155`, `:167-172`; contraste en
  `docs/instalador.md:244-245`, `docs/fase-1.md:37` y `docs/ajustes.md:117-120`.
- **Tipo:** Comprobado (estático: la entrada de `[Registry]` no tiene condición
  `Tasks:`; semántica documentada de Inno).
- **Severidad:** Alta.
- **Evidencia:**
  - `[Registry]` escribe `PrintScreenKeyForSnippingEnabled=0` sin `Tasks:` ni
    ninguna otra condición (`packaging/capturador.iss:131`).
  - La tarea `printscreen` (`:98`) solo controla la página de explicación
    (`ShouldSkipPage`, `:167-172`) y la entrada `[Run]` de la guía
    (`:120`, que además lleva `skipifsilent`). No controla `[Registry]`.
  - El texto de la propia página dice: «Si no quieres tocar la configuración de
    Windows, vuelve a la página anterior y desmarca la casilla»
    (`packaging/capturador.iss:155`). Desmarcarla no impide la escritura.
  - En instalación silenciosa (`/SILENT`, `/VERYSILENT` o
    `/TASKS="!printscreen"`) la entrada `[Registry]` se procesa igualmente; el
    único `skipifsilent` está en `[Run]` (`:120`).
  - `docs/instalador.md:244-245` promete: «Si la casilla se desmarca, no se abre
    Configuración, no se lanza el flag y la configuración existente del usuario
    queda intacta». `docs/fase-1.md:37` dice que desmarcarla «se omite ese paso
    y se conserva la configuración existente».
- **Propuesta:**
  - Opción A (consentimiento): condicionar la entrada a `Tasks: printscreen`
    (Inno admite `Tasks` en `[Registry]`; confirmarlo con ISCC cuando se
    autorice compilar) o retirar `[Registry]` y dejar que la app aplique el
    ajuste con su respaldo exacto.
  - Opción B (mantener la decisión de escritura incondicional): corregir todos
    los textos y documentos para decir que el ajuste se escribe siempre, incluso
    al desmarcar o en silencio; eliminar la promesa de `:155` y actualizar
    `docs/fase-1.md:37`, `docs/instalador.md:244-245` y `docs/ajustes.md:117-120`.

### H-02 · La guía de Impr Pant contradice a `[Registry]`

- **Archivo:línea:** `packaging/impr-pant-guia.txt:8` y `:28`;
  `packaging/capturador.iss:73` (`InfoAfterFile`) y `:105` (se instala como
  `Guia-ImprPant.txt`).
- **Tipo:** Comprobado.
- **Severidad:** Alta.
- **Evidencia:**
  - La guía, que se muestra al final del instalador y queda instalada, afirma:
    «El instalador no cambia preferencias de Windows»
    (`packaging/impr-pant-guia.txt:8`).
  - También afirma: «Desinstalar no cambia el interruptor de Impr Pant de
    Windows ni borra Recortes» (`:28`), pero `uninsdeletevalue` borra el valor
    al desinstalar (`packaging/capturador.iss:131`).
  - La guía es `InfoAfterFile` (`packaging/capturador.iss:73`) y se muestra
    aunque la tarea `printscreen` esté desmarcada; en ese caso el usuario ve un
    texto sobre una opción que no eligió y una afirmación falsa sobre el
    registro.
  - La página de explicación del instalador dice lo contrario: «este
    instalador desactiva para tu cuenta el interruptor de Windows»
    (`packaging/capturador.iss:142`) y «Desinstalar Capturador elimina el
    valor» (`:154`).
- **Propuesta:** reescribir la guía para que coincida con el comportamiento
  real (qué se escribe, qué se borra al desinstalar y cómo revertir) o retirar
  la escritura del instalador. Si se mantiene la guía, revisar también que se
  muestre solo cuando tenga sentido.

### H-03 · `docs/instalador.md` y `packaging/README.md` están desactualizados

- **Archivo:línea:** `docs/instalador.md:27-29`, `:139-143`, `:151`,
  `:162-167`, `:196-201`, `:208-212`, `:276-277`, `:306-308`, `:391-397`,
  `:443-446`, `:451-452`; `packaging/README.md:39`, `:143-146`, `:157-158`,
  `:161-162`, `:185-186`, `:230-232`, `:289-291`.
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - `docs/instalador.md` afirma repetidamente que el instalador «no escribe
    claves de registro» (`:27-29`), que «Sin sección `[Registry]`» (`:139-143`),
    que «no tiene sección `[Registry]`» (`:151`), que «No toca»
    `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` (`:162-167`),
    que «No se escribe `PrintScreenKeyForSnippingEnabled`» (`:208-212`) y que
    `[Registry]` está «ausente» (`:306-308`). Todas son falsas desde
    `packaging/capturador.iss:131`.
  - La tabla «Qué escribe exactamente y qué no» (`docs/instalador.md:154-160`)
    no incluye el valor de Impr Pant.
  - La sección de reversión dice que «Desinstalar tampoco lo revierte ni lo
    modifica» (`:276-277`), pero `uninsdeletevalue` lo borra.
  - `packaging/README.md:143-146` dice que la tarea no escribe el ajuste y que
    no hay `[Registry]`; `:157-158` dice que no lo modifica ni lo lee;
    `:185-186` dice que no se reescribe al actualizar, arrancar ni desinstalar;
    `:230-232` dice que actualizar no reaplica la configuración. El
    `[Registry]` se procesa en cada instalación/actualización.
  - El propio `ISS-PS-01.md:73-79` ya dejó anotada la actualización pendiente de
    `docs/instalador.md` y de la guía.
- **Propuesta:** actualizar los documentos para describir el `[Registry]`, la
  eliminación al desinstalar, la reaplicación al actualizar y el valor previo
  no conservado; corregir la tabla, la revisión estática, la sección de
  reversión, los bloqueos y la checklist (I-14, I-17). Mantener `docs/fase-1.md`
  sincronizado con la decisión vigente.

### H-04 · Desinstalar borra el valor en vez de restaurar el anterior

- **Archivo:línea:** `packaging/capturador.iss:131` (`uninsdeletevalue`) y
  `:130` (comentario que remite la reversión exacta a la app); contraste con
  `docs/fase-1.md:39`, `docs/instalador.md:276-277`,
  `packaging/impr-pant-guia.txt:28` y `docs/swarm/reports/ISS-PS-01.md:16-18`,
  `:68-71`.
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - El instalador escribe `0` sin leer ni guardar el valor previo
    (`packaging/capturador.iss:131`); `uninsdeletevalue` hace que el
    desinstalador borre el valor, sea cual sea su valor actual.
  - Si antes de instalar el valor era `0` por una elección del usuario u otra
    app, tras desinstalar pasa a no existir y Windows aplica su valor por
    defecto (Impr Pant abre Recortes). Si era `1`, el resultado efectivo es
    equivalente, pero se pierde el valor explícito.
  - El comentario del script dice que «la reversión exacta vive en la app»
    (`packaging/capturador.iss:130`), pero la app solo guarda el previo cuando
    es ella la que escribe `0` (`src/printscreen.rs:515-523`, `:550-573`;
    `src/ui.rs:2027-2110`). Si el instalador ya dejó `0`, el arranque de la app
    no captura ningún previo y no puede revertir exactamente el cambio del
    instalador.
  - `docs/fase-1.md:39` dice que no se reescribirá «en silencio al actualizar,
    arrancar o desinstalar»; `ISS-PS-01.md:68-71` ya reconoce que el
    desinstalador elimina el valor en vez de restaurarlo.
- **Propuesta:** si se mantiene la escritura, capturar el valor previo antes de
  escribir (por ejemplo en `[Code]`, en `PrepareToInstall`), guardarlo en un
  sitio que el desinstalador pueda leer y restaurarlo en
  `CurUninstallStepChanged`, en lugar de `uninsdeletevalue`. Alternativa más
  simple: retirar `[Registry]` y delegar en la app, que ya conserva el valor
  exacto. Si se mantiene el borrado, documentarlo en todos los textos de
  usuario y en la app.

### H-05 · Actualizar reaplica `0` y pisa la reversión del usuario

- **Archivo:línea:** `packaging/capturador.iss:64` (`UsePreviousTasks=no`),
  `:131`; contraste con `packaging/README.md:185-186`, `:230-232`,
  `docs/fase-1.md:39` y `docs/instalador.md:276`.
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - Cada instalación/actualización procesa `[Registry]` y vuelve a escribir
    `0` (`packaging/capturador.iss:131`).
  - `UsePreviousTasks=no` (`:64`) hace que la tarea vuelva a aparecer marcada en
    cada actualización, pero aunque se desmarque, `[Registry]` se procesa.
  - `packaging/README.md:185-186` y `:230-232` afirman que no se reescribe al
    actualizar y que actualizar no reaplica la configuración de Impr Pant.
    `docs/fase-1.md:39` lo prohíbe expresamente.
- **Propuesta:** condicionar la escritura a la tarea o comprobar antes el valor
  actual; como mínimo, corregir la documentación y avisar en la página de
  tareas de que la actualización volverá a escribir `0`.

### H-06 · Sin verificación tras escribir ni comprobación de la directiva

- **Archivo:línea:** `packaging/capturador.iss:131` y `:174-189` (el único
  código de registro del `.iss` es la consulta/borrado de `Run` al
  desinstalar).
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - Tras escribir el valor no se relee para confirmar que quedó `0` ni se
    comprueba `MakePrintScreenKeyYieldable`. La app sí tiene esa lógica
    (`src/printscreen.rs:186-188` para la política y `:461-480` para la
    verificación), pero el instalador no la usa.
  - La página del instalador puede prometer Impr Pant para Capturador
    (`packaging/capturador.iss:142`) aunque una directiva de equipo retenga la
    tecla; en ese caso la escritura no logra el objetivo.
  - Inno abortaría si `RegSetValue` fallara, pero el éxito de la escritura no
    demuestra que la tecla quede disponible.
- **Propuesta:** en `[Code]`, tras la instalación (`ssPostInstall` o
  equivalente), leer el valor y la política y mostrar una advertencia si no
  quedó `0` o si la directiva bloquea Impr Pant; o delegar el ajuste en la app,
  que ya verifica y ofrece el atajo alternativo.

### H-07 · La reversión «desde Ajustes» ya no existe y el arranque vuelve a aplicar

- **Archivo:línea:** `packaging/capturador.iss:153`; contraste con
  `src/settings_view.rs:2956-2965`, `docs/ajustes.md:137-140`,
  `src/ui.rs:2119-2127` y `docs/pruebas.md:339`.
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - La página del instalador dice que se puede «revertir el ajuste desde
    Ajustes de Capturador» (`packaging/capturador.iss:153`).
  - La tarjeta de Impr Pant se retiró de Ajustes: `src/settings_view.rs:2956-2965`
    declara las acciones como «solo del anfitrión» y `docs/ajustes.md:137`
    afirma que «El control manual ya no está en Ajustes». No hay ninguna fila
    que emita `RevertPrintScreen`; solo las pruebas lo despachan.
  - El aviso de arranque de la app sigue diciendo «Deshacer: Ajustes →
    «Revertir ajuste de Impr Pant»» (`src/ui.rs:2121`), una acción que el
    usuario no puede alcanzar.
  - Además, el arranque vuelve a escribir `0` si el valor no es `0`
    (`src/printscreen.rs:556-558`; `src/ui.rs:2027-2056`), algo que
    `docs/ajustes.md:139-140` admite pero que ni la guía del instalador ni
    `docs/instalador.md:271-277` mencionan: reactivar el interruptor de Windows
    revierte hasta el siguiente arranque de Capturador.
  - `ISS-PS-01.md:63-71` justifica la escritura incondicional, en parte, por la
    «válvula de escape» de reversión de la app; esa válvula ya no está en la UI.
- **Propuesta:** corregir los textos para remitir solo a Configuración de
  Windows y explicar que Capturador vuelve a aplicar el ajuste al arrancar; o
  restaurar el control de reversión en la UI. Alinear `docs/pruebas.md` con la
  UI real.

### H-08 · `printscreen_setup.rs` afirma lo contrario del comportamiento real

- **Archivo:línea:** `src/printscreen_setup.rs:25`, `:28`, `:75`; contraste con
  `src/printscreen.rs:556-558`, `src/ui.rs:2027-2056` y
  `packaging/capturador.iss:131`.
- **Tipo:** Comprobado.
- **Severidad:** Media.
- **Evidencia:**
  - El diálogo dice «Capturador no puede cambiar esta preferencia por ti» y
    «Capturador no lo lee ni lo escribe» (`src/printscreen_setup.rs:25`, `:28`).
  - La app sí lee y escribe ese valor al arrancar (`src/printscreen.rs:556-558`;
    `src/ui.rs:2027-2056`), y el instalador acaba de escribirlo antes de lanzar
    la guía (`packaging/capturador.iss:131`).
  - En el flujo `--setup-printscreen` el proceso retorna antes de crear ventana
    (`src/main.rs:94-97`), así que esa ejecución concreta no lo escribe; pero
    las frases son generales sobre Capturador, no sobre este proceso.
  - «Capturador no ha cambiado ningún ajuste» (`:75`) es engañoso cuando el
    instalador acaba de cambiar el ajuste.
- **Propuesta:** reformular: «esta guía no cambia nada; el instalador ya
  desactivó el interruptor para tu cuenta» (o lo que corresponda), y explicar
  la reaplicación al arrancar. Mantener el comentario de módulo (`:9-11`), que
  sí está acotado a «here».

### H-09 · Permisos del instalador descritos de forma incorrecta

- **Archivo:línea:** `docs/ajustes.md:220-223`; contraste con
  `packaging/capturador.iss:41-52`, `:118-119`.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Evidencia:** `docs/ajustes.md:222` dice que el instalador puede pedir
  permisos «si eliges una carpeta protegida como destino». El instalador tiene
  `DisableDirPage=yes`, ruta fija `{localappdata}\Programs\Capturador`,
  `PrivilegesRequired=lowest` y `PrivilegesRequiredOverridesAllowed=` vacío: no
  se elige carpeta ni se puede cambiar a instalación compartida.
- **Propuesta:** corregir la frase: la instalación es por usuario y sin
  elevación; los bloqueos por política o antivirus son del entorno, no una
  elección de carpeta.

### H-10 · Instalación elevada o con credenciales de otro administrador

- **Archivo:línea:** `packaging/capturador.iss:46-49` y `:127`.
- **Tipo:** Sospecha (no ejecutado; requiere prueba en VM).
- **Severidad:** Baja.
- **Evidencia:** `PrivilegesRequired=lowest` evita que Inno pida elevación, pero
  no impide que el usuario ejecute el `.exe` con «Ejecutar como
  administrador» o introduzca credenciales de otra cuenta en UAC. En ese caso
  `HKCU` y `{localappdata}` corresponden a la cuenta que ejecuta, no
  necesariamente a la cuenta estándar que esperaba instalar. El script no
  detecta ni avisa de esa situación.
- **Propuesta:** probarlo en una VM con una cuenta estándar y otra de
  administrador; si se confirma, mostrar un aviso cuando el proceso esté
  elevado o se esté ejecutando como otro usuario, y documentar que debe
  instalarse desde la sesión del usuario destinatario.

### H-11 · Ruta de ISCC del comentario del `.iss`

- **Archivo:línea:** `packaging/capturador.iss:3-7`; contraste con
  `docs/instalador.md:62-64` y `packaging/README.md:65-67`.
- **Tipo:** Comprobado.
- **Severidad:** Baja.
- **Evidencia:** El comentario propone
  `& "$env:ProgramFiles\Inno Setup 6\ISCC.exe" packaging\capturador.iss` y dice
  «6.4.x recomendado», pero en este entorno Inno 6.7.3 está instalado por
  usuario en `%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe`; la ruta de
  `Program Files` no existe. Los otros dos documentos usan la ruta correcta.
- **Propuesta:** actualizar el comentario a la ruta de `%LOCALAPPDATA%` (o
  mencionar ambas) y quitar la recomendación de 6.4.x.

## Comprobado sin hallazgos

- **Privilegios base:** instalación por usuario en
  `{localappdata}\Programs\Capturador`, sin UAC, con
  `PrivilegesRequired=lowest` y overrides deshabilitados
  (`packaging/capturador.iss:41-52`); la única escritura de registro es `HKCU`
  (`:127`, `:131`). No hay servicios, tareas programadas ni `HKLM`.
- **Mutex de instancia:** `AppMutex=Local\Capturador.Phase1.9d018c`
  (`packaging/capturador.iss:60`) coincide exactamente con
  `src/platform.rs:40`, y `CloseApplications=no` / `RestartApplications=no`
  evitan cierres forzados.
- **Versión:** `#define AppVersion "0.1.0"` (`packaging/capturador.iss:29`)
  coincide con `Cargo.toml:3`; también se refleja en `AppVerName`,
  `OutputBaseFilename`, `UninstallDisplayName` y `VersionInfo*`
  (`:39`, `:69`, `:74`, `:78-79`). No hay desfase de versión.
- **Archivos instalados:** solo el ejecutable, `TERCEROS.txt`, `licenses\` y la
  guía (`packaging/capturador.iss:101-105`). No hay `[UninstallDelete]` y los
  datos de usuario de `%LOCALAPPDATA%\Capturador` no se borran
  (`docs/instalador.md:144-147`).
- **Accesos directos:** menú Inicio con app, guía y desinstalador; escritorio
  solo si se marca la tarea, que está `unchecked`
  (`packaging/capturador.iss:99`, `:107-113`).
- **Desinstalación del inicio automático:** `[Code]` borra
  `HKCU\...\Run\Capturador` solo si coincide exactamente con
  `"<app>\capturador.exe"` (`packaging/capturador.iss:174-189`), que es el
  formato que escribe la app (`src/startup.rs:52`, `:91-101`). Un valor ajeno
  homónimo no se toca.
- **Funcionamiento offline:** no hay fuentes remotas, descargas ni código de
  red en el `.iss`; los archivos son locales (`:101-105`) y la guía abre una
  página local de Configuración (`ms-settings:`) solo si el usuario lo pide.
- **Cableado del flag:** `packaging/capturador.iss:120` usa exactamente
  `--setup-printscreen`, que `src/main.rs:94-97` atiende antes de crear
  ventana; `skipifsilent` impide lanzarlo en instalaciones silenciosas y la
  guía no escribe el registro (`src/printscreen_setup.rs:21-67`).
- **Identidad de la instalación:** `AppId` estable (`:36`), nombre de salida y
  entrada ARP coherentes con `docs/instalador.md:159`.
- **Arquitectura:** `x64compatible` + `MinVersion=10.0` (`:51-53`) coinciden
  con el binario x64 documentado; ARM64 usa emulación.

## Pruebas propuestas (no ejecutadas)

Nunca en la máquina real: usar una VM o una cuenta desechable con instantánea.

1. **Consentimiento:** con `PrintScreenKeyForSnippingEnabled=1`, ejecutar el
   instalador desmarcando Impr Pant y consultar el valor después. Esperado
   según el contrato documentado: sin cambios. Esperado con el script actual:
   `0`. Repetir con `/SILENT /TASKS="!printscreen"`.
2. **Valor previo:** fijar a mano `0` (o un valor distinto de `0/1`) en la VM,
   instalar y desinstalar, y comprobar si el valor se restaura o se pierde.
3. **Actualización:** instalar, reactivar el interruptor de Windows y volver a
   instalar; comprobar si se reescribe `0`.
4. **Verificación:** con la directiva `MakePrintScreenKeyYieldable=0` en la VM,
   instalar y comprobar si el instalador avisa o sigue prometiendo Impr Pant.
5. **Elevación:** lanzar el instalador elevado o con credenciales de otro
   administrador y comprobar en qué perfil queda instalado.
6. **Compilación:** cuando el usuario autorice, `ISCC.exe` sobre el `.iss` para
   validar sintaxis y flags (`Tasks` en `[Registry]`, si se elige la opción A).
   En esta revisión no se ejecutó.

Para pruebas de la app sin tocar el registro real, `CAPTURADOR_DEMO=1` evita el
ajuste automático de arranque (`src/ui.rs:2030`) y un `LOCALAPPDATA` aislado
evita preferencias reales; no se ejecutó nada.

## Referencias

- `docs/swarm/reports/ISS-PS-01.md` (decisión de escritura incondicional y
  pendientes de documentación).
- `docs/fase-1.md:35-41` (decisión aprobada de Impr Pant).
- `docs/ajustes.md:16-28`, `:116-153`, `:207-223`.
- `docs/instalador.md`, `packaging/README.md`.
