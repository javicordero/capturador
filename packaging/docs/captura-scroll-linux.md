# Captura con scroll en Linux — investigación y síntesis

Fecha del documento: **2026-12-14**. Documento interno de investigación, en español.
Es la síntesis consolidada de 25 investigaciones previas sobre la viabilidad de la
captura con scroll («scroll capture») en Linux. No implementa nada: recoge el
veredicto por plataforma, las vías observadas en proyectos similares y sus
limitaciones, sin proponer un orden de implementación.

## Cómo leer este documento

Cada afirmación relevante lleva una etiqueta:

- **[Hecho]** — verificado en el código del repositorio, en la especificación de un
  portal o en la documentación/fuente primaria de un proyecto externo.
- **[Hipótesis]** — inferencia razonable pero no probada en este repositorio;
  no debe darse por probada sin evidencia adicional.
- **[Limitación conocida]** — restricción documentada de la plataforma, del portal
  o de la propia implementación actual.

Las URLs citadas son las verificadas durante la investigación. Cuando una
afirmación circulaba sin fuente primaria, se dice expresamente y no se da por
buena (véanse las correcciones de verificación en las secciones 3.4 y 3.6).

## Veredicto por plataforma (resumen)

| Plataforma o vía | Veredicto | Base en una frase |
|---|---|---|
| Windows (referencia actual) | [Hecho] Funciona; es el diseño a portar en lo posible | Captura el DC de cliente de la ventana, así el HUD nunca sale en la imagen |
| X11 nativo | [Hecho] **Viable condicionado** | GetImage del rect de cliente + stitcher existente, solo si la ventana está al frente y entera en pantalla; ante oclusión haría falta XComposite, con sus propios límites |
| Wayland — portal Screenshot | [Hecho] **No viable** para scroll | Un disparo por petición y sin bucle sobre una ventana concreta |
| Wayland — portal ScreenCast + desplazamiento manual | [Hecho] Viable condicionado (vía manual) | Sesión única con diálogo; el usuario desplaza y la app cose los frames |
| Wayland — ScreenCast + RemoteDesktop | [Hecho] Viable condicionado, con mayor fricción | Único portal de inyección, con entrada global sin ventana destino |
| Wayland — InputCapture | [Hecho] Descartado | Su dirección es la contraria: captura la entrada física del usuario |
| Wayland — wlr-screencopy | [Limitación conocida] Solo nicho wlroots | Solo outputs por frame, experimental, no en GNOME/KDE |

Este documento no propone orden de implementación ni elección de vía: deja
constancia de qué es viable, qué está descartado y qué límites tiene cada
plataforma, para que una investigación posterior lo retome.

---

## 1. Estado actual en este repositorio

- [Hecho] El scroll **solo existe en Windows**. En Linux,
  «live_capture()» en «src/platform/capture/linux/mod.rs:57-64» devuelve un
  «Err» explícito («solo está disponible en Windows»), nunca «Ok(None)»:
  «Ok(None)» significa cancelación del usuario y no debe simularse.
- [Hecho] Los delegados ya están preparados: «src/platform/capture/linux/x11.rs:521»
  y «src/platform/capture/linux/wayland.rs:27» reenvían el modo Scroll a ese stub.
- [Hecho] El chip de scroll en la UI está gateado con «#[cfg(windows)]» en
  «src/panel_view.rs:462-471». No tiene estado disabled: si se mostrara sin
  backend, el resultado sería un flash y un error genérico.
- [Hecho] **Corrección respecto a lecturas anteriores:** el stitcher **no** vive en
  «windows/». Es común y puro, en «src/platform/capture/stitching.rs», sin
  «#[cfg]» de plataforma, con 22 tests más 1 «ignored» verificados en Linux.
  Es decir: la parte más delicada del algoritmo ya corre y se prueba en Linux.
- [Hecho] El stub y su dispatch son el punto de inserción; no existe un trait
  nuevo para este modo. Reutilizable tal cual: «stitching.rs» y
  «save_scroll_result_to». Las piezas puras «LiveMachine/Motion» de
  «windows/live.rs» solo serían reutilizables tras una extracción explícita a
  código compartido.
- [Hecho] No reutilizable de Windows: los hooks de bajo nivel (LL), «WindowFromPoint»,
  el «BitBlt» sobre el DC de cliente, «WM_MOUSEWHEEL» y el HUD en GDI. Todo eso
  es específico de Windows; las vías de Linux usan primitivas propias.

### 1.1 Referencia Windows (el diseño que se quiere aproximar)

- [Hecho] Máquina de estados con botones «down / wheel / Esc / up»: el objetivo
  (ventana) se fija al pulsar y ya no se redescubre.
- [Hecho] Sondeo de frames cada 16 ms; parámetros de «Motion»: settle 300 ms,
  idle 150 ms, dwell 350 ms.
- [Hecho] Restauración de la ventana *best-effort* al terminar y tope de memoria
  de 256 MiB.
- [Limitación conocida] **Sin deadline de sesión y sin detector dedicado de fin**:
  termina el usuario. Un bucle infinito es posible si el contenido nunca deja de
  avanzar (riesgo R6, sección 8).
- [Hecho] Superior a lo que Linux puede ofrecer en un aspecto: captura el DC de
  cliente de la ventana, de modo que el HUD nunca aparece en la imagen cosida.

## 2. Veredicto por plataforma en detalle

### 2.1 X11 — viable condicionado

El repo ya documenta el límite fundamental, y hay que repetirlo tal cual:

- [Limitación conocida] Una ventana ocluida sale ocluida. «XGetImage» sin
  backing-store devuelve contenido **indefinido** en las zonas ocultas.

De ahí salen dos niveles:

**Vía GetImage del rect de cliente.**

- [Hecho] Capturar con «GetImage» del recorte (*root-crop*) del rectángulo de
  cliente de la ventana objetivo y alimentar el stitcher existente.
- [Limitación conocida] Solo es correcto si la ventana está al frente y entera
  en pantalla. Con cualquier oclusión, el resultado es incorrecto o indefinido.

**Vía XComposite (ante oclusión).**

- [Hecho] La vía es «XComposite» con «NameWindowPixmap», que pide el píxelmap
  real de la ventana aunque esté tapada.
- [Limitación conocida] Solo un cliente puede usar redirección «Manual» por
  ventana: si el compositor ya redirige, la petición falla con «BadAccess».
- [Limitación conocida] Tampoco preserva contenido más allá de la geometría
  *top-level* de la ventana.

**Geometría (cómo se obtiene el rect de cliente).**

- [Hecho] RandR **no** da la posición de la ventana. La posición sale de
  «GetGeometry» + «TranslateCoordinates» + «_NET_FRAME_EXTENTS», que es lo que
  el repo ya hace en «x11.rs».
- [Hecho] El rect de cliente es un paso **intermedio** antes de expandirlo con
  los extents del marco; hoy ese rect intermedio se descarta. Para el scroll
  importa distinguir marco de cliente, porque las bandas *sticky* (cabecera/pie)
  se definen sobre el cliente.

**Dependencias actuales.**

- [Hecho] Las features «composite», «shm», «xtest» y «damage» existen en x11rb
  0.13.2, pero **no están habilitadas**: «Cargo.toml» solo declara «randr» y
  «shape».
- [Hipótesis] MIT-SHM podría abaratar la copia de frames; no hay evidencia en
  este repo de que sea necesario.

### 2.2 Inyección de entrada en X11

- [Hecho] «XTestFakeButtonEvent» **no** tiene parámetro de ventana, coordenadas
  ni foco: el destino es la posición del puntero. No hay inyección «a esta
  ventana» en XTEST.
- [Hecho] Que los botones 4/5 sean la rueda es una **convención X11**,
  externa al manual de libxtst: el manual no se cita como fuente de esa
  convención (la raíz de manpages.debian.org no la verifica por sí sola).
- [Hecho] Antes de inyectar hay que soltar el grab del overlay
  («x11.rs:841-854»); si no, la inyección se la come el propio grab.
- [Hecho] La ruta alternativa «XSendEvent» a una ventana (la ruta de xdotool)
  deja «send_event=True» y los toolkits **pueden ignorarlo**. Es descartable
  como base (riesgo R4).
- [Hecho] En la investigación se recogió la preferencia de **no inyectar**:
  que el usuario desplace físicamente y la app solo sondee frames.
- [Hecho] Sin XTEST disponible, el comportamiento correcto es «Err» explícito,
  nunca una cancelación silenciosa.
- [Limitación conocida] Bajo XWayland, «GetImage» y XTEST solo ven ventanas
  XWayland: X11 nativo no ve el escritorio Wayland ni viceversa.

### 2.3 Wayland — Screenshot no viable; ScreenCast condicionado

**Portal Screenshot: descartado para scroll.**

- [Hecho] Es **un disparo por petición**; la respuesta es solo una «uri» a un PNG.
- [Hecho] El parámetro «interactive» es un *hint*, no una garantía.
- [Hecho] El objetivo v3 (Screen/Window/Area/Active) **lo elige el usuario en cada
  petición**, y los backends GNOME/KDE/wlr consultados publican v2. No hay,
  por tanto, bucle repetible sobre una ventana concreta.
- URL verificada de la especificación:
  <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html>

**Portal ScreenCast (v6): la vía de frames.**

- [Hecho] Flujo: «CreateSession» → «SelectSources» **una sola vez**
  (MONITOR/WINDOW/VIRTUAL) → «Start» con diálogo → «OpenPipeWireRemote».
- [Limitación conocida] El «restore_token» es de **un solo uso**: al restaurar,
  «Start» devuelve uno nuevo. Con «persist_mode» la sesión puede restaurarse
  sin repetir la selección, pero si el *backend* no puede restaurarla vuelve
  a preguntar al usuario.
- URL verificada:
  <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html>

**Portal RemoteDesktop (v2): la única inyección.**

- [Hecho] Es el único portal de inyección («NotifyPointerAxis/Discrete»).
- [Limitación conocida] La entrada es **global y sin ventana destino**: hay que
  posicionar puntero y foco antes. Que el desplazamiento aterrice en la ventana
  capturada es una [Hipótesis] no garantizada por la API.
- [Hecho] Solo puede pedirse el dispositivo POINTER, acotado.
- URL verificada:
  <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html>

**Descartes y nichos.**

- [Hecho] **InputCapture, descartado:** su dirección es la contraria; captura la
  entrada física del usuario, gobernada por el compositor. URL verificada:
  <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.InputCapture.html>
- [Limitación conocida] **wlr-screencopy**: solo outputs por frame, experimental,
  solo en compositores wlroots que lo anuncien. No está en GNOME ni en KDE.
- [Limitación conocida] **wlr-virtual-pointer**: solo wlroots y sin consentimiento
  del usuario. No es una vía general.

**Disponibilidad por compositor [Hecho, a sondear siempre en runtime].**

- GNOME y KDE actuales anuncian ScreenCast con fuente WINDOW.
- wlroots, vía xdg-desktop-portal-wlr, anuncia Screenshot + ScreenCast, pero
  **RemoteDesktop no** (issue abierta).
- Conclusión operativa: hay que sondear «AvailableSourceTypes» y
  «AvailableDeviceTypes» en cada ejecución; nunca asumir el portal.

**Matices respecto a «docs/linux-validacion.md» [Hecho].**

- «Sin lista de ventanas» vale para un selector propio, pero **no** es una
  imposibilidad absoluta: el portal sí puede ofrecer selección de ventana.
- «interactive» es un *hint* en la especificación, no una obligación del backend.
- Ese documento **no menciona Scroll** pese a que el código devuelve el «Err»
  explícito descrito en la sección 1. Conviene armonizarlo en su momento
  (no es tarea de este documento).

**Seguridad [Limitación conocida].** En Wayland nativo **no existe** permiso para
capturar en silencio todo el escritorio ni para inyectar sin consentimiento del
portal/compositor. Todo lo que necesite «silencio» está fuera del modelo.

> Nota sobre URLs de portales: el patrón correcto lleva el prefijo «doc-»
> («doc-org.freedesktop.portal.…»). El patrón sin «doc-» devuelve 404.

## 3. Proyectos similares: qué se puede aprender de cada uno

### 3.1 ShareX (Windows, v22.5.0) — el algoritmo, no las APIs

- [Hecho] Captura un rectángulo **fijo de pantalla** con BitBlt de escritorio
  (no «PrintWindow»), con 4 métodos de scroll: SendInput de rueda,
  Down/PageDown y «WM_VSCROLL» contra el HWND.
- [Hecho] Fin por **2 frames idénticos**; solape por filas exactas con márgenes
  laterales e inferior ignorados; corte duro al empalmar. Estados de resultado:
  Successful / PartiallySuccessful / Failed.
- [Hecho] «GetScrollInfo» en su código es **código muerto**: no hay que copiar
  un patrón que ni ellos ejecutan.
- [Hecho] Su rama *cross-platform* es **preview, no release**: su
  «LinuxInputService» declara la rueda solo en X11 y el resto «NotSupported»;
  el scroll de ventana en Linux nunca. Sin evidencia E2E en Linux.
- Transferible: **el algoritmo** (rect fijo, fin por frames idénticos, solape por
  filas), no las APIs Win32.
- URLs verificadas: <https://github.com/ShareX/ShareX> y
  <https://getsharex.com/docs/scrolling-screenshot>

### 3.2 Flameshot — SIN scroll hoy; patrón portal robusto

- [Hecho] **Sin scroll**: el README no lo menciona, la issue #1130 sigue abierta
  desde 2020 y los PR #4590 y #5082 se cerraron **sin mergear**. Se citan solo
  como intentos, no como soporte.
- [Hecho] Backend actual: portal Screenshot primero + fallback X11 acotado; «grim»
  fue retirado. URL: <https://github.com/flameshot-org/flameshot>
- Aprendizaje [Hipótesis de diseño]: su receta de portal es una referencia de
  robustez, y su patrón «capturar todo y recortar» encaja con el rect fijo.

### 3.3 KSnip — SIN scroll; el indefinido de X11 dicho por su mantenedor

- [Hecho] **Sin scroll**: el enum de modos es cerrado y la issue #398 sigue
  abierta. URL: <https://github.com/ksnip/ksnip>
- [Hecho] El mantenedor cita lo indefinido de X11 en ventanas ocultas y la
  duplicación de fijos (~50 %) observada en otras herramientas. Es la misma
  limitación de la sección 2.1, contada desde fuera.
- [Hecho] En X11 usa píxeles Qt + metadatos XCB. En Wayland: factoría
  portal/KWin DBus (pipe sin fichero)/GNOME legacy. Su README estable y su rama
  master están desincronizados: no fiarse de una sola de las dos.
- Licencia: GPL-3.0-or-later (véase la sección 5).

### 3.4 Spectacle / KDE — SIN scroll upstream; primitivas útiles

- [Hecho] **Upstream sin scroll**: tanto el enum «CaptureModeModel» como la CLI
  están cerrados. Fuente verificada: <https://invent.kde.org/plasma/spectacle>
- [Hecho] Primitivas disponibles: stills vía ScreenShot3 D-Bus de KWin (memfd) y
  stream «zkde_screencast» + PipeWire (protocolo **inestable**, solo KWin); en
  X11, XCB sobre el root recortado, sin stream de vídeo.
- **Corrección de verificación [Hecho]:** el supuesto «fork spectacle-scrolling»
  **no se encontró con ese nombre** en las búsquedas. No se cita como hecho y
  no se copian de ahí conclusiones firmes; como máximo queda como afirmación no
  verificada a confirmar en su día.

### 3.5 Otros proyectos Linux con scroll real (nicho y fragmentado)

[Hecho] Existen, pero son nicho, están fragmentados por compositor y **no se
ejecutaron** en la investigación; se listan como mapa, no como garantía:

- **scrollshot** — wlroots, virtual-pointer; su propia descripción advierte que
  «will not work on GNOME or KDE».
- **wayscrollshot** — manual; wlroots / KDE ScreenShot2 / helper de GNOME.
- **CapScroll** — X11 automático, Wayland por portal/ydotool/manual.
- **ycwei5/kapture** — **solo X11**; desambiguar siempre con el owner del repo,
  porque el nombre «kapture» es ambiguo.
- **mark-shot / LumineCapture / wayland-feather-shot / wl-longshot / OpenShotX**
  — PipeWire screencast, mayormente manuales.

[Hecho] Clásicos **sin** scroll: maim, scrot, grim+slurp, Satty (capturar está
fuera de su objetivo declarado), Shutter (solo web) y GNOME Screenshot.

[Hecho] La lección del conjunto: solo hay **3 técnicas** según el compositor
(injectar / el usuario desplaza / grabar screencast y coser), y **el
diferenciador es el cosido**, no la captura. Eso refuerza reutilizar el stitcher
ya probado en vez de reinventarlo.

### 3.6 Comerciales (solo patrones de producto)

[Limitación conocida] Todos son Windows/macOS: prueban patrones de UX, **no**
viabilidad en Linux. No se usan como evidencia técnica.

- [Hecho] **Snagit**: manual y automático; en macOS el modo automático exige
  permiso de Accesibilidad.
- [Hecho] **CleanShot X**: auto-scroll desde la 4.4 y horizontal desde la 4.8.
- [Hecho] **PicPick** (<https://picpick.app>): caja de captura, velocidad de
  scroll 100–400 ms, Esc conserva el parcial.
- **Corrección [Hecho]:** **Monosnap no tiene scrolling propio verificado** en
  fuente oficial primaria. No se le atribuye como hecho; queda eliminado de la
  lista de patrones.

Patrones de producto observados en esas herramientas [Hipótesis de UX]:

1. Región fija antes de desplazarse: fijar el área antes de empezar.
2. Manual guiado como *fallback* universal cuando lo automático falla.
3. Excluir zonas *sticky* en vez de intentar corregirlas al coser.
4. Resultado parcial con feedback, en vez de perderlo todo ante un error.

## 4. El cosido: reutilizar el núcleo exacto

- [Hecho] Reutilizar el núcleo de «stitching.rs» **tal cual**: determinista,
  con fallo = omitir (nunca corromper), tolerancia cero en la comparación de
  filas.
- [Hecho] Excepción conocida y aceptada: la scrollbar derecha de ≤24 px en el
  modo live se guarda tal cual (incluido el pulgar), lo que puede dejar una
  «estela» en el resultado. Es preferible a inventar una corrección.
- [Hecho] Ancho de scrollbar y mínimos de solape aparecen en la investigación
  como parámetros del cosido.
- [Limitación conocida] Alcance del cosido actual: solo hacia **abajo**, ancho
  fijo, **sin horizontal**.

### 4.1 Casos borde [Limitación conocida]

- **HiDPI / escala fraccional:** se trabaja en píxeles físicos del rect fijo;
  si la escala cambia a mitad de sesión, abortar o entregar parcial.
- **Scrollbars *overlay* o auto-ocultas:** la exclusión de la scrollbar debe
  poder cambiar de lado y de escala.
- **Teclado sí, arrastre no:** desplazar con teclado cose bien porque se sondea
  por frames; arrastrar la scrollbar no (el botón izquierdo es gesto de la
  propia ventana, no del scroll).
- **Listas virtualizadas / *lazy-load*:** si mutan filas ya guardadas,
  envenenan el ancla de solape.
- **Bandas *sticky*:** bien cubiertas por exclusión, salvo bandas tardías o
  colapsables (aparecen/desaparecen a mitad de sesión).
- **Animaciones:** exigen una puerta de asentamiento (*settle*) antes de hacer
  *push* de un frame; si no, se cosen estados intermedios.
- **Zoom Ctrl+rueda:** no consumir ruedas cuando Ctrl está pulsado.
- **Sin scroll:** la entrega es 1 frame. **Subir nunca cose.** Horizontal, fuera.

## 5. Licencias, permisos y sandbox

### 5.1 Licencias (esto no es asesoría legal)

- [Hecho] Capturador es MIT.
- [Hecho] ShareX, Flameshot y KSnip son GPL-3.0: **no copiar código** de ellos
  (política ya vigente en «docs/investigacion.md»). Spectacle es mixta por
  fichero.
- [Hecho] Crates permisivos ya usados o candidatos: x11rb MIT/Apache (0.13.2
  directa, hoy sin xtest), zbus MIT (5.19 directa), y xcb /
  smithay-client-toolkit / wayland-protocols MIT.
- [Hecho] ashpd es MIT, pero su 0.14.3 exige zbus 6.x: adoptarlo implicaría
  **subir una major** de zbus.
- [Hecho] La auditoría transitiva con cargo-about/cargo-deny sigue pendiente en
  «packaging/TERCEROS.txt».

### 5.2 Permisos y sandbox

- [Hipótesis UX] Pedir ScreenCast + RemoteDesktop pide «control del escritorio»
  solo para desplazar: fricción **desproporcionada** para el resultado.
- [Hecho] ScreenCast sin entrada (modo manual) cuesta **un diálogo por sesión**.
- [Hecho] El repo no tiene Flatpak ni Snap (Flatpak: aplazado; Snap: descartado).
  Por defecto, Flatpak deniega el X11 del host: cualquier vía X11 debe asumir
  que en sandbox no estará disponible.

## 6. Vías observadas en la investigación

**(a) Guiada: el usuario desplaza.**
En X11, sin inyección: la app sondea frames y cose. En Wayland, la vía
descrita en la sección 2.3 es ScreenCast, sin inyección. Es la vía
«no inyectar» de la sección 2.2.

**(b) Tiles manuales con solape sobre Región existente.**
[Hecho] Viable hoy en las 3 plataformas (el usuario captura varios tiles con
solape y la app los cose). Hoy «Combinar vertical» duplica los solapes en vez
de coserlos: el stitcher no está conectado al lote.

**(c) Navegador *full-page*.**
CDP «captureBeyondViewport» experimental o extensión. [Limitación conocida]
Independiente del SO, pero **solo navegador**. Es un producto distinto; no
sustituye al scroll de escritorio de la sección 1.

**(d) Errar honesto en Wayland.**
[Hecho] Ya existe: el «Err» explícito de la sección 1.

Las APIs privadas de compositor (p. ej., el D-Bus de Mutter, declarado privado
por upstream) no ofrecen un contrato estable entre versiones.

## 7. Rendimiento: base conocida

[Hecho] Base aritmética, sin muestras nuevas inventadas en esta investigación:

- RGBA a 4 bytes/px; tope de 256 MiB ≈ 73 MiB para un lienzo de 1920×10000.
- Para 10000 px de alto a 1080p salen ~18–35 frames según el avance por paso.
- El cosido ≈ CRC + verificación + copia por frame.
- Referencia Windows: mediana de 16,32 ms sobre 5 frames a 4K. **No transferible**
  como cifra de Linux: es otra plataforma y otro backend.

[Hipótesis] El portal por frame dominaría el coste (decenas–cientos de ms) frente
a X11, que estaría en el mismo orden que el cosido. Es una hipótesis no medida
en Linux en esta investigación: este documento no contiene muestras de Linux.

## 8. Riesgos y limitaciones

Los riesgos son **prospectivos**: no han ocurrido porque la funcionalidad no
existe en Linux. Se listan con su mitigación de diseño.

- **R1 — Inyección excesiva.** Pedir más dispositivos de los necesarios. Mitigación:
  pedir solo POINTER, «persist_mode=NONE», una única función auditada **sin**
  teclado, sin movimiento absoluto y sin touch, más un grep en CI de llamadas
  prohibidas.
- **R2 — Contenido sensible ajeno.** Si la fuente es MONITOR/root, el resultado
  puede contener otras ventanas. Mitigación: forzar WINDOW, revalidar el
  apilamiento (*stacking*) y PNG temporal con permisos 0600 (hoy
  «save_scroll_result_to» usa los permisos por defecto: hay que corregirlo).
- **R3 — Fuga a otra ventana.** La inyección va donde está el puntero, no a una
  ventana. Mitigación: fijar window-id/PID/geometría al inicio y revalidar en
  cada paso.
- **R4 — Apps que ignoran lo sintético.** XSendEvent es descartable; XTEST no
  genera eventos XI2. Matriz mínima a probar: Firefox, Chromium, GTK, Qt,
  terminal y Electron.
- **R5 — Cuelgues.** En X11, pedir el root tras cerrar la ventana **no da error**.
  Mitigación: revalidar existencia/geometría/mapping en cada tick, deadlines y
  RAII para soltar los grabs.
- **R6 — Bucles infinitos.** Hoy no existe *watchdog* tras N pasos sin
  «Appended» —ni deadline de sesión en Windows—. Mitigación: watchdog y, ante
  el tope de 256 MiB, **entregar parcial** en vez del «Err» que pierde todo.
- **R7 — Gesto no portable.** El gesto/quiebre de Windows (down/wheel/up) no
  trasplanta a Wayland: allí manda el portal, no el botón.

### 8.1 UX: el chip y el estado

- [Hecho] Hoy el chip solo existe con «#[cfg(windows)]» y sin estado disabled.
  Mostrarlo sin backend produciría flash + error genérico, y la línea de estado
  además se trunca («panel_view.rs:602»).
- [Hecho] El *gate* debe ser en runtime y por sesión cacheada en «State» (hoy
  «panel_view» no cachea la sesión): preflight **antes** de ocultar el panel o
  entrar en busy.
- [Hecho] Claves i18n ES/EN nuevas para los textos de scroll; nada de «Err» en
  español duro como el actual.
- [Limitación conocida] En X11 el HUD debe quedar **fuera** del rect objetivo:
  con *root-crop* sí entraría en la imagen (en Windows no entra porque se
  captura el DC de la ventana).
- [Limitación conocida] Esc es la única salida por teclado; el gesto depende del
  ratón y el HUD no tiene *live-region* (accesibilidad pendiente).

## 9. Criterios de aceptación y pruebas

### 9.1 Reutilización de tests [Hecho de partida]

- Los 23 tests del stitcher ya corren en Linux: son la red de seguridad del cosido.
- «LiveMachine/Motion» (12 tests) viven en «windows/live.rs»; no cuentan como
  cobertura Linux mientras sigan ahí.
- Xvfb con tests «#[ignore]» *opt-in*, del mismo tipo que los de portal_region.

### 9.2 Matriz de entornos

| ID | Entorno | Qué prueba |
|---|---|---|
| E1 | KDE Wayland | ScreenCast WINDOW + (si aplica) RemoteDesktop |
| E2 | GNOME Wayland | ScreenCast WINDOW + (si aplica) RemoteDesktop |
| E3 | KDE X11 | X11 nativo: GetImage de cliente |
| E4 | GNOME X11 | X11 nativo: GetImage de cliente |
| E5 | wlroots | Screenshot/ScreenCast; RemoteDesktop no anunciado |
| E6 | XWayland (negativo) | No debe «funcionar» viendo ventanas equivocadas |

Ejes transversales: DPI al 100 % / 150 % / fraccional y doble monitor.

### 9.3 Casos de aceptación

- **SC-01 Feliz numerado:** ventana-verdad con filas numeradas y centinela FIN;
  el cosido reproduce la secuencia sin huecos ni duplicados.
- **SC-02 Fin / no-avance:** 2 frames idénticos cierran la captura
  entregando lo acumulado.
- **SC-03 Cancelación:** Esc a mitad; el lote previo y el portapapeles quedan
  intactos (mismo hash antes/después).
- **SC-04 Clic inocuo:** un clic sin desplazamiento no corrompe ni bloquea.
- **SC-05 DPI / costura:** a 150 % y fraccional, sin costuras (artefactos de
  1 px en la unión).
- **SC-06 Interrupciones:** cambio de escala, oclusión en X11, cierre de la
  ventana a mitad (R5).
- **SC-07 Permisos Wayland:** denegar el diálogo **no** es cancelar: el error
  debe distinguirlo.
- **SC-08 Integración:** el resultado llega a guardar/portapapeles como el resto
  de modos («save_scroll_result_to»).
- **SC-09 Rendimiento:** serie separada, con la metodología web del repo; ninguna
  cifra de Windows se presenta como de Linux.

### 9.4 Regla de cierre

- [Hecho de método] «Integrado ≠ validado»: una celda E* solo se marca cuando
  sus SC-* pasan en ese entorno. Nada de declarar «Linux soportado» en global.

## 10. Fuentes verificadas

Portales (patrón correcto con «doc-»; sin «doc-» es 404):

- Screenshot: <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Screenshot.html>
- ScreenCast: <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html>
- RemoteDesktop: <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.RemoteDesktop.html>
- InputCapture: <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.InputCapture.html>

Proyectos y referencias:

- ShareX: <https://github.com/ShareX/ShareX> ·
  <https://getsharex.com/docs/scrolling-screenshot>
- Flameshot: <https://github.com/flameshot-org/flameshot>
  (issues/PRs #1130, #4590, #5082 citados como intentos sin mergear)
- KSnip: <https://github.com/ksnip/ksnip> (GPL-3.0-or-later; issue #398 abierta)
- Spectacle: <https://invent.kde.org/plasma/spectacle> (upstream sin scroll)
- PicPick: <https://picpick.app> (solo patrón de producto)
- Manual de libxtst (interfaz «XTestFakeButtonEvent»; no es fuente de la
  convención de botones 4/5, que es convención X11): <https://manpages.debian.org/>

Repositorio (código citado): «src/platform/capture/stitching.rs»,
«src/platform/capture/linux/mod.rs», «src/platform/capture/linux/x11.rs»,
«src/platform/capture/linux/wayland.rs», «src/platform/capture/windows/live.rs»,
«src/panel_view.rs», «docs/linux-validacion.md», «docs/investigacion.md»,
«packaging/TERCEROS.txt».

---

**Resumen de correcciones de verificación incorporadas en este documento:**
el stitcher es común/puro (no de Windows); el «fork spectacle-scrolling» no se
encontró y no se cita como hecho; Monosnap no tiene scrolling propio verificado
y se ha eliminado como patrón. Todo lo demás procede de la síntesis de las 25
investigaciones previas, sin añadir afirmaciones ni URLs nuevas.