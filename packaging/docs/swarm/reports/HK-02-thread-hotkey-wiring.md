# HK-02 — Cableado del host de hilo para Impr Pant

Estado: **entregado en código**; la entrega física de la tecla sigue siendo validación manual.
Fecha: 2026-12-09. Archivos propios: `src/ui.rs`, `src/hotkey_host.rs` (sin cambios en `src/hotkeys.rs` ni `src/main.rs`).

## Cambios

- `src/hotkey_host.rs:26`: retirado `#![allow(dead_code)]`; todo el módulo queda en uso (`spawn`/`stop` desde `ui.rs`, el resto dentro del host).
- `src/hotkey_host.rs:440-486`: pruebas `stop_is_idempotent_and_ends_the_host_thread` y `dropping_the_host_stops_it_too`, y `test_support::fake_host` (hilo real con cola de mensajes que termina con `WM_QUIT`, **sin** `RegisterHotKey`).
- `src/ui.rs:114`: `State.live_hotkeys: Arc<Mutex<LiveHotkeys>>` (mismo patrón de compartición que el antiguo `shortcut_ids`).
- `src/ui.rs:225-296`: `HotkeyRoute`, `hotkey_route` (decisión pura hilo vs ventana) e `install_hotkey` (suelta lo vivo y registra; propaga el resultado real).
- `src/ui.rs:324-365`: `LiveHotkeys` con una ranura por acción: `window: Option<ShortcutId>` o `thread: Option<ThreadHotkey>`, nunca las dos; `release` para el host antes de sustituirlo.
- `src/ui.rs:1302-1358`: `register_missing` (el cierre del alta gestiona la ranura), `retry_shortcuts` y `sync_registrations_from_live`.
- `src/ui.rs:1850`: `quit` suelta todos los registros vivos antes de salir.
- `src/ui.rs:1930`: `reregister_all_shortcuts` sincroniza `Registration` con el estado real, éxito o fallo.
- `src/ui.rs:2665`: `reregister_hotkeys` valida todo, sustituye, y revierte los valores confirmados si algo falla.
- `src/ui.rs:2774-2790`: `settings_callback` recibe `live_hotkeys`; en error marca `Refused` lo que no quedó vivo.
- `src/ui.rs:3294, 3302, 3380`: construcción y reparto del `Arc`.
- `src/ui.rs:3863, 3887`: pruebas de selección de ruta y de parada al soltar la ranura.

## Contrato del host

- **Impr Pant sin modificadores** (`Chord::needs_thread_hotkey`): `ThreadHotkey::spawn` registra con `hwnd = NULL` en un hilo propio. El callback corre en ese hilo y solo encola `AppHandle::update` con el mismo `shortcut_handler` de la UI; nunca toca widgets.
- **Cualquier otro atajo** (Ctrl+Impr Pant, Ctrl+Mayús+Impr Pant, Ctrl+Mayús+S, Ctrl+Alt+X…): registro por ventana de Rune como antes.
- Antes de registrar se libera la ranura anterior (`unregister_shortcut` o `stop` + join, idempotente), también al revertir y al cerrar: no quedan hilos huérfanos.
- `Registration`: `Accepted` solo si el registro es real (id de ventana guardado o hilo confirmado); si el spawn falla, `Refused` con el motivo de `RegisterHotKey`. Si una reversión no logra registrar, la fila deja de decir «4/4».
- El callback del hilo retiene un `AppHandle`; `quit` para los hosts para romper ese ciclo de referencias antes de que la app termine.

## Pruebas

- `cargo test --locked`: **731 passed, 0 failed, 3 ignored** (cargo exit 0).
- `cargo test --locked --features ocr`: **768 passed, 0 failed, 4 ignored** (cargo exit 0).
- Ninguna prueba llama a `RegisterHotKey` ni escribe preferencias: no se toca el registro de Windows.

## Solo validación manual

- Que una pulsación **física** de Impr Pant llegue a Capturador (RC-02 solo validó el canal con `PostMessage`).
- El fallback Ctrl+Alt+X tras un cambio de Impr Pant y la fila de estado real cuando otra app retiene la tecla.

## Riesgos

- `ThreadHotkey::spawn` bloquea hasta conocer el resultado; se llama al crear el panel y desde el callback de Ajustes. Es una llamada breve, no un sondeo.
- Si el proceso termina sin pasar por `quit`, el ciclo `AppHandle`↔host no se rompe por `Drop`; el proceso sale igual, pero el cierre normal debe seguir usando «Salir».
- `MOD_NOREPEAT` exige Windows 7 o posterior.
