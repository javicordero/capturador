# REV-13 · Embalaje y documentación

Fecha: 2026-12-09. Revisión estática de `packaging\capturador.iss` y de la documentación; **no** se compiló el instalador. Línea base de suite: `cargo test --locked` 731/0/3 y `--features ocr` 768/0/4; comprobé además `-- --list`: 734 y 772 pruebas totales (coherente con 731+3 y 768+4).

Resumen: **0 bloqueantes, 4 importantes, 4 menores**. Ningún defecto bloqueante del `.iss` hallado en estático; lo grave es documentación que afirma cosas que el código ya no hace.

## Hallazgos

### H-1 · Cifras de suite desfasadas · Importante · fallo comprobado
`docs/plan.md:15-16`, `docs/pruebas.md:6-8` y `:169-170`, `docs/swarm-status.md:124-126`; `docs/plan.md:142-143` las llama «la cifra vigente».
Publican 648 passed/3 ignored (651) y 685/4 (689). La suite actual es 731/0/3 y 768/0/4: `cargo test --locked -- --list` → «734 tests, 0 benchmarks»; con `--features ocr` → «772 tests, 0 benchmarks».
Arreglo: sustituir por 731/0/3 y 768/0/4 (o 734/772 totales) y quitar el «vigente» de `plan.md:142`.

### H-2 · Tamaños de panel y HUD desfasados · Importante · fallo comprobado
`docs/plan.md:49-50`, `:63-66`, `:159`, `:170`; `docs/pruebas.md:119`, `:272`; `docs/swarm-status.md:133`; `docs/capturas/README.md:5-6`, `:12-14`, `:203-204`, `:260`.
Dicen 660×230/660×280 (banda 273/323) y HUD 350×84. El código actual: `src/ui.rs:40-41` `PANEL_SIZE=(628,198)` y `PANEL_SIZE_EXPANDED=(628,248)`; `src/ui.rs:46` `HUD_SIZE=(334,68)`; `src/panel_view.rs:220` banda +43 → 241/291; lo confirman `src/ui.rs:3651-3652`. Las capturas reales (`docs/capturas/real/panel-*.png`) son 1155×478, de un build anterior: `capturas/README.md:203` las presenta como «los constantes actuales».
Arreglo: actualizar cifras y marcar/regenerar las capturas; no llamar «actuales» a las viejas.

### H-3 · README: cerrar el panel «termina la aplicación» · Importante · fallo comprobado
`README.md:13`. Contradice `src/panel_state.rs:17` (la X oculta) y `src/ui.rs:1835-1836` (`hide_panel`); solo `ExitRequested` sale (`src/ui.rs:1857`, «Salir» de bandeja).
Arreglo: «cerrarlo lo oculta en la bandeja; Salir desde la bandeja termina la aplicación».

### H-4 · README: «el panel no lee el interruptor» · Importante · fallo comprobado
`README.md:37`. `src/ui.rs:2125` llama `refresh_printscreen()` en `show_panel()` y `:639` en `open_settings()`; `src/printscreen.rs` lee HKCU y la banda muestra el estado. Es cierto que no lo modifica sin confirmación, no que no lo lea.
Arreglo: «el panel consulta el estado para informar; solo escribe si el usuario confirma».

### H-5 · README manda a un botón que no existe en el panel vivo · Importante · fallo comprobado
`README.md:35` pide «Usar Capturador para Impr Pant → Abrir Configuración de teclado» en el panel. Ese control solo está en `src/view.rs:326`, vista legacy; el panel vivo usa `panel_view::view` (`src/ui.rs:3159`) y ofrece «Arreglar Impr Pant»/«Por qué».
Arreglo: remitir a la banda del panel o a Ajustes → General → «Usar con Impr Pant».

### H-6 · Referencias de línea obsoletas · Menor · fallo comprobado
`docs/pruebas.md:117` y `:196` citan `ui.rs:1542` (hoy `show_panel` en 2125 y `open_settings` en 639); `:122` cita `settings_texts.rs:255` (texto de Impr Pant en 219); `:199` y `:479` citan `ui.rs:1042` para `set_color_scheme` (llamadas en 1380-1388); `docs/swarm-status.md:54` cita `preferences.rs:214` (`KNOWN_ROOT_KEYS` en 210); `docs/plan.md:68` cita `pin.rs:374` (literal en 369).
Arreglo: citar función/clave en vez de número de línea, o actualizar.

### H-7 · Contradicción sobre el binario release · Menor · fallo comprobado
`docs/plan.md:19` dice release «no compilado»; `docs/instalador.md:104-107` y `packaging/README.md:14-15` dicen que existe pero desfasado; `target\release\capturador.exe` existe (35 876 352 bytes, 2026-12-08 22:14:24). `docs/instalador.md:10` dice «el único paso que falta es compilar» cuando antes hay que reconstruir la release.
Arreglo: una sola versión: «release existe pero desfasada; faltan rebuild + ISCC + pruebas de instalación».

### H-8 · Guía y acceso de inicio siempre, aunque la tarea Impr Pant esté desmarcada · Menor · fallo comprobado
`packaging/capturador.iss:69` (`InfoAfterFile`) muestra la guía siempre y `:107` crea su acceso siempre; solo `:116` (ejecutar `--setup-printscreen`) depende de `Tasks: printscreen`.
Arreglo: mover la guía a un `[Run]` con `Tasks: printscreen`, o documentar que es informativa a propósito.

### H-9 · README: «no hay instalador aún» · Menor · fallo comprobado
`README.md:37`. Existen `packaging/capturador.iss` y `docs/instalador.md`; el artefacto no está compilado, pero el instalador sí está diseñado.
Arreglo: enlazar `docs/instalador.md` y precisar «script listo; .exe no compilado ni probado».

## Verificado correcto
- `AppMutex=Local\Capturador.Phase1.9d018c` (`capturador.iss:56`) == `src/platform.rs:40`.
- `--setup-printscreen` (`capturador.iss:116`) == comparación exacta en `src/main.rs:104`; `src/printscreen_setup.rs` solo abre Configuración al pulsar el botón y no escribe registro.
- Versión coherente: `Cargo.toml:3` 0.1.0 == `capturador.iss:25` == UI (`CARGO_PKG_VERSION`, `src/settings.rs:2228`).
- `PrivilegesRequired=lowest` y overrides vacío (`capturador.iss:43-45`); instalación por usuario en `{localappdata}\Programs\Capturador`.
- Todos los orígenes de `[Files]` existen (exe release, `TERCEROS.txt`, `licenses\*`, guía); sin `[Registry]` ni `[UninstallDelete]`; sin claves duplicadas en `[Setup]` ni secciones desconocidas (parser propio).
- Casilla `printscreen` marcada por defecto solo en el instalador (sin `unchecked`, `UsePreviousTasks=no`); la app no la reaplica al arrancar (escritura solo por acción explícita).
- La limpieza de `Run\Capturador` al desinstalar compara con la ruta entrecomillada que escribe `src/startup.rs` (`command_line`).
- Icono: no hay `.ico` en el repo; se usa el del ejecutable, como documentan el `.iss` y el README.
- Codificación: `.iss` y guía UTF-8 con BOM y LF (medido); `TERCEROS.txt` sin BOM (no se afirma que lo tenga).
- Licencias: versiones de `TERCEROS.txt` coinciden con las directas de `Cargo.lock`; todos los textos citados existen en `licenses\`.
- Enlaces locales y anclas resuelven (comprobación de existencia y slug aproximado); ningún enlace de archivo roto.

## Pendiente de validación (no ejecutado)
- Compilar con ISCC (prohibido en esta revisión), instalar/desinstalar, UAC, AppMutex con la app abierta, entrega física de Impr Pant y firma. La checklist I-02…I-22 de `docs/instalador.md` sigue sin ejecutar.
- Conclusión: el embalaje es coherente en estático con la app real; lo que no está demostrado es que compile e instale, y la documentación debe corregirse antes de declarar nada «vigente».
