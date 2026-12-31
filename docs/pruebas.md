# Compatibilidad y aceptación: Fase 1

## Acciones de los avisos de captura

En sesión, haz tres capturas. Sin pasar el puntero, espera más de 4,5 s: las
tres tarjetas siguen visibles, sin desvanecerse. Haz una cuarta y una quinta:
la pila mantiene como mucho cuatro y desaparece la más antigua. Inicia otra
captura y comprueba que el aviso desaparece mientras se selecciona la región y
reaparece al terminar (y al cancelar) con el mismo tiempo restante; en modo
normal la tarjeta suelta reaparece si cancelas. Sin pasar el puntero, cada
tarjeta muestra solo su captura, sin barra de acciones. Al mover el puntero sobre una tarjeta,
su barra aparece superpuesta en la parte superior de la captura, sin cambiar
el tamaño del recuadro; al salir, desaparece. Si el aviso nace bajo un puntero
quieto, la barra no aparece hasta que el puntero se mueve sobre la tarjeta.

Mantén el puntero sobre los avisos y marca la primera y la tercera con clic
derecho. Comprueba las casillas y el contador 2 de la barra superior común.
Cada barra individual debe actuar solo sobre su captura. Arrastra la tercera a
una carpeta vacía: deben llegar la primera y la tercera. Arrastra la segunda:
solo llega ella. Repite el clic derecho para desmarcar o usa la casilla
directamente.

Prueba guardar (archivo o carpeta), copiar, copiar rutas, fijar, mostrar en
carpeta, abrir y quitar del lote. Al quitar el grupo debe quedar la segunda
captura y deben conservarse las copias guardadas. Comprueba también capturas verticales
y la posición de la pila con `tests/toast_linux.py`.

## Evidencia en este entorno

- Windows `10.0.26300` (familia Windows 11), toolchain `stable-x86_64-pc-windows-msvc`.
- **Suite vigente (2026-12-12, medida en este árbol):**
  `cargo test --locked` da **1140 passed, 0 failed, 18 ignored** (1158
  ejecutadas; los benchmarks `#[ignore]` no se ejecutan). Las 18 ignoradas son
  las 3 sondas opt-in y 15 benchmarks de rendimiento (lista completa con
  `cargo test --locked -- --ignored --list`).
  `cargo check --locked --tests` y `cargo check --locked`: OK (0 errores;
  **0 avisos**). El release y el
  instalador sí se recompilaron el 2026-12-11; la instalación/desinstalación
  silenciosa sin la tarea de Impr Pant está verificada, pero la matriz M-06 no
  se ejecutó (requiere consentimiento y una máquina Windows real). La suite no
  sustituye ninguna prueba manual de esta guía.
- **Rendimiento (2026-12-12):** A/B con worktrees y arnés idéntico en
  `docs/swarm/reports/PERF-AFTER-2.md` (mediana old → new: combinar 8×1080p
  341,7 → 260,2 ms; importación del almacén 225,1 → 169,2 ms; importación al
  historial 4K 48,8 → 17,6 ms; frame de galería 5000 ítems 7,18 → 0,681 ms/frame;
  overlay 4K 9,8 → 6,8 ms) y `docs/swarm/reports/PERF-AFTER-3.md` (arranque
  `ventana` 17 → 8 ms y `on_ready` 27 → 18 ms; headless e idle sin diferencia
  atribuible). Sin cambio atribuible en pin, escaneo del historial en frío y
  decode del portapapeles. La sonda `memory_probe_4k_dib` (104,5 → 72,8 MB)
  compara dos implementaciones dentro del mismo binario: **no** es una mejora de
  la ronda. Headless no prueba GPU real, DPI, foco ni interacción.
- **Histórico de rendimiento (2026-12-11):** `docs/swarm/reports/AFTER-perf.md`
  (combinar 8×1080p: 320,2 ms de mediana frente a 326,7 del baseline; escaneo
  del historial en frío: 7,1 ms frente a 500,9; A/B de importación: 223,9 →
  165,1) y `docs/swarm/reports/VERIFICACION-headless.md` (arranque
  instrumentado: ~47 ms de suma de fases). Sus cifras de escaneo no son
  comparables con las de esta ronda (distinto estado del arnés).
- **Suite anterior (2026-12-11):** `cargo test --locked` dio **1032 passed,
  0 failed, 6 ignored**.
- **Suite anterior (2026-12-09):** `cargo test --locked` dio **771 passed,
  0 failed, 3 ignored**; `target\debug\capturador.exe` de 81 316 864 bytes
  (2026-12-09 16:02:31).
- En una compilación anterior, `cargo build --locked` produjo `target\debug\capturador.exe` con la guía de Impr Pant. Sal de Capturador (bandeja → **Salir**) antes de reconstruir para no bloquear el archivo; la X solo oculta el panel.
- Render headless real del panel (`--snap`): correcto; se inspeccionó el PNG con guía, botones y estado. No registra atajos ni abre Configuración.
- Arranque y cierre nativos: se detectó el `HWND` con título Capturador y, en una compilación anterior, el proceso terminó con código 0 al cerrarlo. Hoy la X del panel solo lo oculta y el proceso termina con «Salir» desde la bandeja. En una segunda prueba, UI Automation comprobó que la segunda instancia mostraba «Capturador ya está abierto»; ambas se cerraron con código 0. Esto no comprueba que llegue una pulsación física de Impr Pant.
- En la compilación con la nueva guía, UI Automation encontró «Abrir Configuración de teclado» (vista legacy) y el estado real «Registro aceptado por Windows: 3/3 atajos.» (cabecera antigua; hoy se separa registro y entrega; el valor se veía truncado como «3/3 at…» en la ventana de 800 px; SET-04 le da 340 pt de presupuesto y tooltip con el texto íntegro, pendiente de confirmación visual). Se cerró el proceso normalmente sin pulsar el botón, cambiar ajustes ni enviar teclas. La navegación a Configuración y la entrega física desde otra app quedan pendientes del checklist manual.
- En el corte con el indicador renovado pasaron **62 pruebas** y `cargo build --locked`. Headless comprobó que se renderizan etiqueta, contador, atajo y Detener en ambos temas; la prueba de estado cubre detener conservando el lote incluso mientras termina un trabajo previo. Queda la posición real por monitor, foco, exclusión y clic sobre el indicador.
- La prueba de publicación Win32 en una estación de ventanas separada no llegó a publicar: `CreateWindowStationW` devolvió acceso denegado (5). No se elevó ni se usó el portapapeles de la sesión como sustituto. La serialización sí se cubre en pruebas unitarias.
- Las pruebas unitarias no demuestran registro físico del teclado, foco en otra aplicación ni paste real. Los ensayos GDI con un DIB de prueba no toman píxeles de la pantalla.

## Matriz

«Esperado» no significa verificado. El formato se publica en el proceso local; la elección depende del destino y de su versión. No se usaron cuentas ni se enviaron imágenes a servicios para comprobarlo.

| Sistema / destino | Qué se espera o se debe evaluar | Prueba manual |
|---|---|---|
| Windows 11 de escritorio | Objetivo: captura física, hotkeys y diálogo nativo. | Pendiente de validar pantallas reales, escalado y aplicaciones destino. |
| Windows 10 2004+ | Win32 y exclusión disponible por versión; en versiones anteriores la afinidad puede ocultar con negro y no equivale a exclusión. | Pendiente; no se declara soporte y no se probó. |
| Explorer, carpeta local vacía | `CF_HDROP`: N archivos PNG distintos con un pegado. El nombre lleva prefijo único; si el destino tiene un archivo idénticamente nombrado el shell puede preguntar. No aceptar reemplazos. | Pendiente. |
| Paint u otro editor local | Pegar una imagen (la última); ver resolución y píxeles. | Pendiente. |
| WhatsApp Web | Puede aceptar la última imagen si navegador y cuadro ofrecen pegar imágenes; los N archivos no están garantizados. | No probado. |
| Discord (web / cliente) | Imagen/adjunto según versión y editor. No se presume preferencia por archivos ni lote. | No probado. |
| Teams (web / cliente) | Puede aceptar imagen; no se promete adjuntar N PNG por pegado. | No probado. |
| ChatGPT (web / cliente) | Puede aceptar imagen si la versión/campo lo admite. El lote no está garantizado. | No probado. |
| Telegram (web / cliente) | Comportamiento dependiente del cliente: vista previa de imagen o adjunto; el lote no está garantizado. | No probado. |
| OpenCode (Desktop / TUI) | Desktop puede consumir la representación de imagen si el campo admite adjuntos; la TUI y su terminal tienen mecanismos propios. No se presupone lote/pegado de rutas. | No probado. |
| Browser sin cuentas | Editor de una página local con el evento `paste` puede revelar tipos que el navegador expone. No equivale al comportamiento del chat. | Pendiente. |

Si el destino acepta solo una imagen, el fallback deliberado es **la captura más reciente**, no un collage ni una sucesión de pegados. Si no admite el lote, pegar en Explorer o guardar, luego usar el selector de archivos del destino bajo control del usuario.

Para comprobar la exposición del navegador sin página externa, abre `about:blank`, y en la consola de desarrollo del navegador configura un listener que solo enumere tipos y tamaños, sin leer ni transmitir contenido. Vuelve a enfocar la página antes de pegar una captura de prueba:

```js
addEventListener("paste", (event) => {
  event.preventDefault();
  console.table([...event.clipboardData.items].map(({kind, type}) => ({kind, type})));
  console.table([...event.clipboardData.files].map(({type, size}) => ({type, size})));
});
```

## Checklist manual, con datos ficticios locales

Anota versión de SO, escala, disposición de pantallas, versión del destino y expectativas/resultados.

- [ ] Abre el panel; inicia una segunda instancia y comprueba que no se registra otro juego de atajos. Minimiza la primera: sigue disponible; al cerrar, dejan de funcionar sus atajos.
- [ ] Desde una app local maximizada, `Impr Pant`; arrastra ambos sentidos, revisa fondo atenuado, borde, medición, latencia y PNG 1:1 con una cuadrícula conocida. Prueba un clic sin área y un arrastre de un píxel.
- [ ] Con texto conocido en clipboard y un lote existente, `Impr Pant` → `Esc` (antes de arrastrar y durante el arrastre). El lote y ese texto siguen intactos; la app anterior recupera foco en los casos normales. Prueba también Alt+Tab y cambio de pantallas.
- [ ] Captura una imagen; pégala en un editor local y luego como archivo en una carpeta vacía de Explorer. Verifica dimensiones y colores con la misma muestra.
- [ ] Con Ctrl sostenido entre capturas y otra vez soltándolo, añade hasta ≥3; en Explorer pulsa `Ctrl+V` **una vez** y cuenta los PNG distintos. Un editor de imagen debe pegar solo la última. Prueba invertir el sentido de selección y verifica un orden identificable mediante contenidos distintos.
- [ ] `Ctrl+Impr Pant` sin sesión y luego `Esc`: no debe quedar una sesión activa ni perderse el lote anterior. Repite y completa la selección: debe iniciar una sesión con la primera captura, indicador «Sesión de capturas activa» persistente arriba a la derecha del área útil del monitor de la ventana activa y esa app conserva el foco. `Ctrl+Impr Pant` otra vez **no** debe terminar la sesión: debe pedir una captura normal que se añade al lote (el indicador sigue y el contador aumenta). `Ctrl+Mayús+Impr Pant` la termina (una sola vez) y el indicador desaparece conservando el lote; sin sesión, `Ctrl+Mayús+Impr Pant` no debe hacer nada ni avisar. Comprueba contador, leyenda del atajo (con sesión debe mostrar el de finalizar) y botón **Detener**. Prueba monitor no primario con DPI distinto, cursor en un monitor distinto y que el indicador no siga al cursor. Captura desde distintas apps y pantallas con `Impr Pant` durante la sesión: el contador aumenta y el indicador no sale en los PNG. Pega y guarda antes de acabar; cancela otra captura sin perder lote ni salir de sesión.
- [ ] Termina una sesión mediante `Ctrl+Mayús+Impr Pant`, y otra mediante el indicador o panel. Desaparece el indicador, se conserva el lote y se puede recopiar/pegar. `Impr Pant` normal vuelve a reemplazar el lote solo al completar.
- [ ] Guarda individual con `Ctrl+S` centrado en el panel y nombre personalizado; en otra app ese atajo no debe controlarlo. Guarda lote en carpeta. Cancela ambos diálogos; el lote y el portapapeles no cambian.
- [ ] Si el destino de guardado ya tiene el mismo nombre, verifica que el original no cambia y se genera un sufijo. En Explorer prueba una colisión en carpeta separada y **no** aceptes reemplazar; verifica que no se sobrescribe silenciosamente.
- [ ] Guarda o recopila una captura, copia texto desde otra app, verifica que no lo retoma automáticamente y pulsa Recopiar. Pega el lote recuperado.
- [ ] Selecciona donde estaban panel e indicador, en primer plano y minimizado; no deben aparecer en la imagen. El overlay tampoco debe aparecer. Repite con ventanas maximizadas.
- [ ] Comprueba que iniciar Capturador no abre Configuración **ni toma Impr Pant por su cuenta**: si no hay un cambio propio pendiente, el arranque no escribe el ajuste de Windows; solo mantiene o libera lo que Capturador escribió y avisa si el valor actual ya no es el suyo (ver M-01). En **Ajustes → Atajos de teclado**, comprueba el estado y que la toma es explícita y pide confirmación (menciona `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0`, el respaldo y que puede requerir cerrar sesión); el atajo alternativo por defecto es `Ctrl+Alt+C` y la reserva `Ctrl+Alt+X`. Con consentimiento del dueño, desactiva allí la opción de Impr Pant, vuelve a Capturador, revisa el estado y minimiza Capturador. En otra app, prueba Impr Pant: anota si abre solo Capturador, ambos o ninguno y si hizo falta reabrir Capturador o cerrar sesión. Prueba `Win+Mayús+S` y restaura el valor previo manualmente. Registrar correctamente un atajo no sustituye esta prueba física.
- [ ] Copia un lote, inicia otro sin capturar o limpia el lote, cierra Capturador y luego pega el original en Explorer. Verifica que los PNG persisten y que borrar manualmente sus temporales tras una sesión rompe pegados que todavía apunten a ellos.
- [ ] Prueba pantallas a 100% y 150/200%, monitor a la izquierda/encima (coordenadas negativas), uno abajo/a la derecha y una disposición con huecos. Arrastra cruzando pantallas en las dos diagonales; comprueba tamaño sin reescalado y ausencia de desplazamiento/corte al cruzar el seam. Verifica recuperación de foco, incluso con múltiples ventanas maximizadas.
- [ ] Observa CPU/RAM en reposo, al seleccionar un escritorio grande y tras repetir muchas capturas. No reportar una cifra sin medir. Documenta exclusiones (DRM, escritorio seguro, UAC, sesiones bloqueadas, fullscreen exclusivo y RDP) si se observan.
- [ ] Con HDR activo, captura con región, ventana y monitor una ventana normal, un vídeo HDR y un juego. Los colores deben coincidir con la pantalla: ni quemados ni lavados. Repite con otro «Brillo del contenido SDR», con un monitor girado y con uno HDR junto a otro SDR. Repite con scroll, en vivo y estirando una región, sobre una página con una imagen HDR. Los niveles exactos y la unión de tramos se comprueban con `cargo test hdr_ -- --ignored --nocapture --test-threads=1`, que necesita el HDR activo.

## Impr Pant asignado a Recortes (guía manual)

### Causa medida en este equipo

Windows 11 build **26300** (`26300.9974`, `DisplayVersion` 26H2; `ProductName` conserva la cadena heredada «Windows 10 Pro»). Medido con consultas de solo lectura y un sondeo temporal de `RegisterHotKey` en un proceso aparte, dado de baja al instante y sin Capturador en ejecución:

| Comprobación | Resultado en este equipo |
|---|---|
| `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled` | **ausente** (`reg query` → «no se pudo encontrar»). Efecto por defecto en Windows 11: Impr Pant abre Recortes. |
| `HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer\MakePrintScreenKeyYieldable` | **ausente**. Ausente o en 1 permite que las apps intercepten la tecla. |
| `RegisterHotKey` de `VK_SNAPSHOT` con `MOD_NOREPEAT` | **éxito**. |
| `RegisterHotKey` de `Ctrl+Alt+X` | **éxito** (libre en el momento del sondeo). |
| `RegisterHotKey` de `Ctrl+Mayús+X` | **rechazado**, error 1409 (`ERROR_HOTKEY_ALREADY_REGISTERED`). |

La foto de la tabla es con Capturador cerrado. Capturador no toma Impr Pant al arrancar: la toma es explícita (tarea del instalador o **Ajustes → Atajos de teclado** con confirmación). Mientras Windows siga asignando la tecla a Recortes, el registro del atajo puede aceptarse sin que la pulsación llegue; la entrega se comprueba con una pulsación (ver M-01).

La causa es el ajuste de usuario: el valor ausente equivale a «Recortes» y Windows consume la tecla antes de entregarla a la aplicación, aunque el registro del atajo devuelva éxito. El éxito de `RegisterHotKey` **no** demuestra que la pulsación llegue: solo indica que Windows no ve otro registro en conflicto. La disponibilidad de atajos es del momento del sondeo y cambia con las aplicaciones abiertas.

### Comprobaciones de solo lectura

```
reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled
reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer" /v MakePrintScreenKeyYieldable
```

- «No se pudo encontrar» = valor o clave ausente. En HKCU no es un problema de permisos; HKLM se puede leer sin elevación.
- Valor de usuario `0x0` = Impr Pant disponible para las apps. `0x1` o cualquier valor distinto de 0 = Recortes.
- Política `0x0` = bloqueada (ver más abajo); ausente o `0x1` = reasignable.
- Capturador solo escribe el valor de usuario cuando el usuario lo aprueba explícitamente (tarea del instalador o **Ajustes → Atajos de teclado** con confirmación). El arranque no lo toma por su cuenta: si hay un cambio propio pendiente, lo mantiene o lo libera; si el valor actual ya no es el que escribió Capturador, no lo toca y avisa. La reversión también exige que `actual == WrittenValue`; si no coincide, no se restaura nada. Escribirlo no requiere administrador. La política de equipo no se modifica nunca.

### Estado del contrato en este árbol

El diseño vigente y las decisiones confirmadas están en
`docs/swarm/reports/impr-pant-design.md`. El contrato que valida **M-01**:

- **Arranque sin toma silenciosa:** el arranque no escribe `0` por iniciativa
  propia. Solo mantiene o libera un cambio propio y avisa si el valor actual ya
  no es el que escribió Capturador.
- **Toma explícita:** desde la tarea del instalador (marcada por defecto) o
  desde **Ajustes → Atajos de teclado**, con confirmación.
- **Entrega verificada:** registrar el atajo no demuestra que la tecla llegue.
  Se pide una pulsación (15 s) y se distingue «registro aceptado» de «entrega
  verificada».
- **Reversión condicionada:** solo si `actual == WrittenValue`; si no coincide,
  no se toca y se avisa.
- **Alternativa:** `Ctrl+Alt+C` por defecto y `Ctrl+Alt+X` como reserva.
- **Respaldo:** registro canónico `HKCU\Software\Capturador\PrintScreen` con
  espejo en `preferences.json`; «Restablecer valores» conserva el respaldo.

La implementación de las fases F1–F5 del diseño está en el working tree; no
hay release ni instalador recompilados. No se ha ejecutado la app para esta
guía: los pasos describen el contrato que debe validarse, no resultados. La versión ejecutable, con evidencia y criterio de
fallo, es **M-01** en la guía de casos.

### Pasos manuales

1. Abrir **Ajustes → Atajos de teclado** y comprobar el estado. Con un valor de Windows distinto de `0` o ausente y sin un cambio propio pendiente, el arranque no lo toca: la app informa de que Impr Pant abre Recortes y ofrece la toma explícita. Si hay un cambio propio pendiente, muestra el respaldo y su estado; si el valor actual ya no es el escrito por Capturador, avisa y no lo toca.
2. Pulsar la acción de tomar Impr Pant y **cancelar** el diálogo: no debe escribirse nada. Repetir y **confirmar**: el diálogo menciona `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0`, el respaldo, `Win+Mayús+S` y que puede requerir cerrar sesión.
3. Comprobar que se escribió `0` (`reg query` de HKCU) y que el respaldo está en `HKCU\Software\Capturador\PrintScreen` y en `preferences.json` (`printscreen_written_value`, `printscreen_origin`). Eso **no** demuestra que la tecla llegue a Capturador.
4. Comprobar la entrega: la app pide pulsar Impr Pant (15 s). Si no llega, dice que no se pudo verificar y ofrece reintentar u otro atajo. Si Impr Pant sigue abriendo Recortes, **cerrar sesión y volver a entrar** y repetir; después reiniciar Capturador si sigue sin llegar.
5. **Reversión con coincidencia:** pulsar restaurar sin cambiar el valor de Windows. Debe volver el previo exacto (aquí, al no existir antes, debe quedar **borrado**: el `reg query` vuelve a «no se pudo encontrar»). Repetir la prueba física: Recortes recupera la tecla.
6. **Desajuste:** volver a tomar Impr Pant, cambiar el valor desde Windows (con consentimiento del dueño) y pulsar restaurar. Debe **no tocar** el valor y avisar de que el actual no es el escrito por Capturador; anotar el aviso y el `reg query`.

### Si la política de equipo está en 0

`MakePrintScreenKeyYieldable = 0` significa que Windows retiene Impr Pant y **ninguna aplicación puede interceptarla**. Capturador no cambia esa directiva y no hay ajuste de usuario que la anule. En ese caso:

- No intentar escribir la política ni pedir elevación para saltarla.
- Configurar como atajo de captura la alternativa (**Ctrl+Alt+C** por defecto; **Ctrl+Alt+X** como reserva, probado libre en este equipo; ver arriba), o el atajo que se elija en el apartado siguiente.
- Si el equipo está administrado, la decisión es de quien lo administra.

### Fallback por atajo

En **Ajustes → Atajos de teclado**, cambiar el atajo de captura (y, si hace falta, el de sesión, el de finalizar y el de guardado) por una combinación que Windows no reserve. La alternativa por defecto es `Ctrl+Alt+C`, con `Ctrl+Alt+X` como reserva; en este equipo `Ctrl+Mayús+X` estaba ocupado (error 1409) y `Ctrl+Alt+X` no. Cuidado con AltGr: equivale a Ctrl+Alt y una combinación que escriba un carácter lo bloqueará mientras esté registrada; la app debe avisarlo. Tras el cambio, probar desde otra aplicación: si el registro falla, el estado en Ajustes permite reintentar. Cambiar el atajo no altera el ajuste de Recortes: si ese ajuste sigue activo, Impr Pant seguirá abriendo Recortes.

### Qué no se automatiza

- La pulsación física de Impr Pant y la comprobación de que aparece el selector.
- El cierre y la reapertura de sesión, y el reinicio de Capturador o de Windows.
- Los diálogos nativos: confirmación de la app y páginas de Configuración de Windows.
- La confirmación de la entrega: no hay una API soportada que la verifique; solo la prueba manual.

Nada de esto se declara probado. Lo medido es el estado del registro y el resultado de `RegisterHotKey`; el flujo físico sigue pendiente en el checklist anterior.

## Guía de pruebas manuales de los puntos abiertos

Casos ejecutables para los puntos que siguen abiertos en `docs/plan.md`. Este
documento **especifica** la prueba; no contiene resultados: nada de lo que sigue
se ha ejecutado en la app, salvo donde diga «medido». Cada afirmación va marcada
con su origen:

> **Puesto al día el 2026-12-09 (FINAL-VERIFY-01).** La suite de entonces era **771
> passed / 0 failed / 3 ignored**; el build debug está verificado
> (`capturador.exe` de 81 316 864 bytes, 2026-12-09 16:02:31) y release e instalador no se recompilaron. El panel mide 628×198/248 y con
> la banda de Impr Pant 241/291; el valor de Ajustes ya no se trunca (SET-04); la
> retención se aplica al previsualizar
> con guarda si hay fijadas o lote (HIST-RETENTION-01/UI-FIX-01); el copy de Impr
> Pant dice la verdad (COPY-01/02, PS-05); el panel se mantiene en el área de
> trabajo y Ajustes no sale en las capturas (UI-FIX-01). La cabecera de
> atajos ya no dice «N/N»: separa registro de entrega (HK-ATOMIC-01). Pruebas
> nuevas por módulo (2026-12-09): **interruptor** (`TGL-01`, `settings_view`:
> knob a la derecha con `on`, dentro del track a 1,25/1,5/2,0 y estado mostrado
> == persistido, más `checked` accesible); **desplegable** (`DROP-01`,
> `settings`/`settings_view`); **migración** (`REMOVE-01`); **avisos de Impr
> Pant** (`PS-05`/`PS-06`/`PS-07`); **textos de auto-ocultar** (`TXT-01`).
> Los pasos manuales **siguen siendo la evidencia que falta**: ninguno se ha
> ejecutado.

- **[C]** deducido leyendo el código de este árbol (puede cambiar sin avisar).
- **[M]** medido anteriormente en este equipo y ya registrado arriba.
- **[ ]** sin verificar: es lo que la prueba debe decidir.

### Bloqueos y dependencias conocidas

| id | Qué es | Consecuencia para la prueba |
|---|---|---|
| B-1 | **Histórico [C].** La comprobación de que el panel lee el estado al mostrarse pertenece a la UI anterior de Impr Pant; el contrato vigente sitúa estado y acciones en **Ajustes → Atajos de teclado**, con espejo en `preferences.json` y entrega verificada. | `M-01` se ejecuta contra el contrato nuevo. Si el build aún no lo implementa, registrar el caso como bloqueado; no se deduce aprobado del código. |
| B-2 | El panel se crea con `no_activate(true)`; `Ctrl+S` y `Esc` se atienden en `AppSpec::on_key`, que exige foco. ACT-01 está integrado: `WS_EX_NOACTIVATE` se retira al **primer clic** en el panel y se restaura al ocultar/desenfocar [C]. | En `M-03` el orden importa: sin clic, `Ctrl+S` lo atiende la app en primer plano (Notepad); tras un clic en el panel, abre el diálogo de Capturador. Si ni tras el clic funciona, registrar y detener. |
| B-3 | **Resuelto.** `src/panel_click_diag.rs` existe y el interruptor real es `CAPTURADOR_CLICK_DIAG` (`1`/`compact` o `2`/`all`) con `CAPTURADOR_CLICK_DIAG_FILE`; la X tiene la clave `panel-cap-close` [C]. | `M-02` puede ejecutar el paso de log sin placeholders. |

### Convenciones de ejecución y evidencia

- Binario bajo prueba: `target\debug\capturador.exe` o `target\release\capturador.exe`
  (indicar cuál). Anotar `git rev-parse --short HEAD` y
  `(Get-Item .\target\debug\capturador.exe).LastWriteTime`.
- Evidencia en `%TEMP%\opencode\pruebas\DOC-01\<caso>\`: salidas de comandos
  (`.txt`), PNG sintéticos y una nota `pasos.md` con fecha, SO, DPI de cada
  monitor, resultado por paso y desviaciones. No capturar contenido personal.
- Solo lectura sobre el sistema salvo la acción explícita que el caso prueba
  (escribir `PrintScreenKeyForSnippingEnabled` desde Ajustes, o instalar y
  desinstalar). **Nunca** se escribe la política de equipo, ni se automatiza
  entrada del usuario, ni se inyectan teclas o clics.
- Un caso se declara **fallido** si incumple cualquiera de sus criterios de
  fallo; se declara **bloqueado** si un paso previo no se puede ejecutar. Ambos
  se registran; no se deduce un aprobado de código.

```
$ev = "$env:TEMP\opencode\pruebas\DOC-01"
New-Item -ItemType Directory -Force "$ev\M-01" | Out-Null   # repetir por caso
git rev-parse --short HEAD | Tee-Object "$ev\build.txt"
(Get-Item .\target\debug\capturador.exe).LastWriteTime | Tee-Object "$ev\build.txt" -Append
```

### Índice de casos

| Caso | Punto abierto | Qué decide |
|---|---|---|
| M-01 | Impr Pant | Arranque sin toma silenciosa, toma explícita con confirmación, entrega verificada (15 s) frente a registro aceptado, reversión solo si `actual == WrittenValue`, alternativa `Ctrl+Alt+C`/`Ctrl+Alt+X`, AltGr, política de equipo y «Restablecer valores» que conserva el respaldo. |
| M-02 | X del panel | Ocultar a bandeja sin salir, atajos vivos y «Salir» real. |
| M-03 | Guardado | `Ctrl+S` local, `Ctrl+Mayús+S` global, foco, lotes, colisiones y cancelación. |
| M-06 | Instalador | Instalar, casilla de Impr Pant, arranque sin toma silenciosa y desinstalar restaurando solo lo propio. |
| M-07 | Recuadro | Selección → recorte → PNG → portapapeles con DPI mixto, píxel a píxel. |

---

### M-01 · Impr Pant: arranque sin toma silenciosa, toma explícita, entrega y reversión condicionada

**Estado: implementado en el working tree [C]; sin ejecutar.** La
toma de Impr Pant ya no ocurre al arrancar: el arranque no escribe `0` por
iniciativa propia, solo mantiene o libera un cambio que hizo Capturador y avisa
si el valor actual ya no es el suyo. La toma es explícita (instalador con la
tarea marcada o **Ajustes → Atajos de teclado** con confirmación), la entrega se
verifica con una pulsación (15 s) y la reversión solo se hace si
`actual == WrittenValue`. Si el build todavía no incluye la toma explícita, la
comprobación de entrega o la restauración condicionada, el paso correspondiente
se registra como **bloqueado**, no como aprobado. Nada de esto se ha probado en
vivo.

**Preparación**

1. Capturador cerrado. Guardar el estado de solo lectura (los comandos pueden
   devolver «no se pudo encontrar» con código de salida 1: es un resultado
   válido, no un error):

```
reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled 2>&1 | Tee-Object "$ev\M-01\hkcu-antes.txt"
reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\Explorer" /v MakePrintScreenKeyYieldable 2>&1 | Tee-Object "$ev\M-01\policy-antes.txt"
reg query "HKCU\Software\Capturador\PrintScreen" /s 2>&1 | Tee-Object "$ev\M-01\registro-antes.txt"
```

2. Copiar `$env:LOCALAPPDATA\Capturador\preferences.json` si existe y anotar
   `hotkeys.capture`, `hotkeys.capture_fallback`, `printscreen_backup_active`,
   `printscreen_previous`, `printscreen_was_present`,
   `printscreen_written_value`, `printscreen_origin`,
   `printscreen_changed_at` y `printscreen_last_change`.

3. Anotar si el instalador ya dejó un respaldo activo: en ese caso el paso 1 se
   sustituye por el 2 y no se deshace el respaldo sin consentimiento.

4. Para probar el arranque sin toma: si el valor de usuario es `0x0` y el dueño
   del equipo lo autoriza, ponerlo en `0x1` antes de abrir la app
   (`reg add "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled /t REG_DWORD /d 1 /f`)
   y restaurarlo al terminar; si no hay consentimiento, ejecutar solo la
   variante «ya vale 0» y anotar el resto como no ejecutado. No se toca la
   política de equipo.

5. Para probar el desajuste hace falta cambiar el valor después de que
   Capturador lo escriba: hacerlo solo con consentimiento y anotar el valor de
   partida para restaurarlo.

Interpretación [M] + [C]: valor de usuario ausente = Recortes (efectivo) →
`Missing`; `0x0` = Impr Pant libre para apps → `Disabled`; cualquier otro valor
= Recortes → `Enabled`. Política `0x0` = bloqueada; ausente o cualquier otro
valor = reasignable. El registro `HKCU\Software\Capturador\PrintScreen` es la
fuente de verdad del respaldo; `preferences.json` es su espejo para la UI. Un
`reg query` con `0x0` solo demuestra la escritura: la entrega de la tecla se
comprueba pulsándola.

**Pasos**

1. **Arranque sin cambio propio.** Con el valor en `0x1`, otro número o ausente
   y sin registro activo, abrir la app y esperar. **Esperado:** el `reg query` de
   HKCU no cambia; no aparece un registro activo en
   `HKCU\Software\Capturador\PrintScreen`; el espejo no gana un respaldo activo
   (`printscreen_backup_active: false`, `printscreen_written_value: null`); la
   app informa de que Impr Pant abre Recortes y ofrece la toma explícita en
   **Ajustes → Atajos de teclado**. Mientras no se tome, el atajo alternativo
   `Ctrl+Alt+C` (o `Ctrl+Alt+X` si está ocupado) queda registrado y la UI dice
   cuál. Guardar `hkcu-despues-arranque.txt`,
   `registro-despues-arranque.txt` y `preferences-despues-arranque.json`.
2. **Arranque con cambio propio pendiente.** Con un registro activo
   (`Active=1`, `WrittenValue=0`) y el valor actual `0x0`, cerrar y reabrir la
   app con el atajo de captura en Impr Pant. **Esperado:** no se crea otro
   respaldo ni se sobrescribe el previo; el valor sigue `0x0` y el espejo se
   conserva (o se rehidrata desde el registro si faltaba). Si el atajo de
   captura ya no es Impr Pant, el arranque **libera** el cambio solo porque
   `actual == written` y deja el valor previo.
3. **Arranque con valor ajeno.** Con el registro activo anterior, cambiar el
   valor a `0x1` desde Windows (con consentimiento) y reabrir la app.
   **Esperado:** no se escribe nada; se avisa de que el ajuste actual no es el
   escrito por Capturador; el respaldo se conserva. El `reg query` sigue
   `0x1`.
4. **Toma explícita y cancelación.** En **Ajustes → Atajos de teclado**, con
   Impr Pant como atajo de captura y un valor de Windows distinto de `0` o
   ausente, pulsar la acción de tomar Capturador y **cancelar**. **Esperado:**
   aviso de que no se cambió nada; `reg query` de HKCU sin cambios y sin
   registro nuevo. Guardar `hkcu-despues-cancelar.txt`.
5. **Toma confirmada.** Repetir y confirmar. **Esperado:** el diálogo menciona
   `HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled = 0`, el
   respaldo, `Win+Mayús+S` y que puede requerir cerrar sesión; el `reg query`
   devuelve `0x0`; el registro queda con `Active=1`, `WasPresent`,
   `PreviousValue` exacto (o ausente), `WrittenValue=0`,
   `Origin=app-settings` y `LastChange=applied`; el espejo queda con
   `printscreen_written_value: 0`, `printscreen_origin` coherente,
   `printscreen_backup_active: true` y el mismo `previous`/`was_present`; el
   atajo se re-registra sin reiniciar. Guardar `hkcu-despues-aplicar.txt`,
   `registro-despues-aplicar.txt` y `preferences-despues-aplicar.json`.
6. **Entrega: registro aceptado ≠ entrega.** Inmediatamente después de tomar,
   la UI debe decir «Registro aceptado; entrega sin verificar.» y pedir una
   pulsación. Enfocar otra app (Bloc de notas) y pulsar Impr Pant **dentro de
   15 s**. **Esperado:** «Entrega verificada: la tecla llegó a Capturador.» y
   aparece el selector. Si abre Recortes o no pasa nada, anotarlo: la entrega
   **no** está verificada aunque el registro esté aceptado. Cancelar el
   selector con `Esc` para no alterar el lote.
7. **Entrega no verificada.** Repetir la toma y no pulsar la tecla durante
   15 s. **Esperado:** la UI dice que no se pudo verificar en 15 s y ofrece
   reintentar u otro atajo; el DWORD sigue `0x0`. No declarar verificado por el
   registro.
8. **Si Recortes sigue abriendo.** Cerrar sesión y volver a entrar, abrir
   Capturador y repetir el paso 6. Si sigue, cerrar y reabrir la app y repetir.
   Cada variante (sin reinicio / tras cerrar sesión / tras reiniciar la app) es
   una línea de evidencia distinta; no se agregan.
9. **Reversión con coincidencia.** Pulsar restaurar el ajuste (con la
   confirmación que muestre). **Esperado:** `actual == WrittenValue` (`0x0`), se
   escribe el previo exacto (o se borra si no existía), se relee para
   confirmarlo, se limpia el registro y el espejo vuelve a
   `printscreen_backup_active: false`. Guardar `hkcu-despues-revertir.txt` y
   `preferences-despues-revertir.json`. Anotar si Recortes recupera la tecla
   (puede requerir cerrar sesión).
10. **Reversión con desajuste.** Volver a tomar Impr Pant (`0x0`), cambiar el
    valor a `0x1` desde Windows (con consentimiento) y pulsar restaurar.
    **Esperado:** **no se escribe nada**; se avisa de que el valor actual (`1`)
    no es el escrito por Capturador (`0`) y de que no se restaura para no pisar
    un cambio del usuario; el registro se conserva. El `reg query` sigue
    `0x1`. Guardar `hkcu-despues-desajuste.txt` y
    `registro-despues-desajuste.txt`. Después, descartar el respaldo con la
    opción que ofrezca la UI (con aviso) o restaurar el estado a mano con
    consentimiento; anotar qué se hizo.
11. **Alternativa Ctrl+Alt+C y reserva Ctrl+Alt+X.** Con Impr Pant asignado a
    Recortes (valor distinto de `0` o ausente), comprobar en **Ajustes → Atajos
    de teclado** que la alternativa es `Ctrl+Alt+C`. Desde Bloc de notas, pulsar
    `Ctrl+Alt+C`: **Esperado:** abre el selector de Capturador. Si `Ctrl+Alt+C`
    está ocupado (error 1409), la app prueba `Ctrl+Alt+X` y dice cuál quedó;
    anotar el resultado real. No se promete que la tecla llegue sin cerrar
    sesión.
12. **Política de equipo bloqueada** (solo en un equipo que ya la tenga; **no se
    crea**): con `MakePrintScreenKeyYieldable = 0x0`, abrir **Ajustes → Atajos
    de teclado**. **Esperado [C]:** la política nunca se modifica; la toma de
    Impr Pant aparece bloqueada y no escribe; se ofrece el atajo alternativo.
    Comprobar con `reg query` que ni el valor de usuario ni la política cambian
    al abrir/cerrar Ajustes. Guardar `policy-antes.txt`/`policy-despues.txt`.
13. **AltGr.** En el grabador de atajos, probar una combinación `Ctrl+Alt+` que
    escriba un carácter en la distribución activa (por ejemplo `Ctrl+Alt+E` en
    español). **Esperado:** la app avisa de que AltGr equivale a Ctrl+Alt y del
    carácter que quedará bloqueado mientras el atajo esté registrado; no la
    acepta sin confirmación explícita y recomienda otra combinación. Con el
    atajo registrado, comprobar en Bloc de notas que ese carácter deja de
    escribirse. Anotar la distribución usada.
14. **«Restablecer valores» conserva el respaldo.** Con un respaldo activo,
    pulsar «Restablecer valores». **Esperado:** se restablecen idioma, tema,
    atajos de sesión/guardado, sonido, panel e historial; **se conservan**
    `printscreen_previous`, `printscreen_was_present`,
    `printscreen_backup_active`, `printscreen_written_value`,
    `printscreen_origin`, `printscreen_changed_at` y
    `printscreen_last_change` en `preferences.json` (comparar antes/después); el
    registro sigue intacto; `hotkeys.capture` vuelve a Impr Pant y
    `capture_fallback` a su defecto. Si Impr Pant vuelve a estar activo, la
    reconciliación decide con el registro real, no con una copia.
15. **Espejo y registro.** Comparar
    `reg query "HKCU\Software\Capturador\PrintScreen" /s` con los campos
    `printscreen_*` de `preferences.json`. **Esperado:** si ambos existen y
    difieren, manda el registro, la app corrige el espejo y avisa (nunca
    restaura con el espejo); si solo existe el registro, la app rehidrata el
    espejo al arrancar; si solo existen las preferencias, la app migra al
    registro antes de cualquier cambio (si se desinstala sin abrir la app, no
    hay restauración: ver M-06); un registro inactivo con espejo activo no
    restaura: se avisa y se ofrece descartar el espejo.

**Evidencia:** `hkcu-antes.txt`, `hkcu-despues-arranque.txt`,
`hkcu-despues-cancelar.txt`, `hkcu-despues-aplicar.txt`,
`hkcu-despues-revertir.txt`, `hkcu-despues-desajuste.txt`, `registro-antes.txt`
y sus copias tras arranque, aplicar, revertir y desajuste,
`preferences-antes.json` y copias tras arranque, aplicar, revertir y restablecer,
`policy-antes.txt`, `policy-despues.txt`, capturas de la fila de estado, del
diálogo de confirmación y del aviso de entrega, y `pasos.md` con la matriz del
paso 8 (sin reinicio / tras cerrar sesión / tras reiniciar la app).

**Criterio de fallo:** el arranque escribe `0`, crea o modifica el respaldo sin
una toma explícita; el arranque pisa un valor distinto del escrito por
Capturador; se toma Impr Pant con la política bloqueada, sin respaldo o cuando
el valor ya era `0` sin registro; se restaura (o se borra el registro) cuando
`actual != WrittenValue`; no se restaura cuando coincide y el usuario lo pide;
se declara «entrega verificada» sin una pulsación física o se presenta el
registro aceptado como entrega; se escribe HKLM, se pide elevación o se modifica
la política; se acepta un atajo AltGr sin aviso; «Restablecer valores» pierde el
respaldo; se restaura usando el espejo en vez del registro; el estado mostrado no
coincide con el `reg query`.

**No comprobable aquí:** la entrega física de la tecla y los diálogos nativos
solo los confirma una persona; `RegisterHotKey` con éxito no demuestra entrega
[M]. La política bloqueada requiere un equipo administrado, y el cierre de
sesión no se automatiza.

---

### M-02 · X del panel: ocultar sin salir, atajos vivos, «Salir» real

**Preparación**

1. App abierta, bandeja visible (icono en el área de notificación; si está
   oculto, abrir el desbordamiento), y **una captura en el lote** (para poder
   comprobar que el lote sobrevive).
2. Confirmar que la app no está en Alt+Tab ni en la barra de tareas (es
   `tool_window` + `skip_taskbar`). [C]
3. Diagnóstico de clic (B-3 resuelto): activar el interruptor **antes** de
   abrir la app (se lee por proceso). `1`/`compact` anota cada clic y cada
   transición; `2`/`all` añade todos los `WM_NCHITTEST`. Sin la variable es
   no-op.

```
$env:CAPTURADOR_CLICK_DIAG = "1"
$env:CAPTURADOR_CLICK_DIAG_FILE = "$env:TEMP\click-diag.log"   # opcional; por defecto %TEMP%\capturador-click-diag-<pid>.log
Start-Process .\target\debug\capturador.exe
```

**Pasos**

1. Anotar el proceso: `Get-Process capturador | Select-Object Id,Responding`.
2. Abrir el panel (atajo o bandeja → «Abrir panel») y pulsar la X de la cabecera.
   Su tooltip es «Ocultar panel (sigue en la bandeja)». [C]
3. **Esperado:** el panel desaparece; el proceso sigue vivo con el mismo `Id`;
   el icono de bandeja permanece. La X **no** vacía el lote ni cambia el
   portapapeles. [C: la X llama a `hide_panel()`, no a `quit()`]
4. **Atajos vivos:** con Bloc de notas en primer plano, pulsar Impr Pant.
   Esperado: aparece el selector; `Esc` lo cancela. Repetir con bandeja →
   «Abrir panel»: el lote conserva su número de capturas y su selección.
5. **Log de clic:** esperado **una** entrada por clic con el elemento pulsado
   (la X es `panel-cap-close`, por debajo `panel-header` y la tarjeta sin clave
   [C]), la acción de ocultar y el resultado; **ninguna** entrada si se pulsa el
   fondo de la tarjeta. No deben aparecer duplicados por pulsación, ni rutas, ni
   píxeles. El formato exacto lo describe `reports/X-01-click-diagnosis.md`.
6. Repetir el ciclo abrir → X dos veces seguidas, con una captura en el lote
   entre medias: no debe haber entradas de error, ni dos ocultados por una sola
   pulsación, ni pérdida del lote.
7. **«Salir»:** bandeja → «Salir». Esperado: el icono desaparece, el proceso
   termina (`Get-Process capturador` no devuelve nada) y los atajos dejan de
   funcionar (Impr Pant ya no abre el selector o vuelve a Recortes). [C: `Quit`
   → `AppHandle::quit()`]
8. Reabrir la app: debe arrancar limpia, sin doble icono de bandeja ni doble
   registro de atajos (`Ajustes → General`: cabecera de registro cualificada, sin un
   «4/4 atajos» que mezcle registro con entrega [C]).
9. **Auto-ocultado (opcional, mismo mecanismo de foco):** activar «Ocultar al
   perder foco» en Ajustes → General, abrir el panel desde la bandeja
   y no hacer clic. Esperado: el panel permanece visible mientras se usa y se
   oculta al pasar a otra ventana. Si desaparece al instante sin interacción,
   anotarlo como problema de foco (relacionado con **B-2**).

**Evidencia:** captura antes/después, salida de `Get-Process` antes y después
de la X y de «Salir», log del interruptor (si existe) y `pasos.md`.

**Criterio de fallo:** la X cierra el proceso o pierde el icono; el lote o el
portapapeles cambian al ocultar; los atajos dejan de responder con la app
oculta; «Salir» deja proceso o icono fantasma; el panel reaparece solo; el log
registra el clic sin la acción o la acción sin clic.

---

### M-03 · Ctrl+S local y Ctrl+Mayús+S global

**Preparación**

1. Dos capturas en el lote (la primera con `Impr Pant`; la segunda
   iniciando sesión con `Ctrl+Impr Pant` y capturando, que añade al lote), una
   carpeta vacía `...\M-03\destino\` y otra
   `...\M-03\destino-ocupado\` con un PNG cualquiera.
2. Bloc de notas abierto con texto sin guardar (para el atajo global y para
   comprobar que `Ctrl+S` no se registra globalmente).
3. Anotar el contenido actual del portapapeles (texto o imagen) para detectar
   cambios no pedidos.

**Pasos**

1. **Foco del panel (B-2):** abrir el panel por bandeja o atajo y hacer un clic
   en una zona neutra de la tarjeta (eso retira `WS_EX_NOACTIVATE`; ACT-01).
   Pulsar `Esc`. Esperado: el panel se oculta y el teclado vuelve a la app
   anterior. Reabrir con la bandeja.
   **Si `Esc` no oculta ni tras el clic:** el panel no recibe teclado; registrar
   y **detener M-03**: el resto no es fiable sin foco.
   **Antes del clic**, `Ctrl+S` con otra app en primer plano debe abrir el
   diálogo **de esa app**: si ya abre el de Capturador, anotarlo como regresión
   de ACT-01.
2. Con el lote en 2 y el panel enfocado, pulsar `Ctrl+S`. Esperado: diálogo
   nativo «Elegir destino del lote» (con 2 o más capturas es un selector de
   carpeta, no de archivo [C]).
3. **Cancelar.** Esperado: mensaje «Guardado cancelado.»; la carpeta destino
   sigue vacía (listar antes/después); el lote sigue con 2 capturas y el
   portapapeles no cambia.
4. Repetir `Ctrl+S` y elegir `...\M-03\destino\`. Esperado: «Guardados 2 PNG en
   <carpeta>» y **dos** archivos. Nombres del tipo `Captura-<grupo>-0001.png`
   (vienen del almacén temporal del lote [C]); deben ser distintos entre sí
   y coincidir con lo guardado.
5. **Colisión:** guardar otra vez el mismo lote en la misma carpeta. Esperado:
   otros dos archivos con sufijo ` (1).png`, **sin** sobrescribir. Comprobar con
   `Get-FileHash` que los dos primeros no cambiaron (`save_one` usa
   `create_new` y sufija [C]). No debe aparecer ningún diálogo de «reemplazar».
6. **Una sola captura:** limpiar el lote, capturar una, pulsar `Ctrl+S`.
   Esperado: diálogo «Guardar captura PNG» con un nombre sugerido pendiente de la
   verificación final del hub y filtro PNG; guardar en
   `...\M-03\` y comprobar que el PNG existe, que sus dimensiones coinciden con
   la captura y que el lote no se vació. Si el nombre elegido ya existe, se
   genera ` (1)` igual que en el paso 5.
7. **Global:** con Bloc de notas enfocado, pulsar `Ctrl+Mayús+S`. Esperado:
   aparece el mismo diálogo de guardado de Capturador (atajo global
   `hotkeys.save_batch` [C]) y el Bloc de notas no guarda. Cancelar y comprobar
   que el documento del Bloc de notas sigue modificado y el lote intacto.
8. Repetir el paso 7 con el lote vacío. Esperado: no ocurre nada (sin diálogo,
   sin mensaje de error visible), porque `save()` retorna si el lote está vacío
   [C]. Anotar el comportamiento observado; si abre un diálogo, es una
   diferencia con el código que debe revisarse.
9. **`Ctrl+S` no es global:** con Bloc de notas enfocado, pulsar `Ctrl+S`.
   Esperado: se abre el diálogo de guardado **de Bloc de notas** y Capturador no
   muestra ningún diálogo. Comprobación adicional de solo lectura: en
   `Ajustes → Atajos` existen cuatro atajos (captura, sesión, finalizar,
   guardar lote) y ninguno es `Ctrl+S` [C].

**Evidencia:** listado de carpeta y `Get-FileHash` antes/después, capturas de
los diálogos y de los mensajes, y `pasos.md` con el resultado del paso 1.

**Criterio de fallo:** `Ctrl+S` con el panel sin foco abre el diálogo;
`Ctrl+Mayús+S` no funciona desde otra app; se sobrescribe un archivo existente;
la cancelación crea archivos, vacía el lote o cambia el portapapeles; se guardan
más o menos archivos de los anunciados; un nombre sugerido contiene rutas o
caracteres inválidos.

---

### M-06 · Instalador: instalar, actualizar, arranque y desinstalación con Impr Pant

**Preparación**

1. Capturador cerrado (el instalador usa `AppMutex` y no cierra la app).
2. `cargo build --release --locked` y compilar el instalador (ISCC 6.7.3 está
   instalado y el instalador se compiló el 2026-12-11):

```
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" packaging\capturador.iss
Get-ChildItem packaging\out | Select-Object Name,Length
```

La instalación y desinstalación silenciosas **sin** la tarea de Impr Pant
(`/TASKS="!printscreen"`) ya están verificadas en este equipo (ExitCode 0 en
ambas, sin cambios en el ajuste de Windows). La matriz M-06 de abajo (tarea
marcada, actualización, restauración) sigue pendiente: requiere consentimiento
sobre Impr Pant y prueba física de la tecla.

3. Guardar el estado previo de solo lectura: el interruptor de Windows, el
   respaldo y la entrada de inicio. Los comandos pueden devolver «no se pudo
   encontrar» con código de salida 1: es un resultado válido, no un error.

```
reg query "HKCU\Control Panel\Keyboard" /v PrintScreenKeyForSnippingEnabled 2>&1 | Tee-Object "$ev\M-06\printscreen-antes.txt"
reg query "HKCU\Software\Capturador\PrintScreen" /s 2>&1 | Tee-Object "$ev\M-06\registro-antes.txt"
reg query "HKCU\Software\Capturador\Installer" /s 2>&1 | Tee-Object "$ev\M-06\installer-antes.txt"
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v Capturador 2>&1 | Tee-Object "$ev\M-06\run-antes.txt"
```

El registro canónico es `HKCU\Software\Capturador\PrintScreen` (el `.iss` actual
ya lo usa). `HKCU\Software\Capturador\Installer` solo se consulta como
compatibilidad: una instalación antigua puede tener ahí el respaldo y el
instalador lo migra como `Origin=legacy-installer` antes de borrarlo. Si el
equipo no es desechable, usar una VM o restaurar el estado al terminar cada caso
(con consentimiento del dueño).

4. Cada caso parte del mismo estado inicial. Anotar también
   `HKCU\...\Run\Capturador` antes y después: la app solo escribe esa entrada
   si el usuario activa «Iniciar con Windows».

**Casos**

| Caso | Pasos | Esperado |
|---|---|---|
| M-06a · Restauración | Instalar con la tarea `printscreen` marcada; no tocar el valor desde Windows; desinstalar. | Se restaura el valor previo exacto (o se elimina si no existía). El registro de propiedad queda limpio. |
| M-06b · Valor cambiado por el usuario | Instalar; poner `PrintScreenKeyForSnippingEnabled` en `1` desde Configuración de Windows; desinstalar interactivo. | No se toca (`1` sigue). Se avisa de que el valor actual no es el escrito por Capturador. |
| M-06c · Preferencias borradas | Instalar; borrar `%LOCALAPPDATA%\Capturador\preferences.json`; desinstalar. | Se restaura igualmente: el respaldo vive en el registro. |
| M-06d · Silencioso | `setup /SILENT` y `unins000 /SILENT` sin tocar el valor. | Se restaura; sin diálogos. |
| M-06e · Silencioso con cambio | Instalar; cambiar el valor a `1`; desinstalar silencioso. | No se toca; el log del desinstalador lo indica. |
| M-06f · Actualización | Instalar; anotar el respaldo; instalar encima con la tarea marcada; desinstalar. | El respaldo original no se sobrescribe y se restaura el valor previo original. |
| M-06g · Sin abrir la app | Instalar y desinstalar sin abrir Capturador. | Se restaura: lo hizo el instalador. |
| M-06h · Tarea desmarcada | Instalar con `/TASKS="!printscreen"`. | No se escribe `0` ni se crea respaldo; desinstalar no cambia nada. |
| M-06i · Política bloqueante | En una VM con `MakePrintScreenKeyYieldable=0`, instalar. | Aviso; no se escribe el valor de usuario; la guía ofrece el atajo alternativo. |
| M-06j · Otro usuario | Instalar como A; desinstalar como B. | B no toca el HKCU de A (límite documentado). |
| M-06k · Arranque sin aprobación | Instalar (o dejar un respaldo activo); abrir Capturador con `capture = Impr Pant` y sin haber aprobado la toma. | No se reescribe Impr Pant en silencio: el valor de Windows no cambia; se ofrece aprobación explícita (Ajustes) y, mientras no se dé, se registra el atajo alternativo (`Ctrl+Alt+C`; si está ocupado, `Ctrl+Alt+X`) y se informa cuál quedó. Si se da la aprobación, se aplica la toma con respaldo y se registra Impr Pant. |

**Evidencia:** `printscreen-antes.txt` y sus copias después de instalar,
arrancar y desinstalar; `registro-antes.txt` y sus copias (canónico);
`installer-antes.txt` solo si había una clave antigua que migrar;
`run-antes.txt`/`run-despues.txt`; lista de `packaging\out`; capturas de la
página de tareas, del aviso de desinstalación y de la aprobación de arranque;
log del instalador/desinstalador en los casos silenciosos.

**Criterio de fallo:** UAC o instalación para todos los usuarios; el
instalador toca HKLM; **restaurar un valor que no escribió Capturador**;
**no restaurar el suyo** cuando el actual coincide; **tomar Impr Pant al
arrancar sin aprobación**; **sobrescribir el respaldo en una actualización**;
la casilla marcada no escribe el ajuste o lo escribe con la casilla
desmarcada; la desinstalación borra o reescribe el ajuste sin aviso cuando el
valor es ajeno; borra un valor `Run` que apunta a otro programa; deja el
proceso, el icono o los atajos activos.

**Nota de implementación (para el hub, no es un fallo de esta prueba):** el
`.iss` actual ya usa el registro unificado `HKCU\Software\Capturador\PrintScreen`,
condiciona la escritura a la tarea, la política, el respaldo y la ausencia de un
cambio activo previo, y restaura solo si `actual == WrittenValue` (interactivo
avisa; silencioso lo deja en el log). El flag `--setup-printscreen` sigue
cableado en `[Run]`. El instalador ya está compilado; lo que falta no es código
sino **ejecutar la matriz M-06 en Windows** con consentimiento sobre Impr Pant
y prueba física de la tecla; nada de esta matriz se marca como probado hasta
entonces.

---

### M-07 · Recuadro de extremo a extremo con DPI mixto

**Preparación**

1. Dos monitores (o uno al 150 % y otro al 100 %) con el escritorio extendido;
   anotar resolución y escala de cada uno (`Configuración → Pantalla`).
2. Generar un patrón con medidas conocidas (rejilla de 1 px cada 20 px y bloques
   de color de 10×10 en las esquinas):

```
$pat = "$ev\M-07\patron.png"
Add-Type -AssemblyName System.Drawing
$bmp = [System.Drawing.Bitmap]::new(400, 300)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.Clear([System.Drawing.Color]::White)
$red = [System.Drawing.Pen]::new([System.Drawing.Color]::Red, 1)
for ($x = 0; $x -lt 400; $x += 20) { $g.DrawLine($red, $x, 0, $x, 299) }
for ($y = 0; $y -lt 300; $y += 20) { $g.DrawLine($red, 0, $y, 399, $y) }
$g.FillRectangle([System.Drawing.Brushes]::Blue, 0, 0, 10, 10)
$g.FillRectangle([System.Drawing.Brushes]::Green, 390, 0, 10, 10)
$g.FillRectangle([System.Drawing.Brushes]::Blue, 0, 290, 10, 10)
$g.FillRectangle([System.Drawing.Brushes]::Green, 390, 290, 10, 10)
$g.Dispose(); $bmp.Save($pat, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
```

3. Inspector de píxeles reutilizable (solo lectura): guardar como
   `$ev\M-07\inspector.ps1` y ejecutar `& $ev\M-07\inspector.ps1 <ruta.png>`.

```
param([Parameter(Mandatory)][string]$Path)
Add-Type -AssemblyName System.Drawing
$img = [System.Drawing.Bitmap]::FromFile((Resolve-Path $Path))
"{0}: {1}x{2}" -f (Split-Path $Path -Leaf), $img.Width, $img.Height
foreach ($p in @(@(0,0),@(5,5),@(200,150),@(395,5),@(5,295),@(395,295),@(205,155))) {
  $c = $img.GetPixel($p[0], $p[1])
  "  ({0},{1}) = #{2:X2}{3:X2}{4:X2}" -f $p[0], $p[1], $c.R, $c.G, $c.B
}
$img.Dispose()
```

   Esperado sobre `patron.png` (400×300): `(0,0)` azul, `(5,5)` azul,
   `(395,5)` verde, `(5,295)` azul, `(395,295)` verde, `(200,150)` rojo (ambas
   coordenadas múltiplo de 20), `(205,155)` blanco.
4. Opcional, para tiempos: `$env:CAPTURADOR_DIAG="1"` y
   `$env:CAPTURADOR_DIAG_FILE="$ev\M-07\diag.txt"` **antes** de abrir la app
   (se lee una vez por proceso). El diagnóstico no cambia el comportamiento ni
   los píxeles [C].
5. Contexto: RG-02 cubre con pruebas deterministas los vectores de geometría
   (origen negativo, arrastre inverso, huecos, clamp y decisión de release) y el
   recorte de producción es una única función pura probada byte a byte. Eso no
   demuestra píxeles de pantalla real ni DPI mixto: esta prueba manual es la que
   falta.

**Pasos**

1. Abrir el patrón en Paint (`mspaint.exe "$pat"`) y dejarlo al 100 % de zoom,
   en el monitor al 100 %. Comprobar previamente que Paint lo muestra 1:1: las
   líneas de la rejilla deben verse de **un** píxel, sin suavizado.
2. Desde otra app o el escritorio, pulsar Impr Pant. Esperado: fondo atenuado,
   borde del recuadro y etiqueta de tamaño, sin parpadeo perceptible al mover
   el ratón. F1-01 (parpadeo) está **validado manualmente por el usuario
   (2026-12-08)**; no hay matriz visual automatizada, así que si el parpadeo
   reaparece en esta pasada se anota como regresión y se graba.
3. Arrastrar exactamente desde la esquina superior izquierda del patrón hasta
   200 px a la derecha y 100 px abajo (10 columnas y 5 filas de rejilla).
   **Esperado:** la etiqueta del recuadro dice `200x100 px`; al soltar, el lote
   gana una captura y el portapapeles pasa a tener la imagen.
4. Guardar esa captura con `Ctrl+S` en `...\M-07\cosido.png` y pasarle el
   inspector. Esperado: 200×100 px y píxeles idénticos al patrón en las mismas
   coordenadas relativas: `(0,0)` azul, `(9,9)` azul, `(10,10)` blanco,
   `(20,20)` rojo, `(199,99)` blanco. Las líneas rojas deben ser `#FF0000`
   puro, de 1 px. Anotar la dimensión observada: un desfase de 1 px en el
   contenido es el defecto R-01b aunque la dimensión cuadre.
5. **Desfase:** repetir la selección empezando 20 px a la derecha y 20 abajo
   (esquina de rejilla). Esperado: el bloque azul de la esquina **no** aparece y
   el primer píxel del PNG es rojo (línea de rejilla en 20,20). Si el bloque
   azul sigue apareciendo, el recorte no corresponde a la selección (R-01b).
6. **Portapapeles:** pegar con `Ctrl+V` en una zona nueva de Paint. Esperado:
   una sola imagen con las mismas dimensiones que `cosido.png`. Pegar con
   `Ctrl+V` en una carpeta vacía de Explorer. Esperado: **un** PNG; comprobar
   su ruta (`%LOCALAPPDATA%\Capturador\Clipboard\...`) y que el archivo abre
   con las mismas dimensiones.
7. **Monitor al 150 %:** repetir 3–6 con el patrón en el monitor al 150 %.
   Esperado: la etiqueta del recuadro muestra píxeles **físicos** (el proceso es
   PMv2 [C]), de modo que seleccionar 200 px de patrón sigue diciendo `200x100`;
   el PNG resultante mide lo mismo que la etiqueta y la rejilla sigue a 1 px. Si
   la etiqueta dice ~133 px y el PNG sale más pequeño, hay mezcla de píxeles
   lógicos y físicos.
8. **Cruce del seam:** colocar el patrón abarcando los dos monitores (Paint
   maximizado entre ambos o dos ventanas alineadas) y seleccionar una franja
   que cruce la frontera. Esperado: sin desplazamiento ni costura; el ancho del
   PNG ≈ 20 × nº de intervalos de rejilla contados en la imagen (±2 px) y las
   líneas siguen a 1 px en ambos lados.
9. **Coordenadas negativas:** con un monitor a la izquierda o encima del
   principal, seleccionar allí y comprobar que la captura no sale negra ni
   desplazada.
10. **Cancelación:** repetir una selección y pulsar `Esc` antes y después de
    arrastrar. Esperado: no se añade nada al lote ni se toca el portapapeles; el
    foco vuelve a la app anterior.

**Evidencia:** `patron.png`, `cosido.png` y las capturas del 150 % y del seam,
salida del inspector para cada PNG, `diag.txt` si se activó, y `pasos.md` con
DPI/resolución de cada monitor y la tabla etiqueta ↔ dimensiones.

**Criterio de fallo:** el PNG no coincide con la zona seleccionada (bloques
desplazados o sobrantes); la etiqueta y el PNG discrepan; aparece reescalado
(líneas de 2 px o suavizadas); la captura sale negra en monitores con
coordenadas negativas o al cruzar el seam; el portapapeles recibe más de una
imagen o un archivo distinto; cancelar altera lote o portapapeles.
