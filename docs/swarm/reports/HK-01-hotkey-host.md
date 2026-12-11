# HK-01 — Host de hotkey de hilo (Impr Pant)

Estado: **implementado**; 7 pruebas propias pasan. Sin cablear en `ui.rs` (HK-02).

## Ficheros
- `src/hotkey_host.rs` (nuevo). Solo `run_host` usa Win32; `Chord` es puro.
- `src/main.rs`: `#[cfg(windows)]` + `#[allow(unsafe_code)]` + `mod hotkey_host;`.

## API final
`VK_SNAPSHOT: u16 = 0x2C`, `MOD_ALT/CONTROL/SHIFT/SUPER/NOREPEAT: u32` (`0x0001`,
`0x0002`, `0x0004`, `0x0008`, `0x4000`), `Chord { pub modifiers: u32, pub vk: u16 }` con
`parse(&str) -> Result<Self, String>`, `needs_thread_hotkey(&self) -> bool`,
`win32_modifiers(&self) -> u32`; `ThreadHotkey::{ spawn(chord, Box<dyn Fn() + Send>) -> Result<Self, String>, stop, Drop }`.

## Decisiones
1. **Handshake por canal**: `mpsc::channel::<Result<u32, u32>>()`; el hilo manda
   `GetCurrentThreadId()` tras un registro TRUE y el código de `GetLastError` si FALSE
   (L189-215). `spawn` bloquea en `recv()` y, en error o canal cerrado, `join()` limpia el hilo.
2. **Registro antes de bombear**: `RegisterHotKey(null, HOTKEY_ID, win32_modifiers(), vk)`
   (L268); si devuelve 0, `send(Err(code)); return;` y no hay bucle (L268-272).
3. **Parada**: `PostThreadMessageW(thread_id, WM_QUIT)` (L227) con hasta 50 reintentos de
   1 ms (la cola ya existe tras registrar; cubre la carrera con `GetMessageW`), luego `join`.
   `stop` toma `Option<JoinHandle>` (L221) ⇒ idempotente; `Drop` lo llama.
4. `GetMessageW` = 0 (`WM_QUIT`) o -1 corta el bucle; se desregistra y termina (L285-296).
   Solo `message == WM_HOTKEY && wParam == HOTKEY_ID` dispara `on_trigger()`.
5. `on_trigger` corre **en el hilo `hotkey-host`**: documentado en cabecera y en `spawn`;
   el handler debe reenviar con `AppHandle::update`.
6. **Parse**: reutiliza `crate::hotkeys::translate_part` (tabla ES/EN única) en vez de
   `hotkeys::parse`, que exige Ctrl o Alt y rechazaría «Impr Pant» sin modificadores.
   `vk_for_key` es local: `printscreen`, `a-z`, `0-9`, `f1-f24`; resto →
   `Err("tecla no soportada para atajo global: …")`.
7. **`MOD_NOREPEAT`** no vive en `Chord.modifiers`; lo añade `win32_modifiers()` (L136),
   probado `Ctrl+Impr Pant → 0x4002` e `Impr Pant → 0x4000`.
8. Pureza fijada por tipo: `let decision: fn(&Chord) -> bool = Chord::needs_thread_hotkey;` (si se ata al panel, no compila).

## Verificación
- `cargo test --locked hotkey_host`: **7/7 ok** (formas ES/canónicas, mayúsculas/espacios,
  mapa completo de teclas, inválidos, `needs_thread_hotkey`, `win32_modifiers`, pureza).
- `cargo test --locked` (suite completa): **710 passed, 3 failed, 3 ignored**. Los 3 fallos
  son ajenos y en ficheros que no toqué: `settings_view::tests::every_visible_text_…`
  (settings_view.rs:3829), `…switching_language_retranslates…` (settings_view.rs:3908) y
  `toast::tests::heights_have_no_overlaps_or_gaps_at_common_scales` (toast.rs:1207; el
  fichero estaba en edición concurrente). Baseline 648/3 obsoleto: ahora hay 716 pruebas.
- `cargo check --locked`: sin errores y sin warnings de `hotkey_host`.

## Desviaciones
1. Ejecuté `cargo fmt -- src/hotkey_host.rs` (mal: `cargo fmt` ignora el argumento y
   formatea el crate entero; rustfmt además sigue los `mod` desde `main.rs`). Reordenó las
   declaraciones `mod` y reescribió mtime de todos los `.rs`, sin cambios semánticos. En
   `main.rs` `mod hotkey_host` quedó **antes** de `mod hotkeys` (alfabético real, `_` < `s`);
   dejarlo después rompe `cargo fmt --check` con `reorder_modules`.
2. `#![allow(dead_code)]` dentro del módulo: sin él `cargo check` suma 14 warnings porque
   nada lo usa aún. Se retira en HK-02; la declaración de `main.rs` es la pedida.

## Pendiente para `ui.rs` (HK-02)
- `Chord::parse` del valor guardado → si `needs_thread_hotkey()`, `ThreadHotkey::spawn(chord,
  Box::new(move || handle.update(...)))`; el resto sigue con `register_shortcut`.
- Guardar el `ThreadHotkey` en el estado (su `Drop` desregistra) o llamar `stop()` al cerrar.
- `registration_spec_for` rechaza el atajo sin Ctrl/Alt: no vale como vía para Impr Pant.