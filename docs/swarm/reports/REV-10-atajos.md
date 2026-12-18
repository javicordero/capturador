# REV-10 — Atajos globales

Revisión de solo lectura; único archivo escrito: este informe. No se editó
código/configuración/documentación, no se tocó el registro real ni preferencias
reales, no hubo release/instalador y no se mató ningún proceso.
Etiquetas: **[F] fallo comprobado** (código, prueba o medición existente);
**[S] sospecha** (sin medir). La **entrega física de la tecla es manual**.
Línea base declarada: 731/0/3 (OCR 768/0/4). Ejecutado: `cargo test --locked
hotkey` → **38 passed, 0 failed** (696 filtradas); `cargo test --locked
panel_activation` → **17 passed, 0 failed** (717 filtradas). Ninguna registra
teclas de verdad.

## Verificado correcto

- **Impr Pant sin modificadores va al host por hilo**: `hotkey_route`
  (`src/ui.rs:238-247`) solo desvía si `Chord::needs_thread_hotkey`
  (`src/hotkey_host.rs:124-126`: modificadores 0 y VK_SNAPSHOT), y el hilo usa
  `RegisterHotKey(hwnd = NULL, ...)` (`src/hotkey_host.rs:253-262`). RC-02
  midió retención ≥50 s en cola de hilo y liberación inmediata ligada a ventana.
- **Confirmación y cierre**: `spawn` bloquea hasta el resultado real y propaga
  el error (`src/hotkey_host.rs:184-207`); `stop` es idempotente y `Drop` lo
  llama (`:217-237`); las pruebas usan un hilo real sin registrar la tecla
  (`:466-486`).
- **Ranuras**: `release` para el host antes de sustituirlo
  (`src/ui.rs:348-364`); `quit` libera todas (`src/ui.rs:1850-1857`); ocultar
  no libera (`src/ui.rs:1835-1841`) y `Effect::Hide` solo oculta
  (`src/ui.rs:1762-1785`): los atajos deben seguir vivos con la X.
- **Retiro un hallazgo previo mío**: `arm_panel_keyboard` **sí** está cableado en
  `src/panel_view.rs:960-971` (`on_any_press` de la raíz, fuera de la cabecera)
  y aplica `ActivationEvent::Clicked` en `src/ui.rs:1737-1742`. El contrato de
  `panel_activation.rs` está cumplido; no es un defecto.

## Hallazgos importantes

1. **[F] `Ctrl+S` solo se reserva en el campo de guardado.** `is_local_save`
   solo se comprueba para `ShortcutAction::Save` (`src/ui.rs:1330`,
   `src/ui.rs:2677-2678`), pero el grabador puede emitir `ctrl+s` para
   «Capturar» (`src/settings.rs:1958-1990`) y se registra global: consume la
   tecla y el handler local (`src/ui.rs:3142-3148`) no corre; `src/hotkeys.rs:14-16`
   afirma lo contrario. Arreglo: reservarlo para **todos** los campos en
   `hotkey_route`/`reregister_hotkeys` y probarlo campo a campo.
2. **[F] La capa de validación de `hotkeys.rs` no la usa producción.** El
   contrato (`src/hotkeys.rs:24-31`) dice que `ui.rs` registra con
   `registration_spec_for` y ejecuta `on_trigger`; ambos (`:450`, `:578`) solo
   aparecen en pruebas. `shortcut_handler` llama a `s.save(tx)`
   (`src/ui.rs:186-193`) y el registro real usa `hotkey_route`
   (`src/ui.rs:2665-2737`): las pruebas de Ctrl/Alt y reserva de Ctrl+S no
   protegen la ruta ejecutada. Arreglo: usarla en producción o retirarla y
   documentar la ruta real.
3. **[F] «Registro aceptado por Windows: 4/4 atajos» no distingue registro de
   entrega.** `shortcut_status` cuenta solo `Accepted` (`src/ui.rs:467-487`) y
   no consulta Impr Pant: con Recortes activo `RegisterHotKey(VK_SNAPSHOT)`
   puede devolver éxito y la tecla seguir yendo a Recortes
   (`src/printscreen.rs:5-7`). El panel avisa por otra banda, pero Ajustes puede
   leer 4/4 como «todo funciona». Arreglo: cualificar («registrado; entrega sin
   verificar») o marcar Impr Pant pendiente cuando `needs_fix`/`blocked`.
4. **[F] El re-registro secuencial falla al permutar atajos.**
   `reregister_hotkeys` valida el destino y luego instala ranura a ranura,
   liberando solo la que sustituye (`src/ui.rs:2688-2705`). Con
   `capture = Ctrl+Mayús+S`, `save_batch = Impr Pant` y «Restablecer valores»
   (`src/ui.rs:2838`), la ranura 0 intenta Impr Pant mientras la 3 la retiene:
   falla y revierte aunque el final sería válido. RC-02 midió que el doble
   registro de la misma combinación en un proceso falla. Arreglo: soltar todas
   las afectadas primero y registrar después; si falla, soltar todas y
   restaurar.
5. **[F] «Ctrl+Alt+X también captura» es falso por defecto.**
   `src/settings_view.rs:1691-1692` lo muestra como nota de Impr Pant sin aviso;
   `src/settings_texts.rs:838-839` repite «Usa Ctrl+Alt+X» con política
   bloqueada. Solo existe si el usuario lo asigna como captura
   (`src/ui.rs:2088-2119`); el valor por defecto es «Impr Pant»
   (`src/preferences.rs:199-205`). Arreglo: derivar la nota de
   `prefs.hotkeys.capture` o decir «puedes asignar Ctrl+Alt+X».

## Hallazgos menores

6. **[F por código; entrega [S]] Alias de Impr Pant sin host por hilo.**
   `vk_for_key` solo reconoce exactamente `printscreen`
   (`src/hotkey_host.rs:142-160`) y `translate_part` no traduce `print` ni
   `prtsc`; Rune sí los acepta (`rune/.../shortcuts/parse.rs:13,124`). Con esos
   valores `hotkey_route` cae en la ruta de ventana (`src/ui.rs:238-247`), que
   RC-02 midió que no retiene Impr Pant sin modificadores. Arreglo: añadir alias
   a `translate_part` o decidir por el `Shortcut` analizado.
7. **[F] Un guardado de preferencias fallido deja el respaldo armado en
   memoria.** `use_capturador_for_printscreen` escribe `printscreen_backup_*`
   y, si `save_preferences` falla, retorna sin restaurarlos
   (`src/ui.rs:1995-2004`): la UI ofrece «Revertir» de un cambio no hecho.
   Arreglo: limpiar los tres campos en esa rama (como la de fallo de `disable`).
8. **[F] Textos desfasados o contradictorios.** `RESTART_NOTE` dice «solo
   registra Impr Pant al abrir su ventana» (`src/printscreen.rs:48`), pero desde
   HK-02 se re-registra tras el cambio (`src/ui.rs:1935-1940`), y
   `printscreen_setup.rs:25-28` afirma que Capturador «no puede cambiar» ni
   «leer» el ajuste, mientras `printscreen.rs` lo lee/escribe y Ajustes lo
   ofrece. Arreglo: reescribir ambos textos.
9. **[S] El «Salir» del panel no libera ranuras.** `view.rs:272` usa
   `tx.quit()`, que no pasa por `State::quit` (`src/ui.rs:1850-1857`); el de
   bandeja sí (`src/ui.rs:3346`). El proceso termina y Windows suelta los
   atajos, pero se incumple el invariante de romper el ciclo `AppHandle`↔host y
   podría demorar el cierre si Rune espera a los handles. Arreglo: enrutarlo por
   `s.quit()`.
10. **[S] Carrera en `stop` si la cola del hilo no existe aún.** `stop`
    reintenta `PostThreadMessageW` solo 50 ms y hace `join`
    (`src/hotkey_host.rs:217-232`); si `RegisterHotKey` no creó la cola, el join
    esperaría a un hilo bloqueado en `GetMessageW`. Arreglo defensivo:
    `PeekMessageW(PM_NOREMOVE)` antes de registrar (como el host de prueba,
    `:496-499`).

## Validación manual pendiente

Pulsación **física** de Impr Pant (RC-02 solo midió retención y `PostMessage`);
fallback Ctrl+Alt+X asignado; X del panel con proceso/hilos vivos, Escape tras
clic y «Salir» real; bandeja tras reiniciar Explorer; `Ctrl+S` local (clic en la
tarjeta) frente a `Ctrl+Mayús+S` global; 4/4 frente a Recortes y segunda
instancia; cierre de sesión tras cambiar Impr Pant.

## Límites

Sin prueba en vivo de GUI ni entrega de teclas; sin registro ni preferencias;
sin release ni instalador. El tablero (`docs/swarm-status.md`: 648/685) está
desfasado frente a la línea base 731/768.
