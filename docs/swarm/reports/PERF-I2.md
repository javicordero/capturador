# PERF-I2 · Integración de la tanda 3c2

- **Fecha:** 2026-12-12 · **Rama:** `main` (Windows 11) · **HEAD de partida:** `586b844`.
- **Ámbito:** integrar sin commitear los cambios de PERF-W-T1 (miniaturas),
  PERF-W-S1 (arranque), PERF-W-F1 (frame/HUD/avisos), PERF-W-O1 (overlay) y
  PERF-W-W1 (preferencias), reconciliar solapes y dejar la suite en verde.
- **Reglas:** las de `AGENTS.md`; sin push, sin repos hermanos, sin
  dependencias nuevas ni cambios de revisión de Rune, sin `unsafe` nuevo fuera
  de la envoltura Win32 existente.

## 1. Inventario de partida

`git status` antes de integrar: 14 archivos modificados y `src/image_budget.rs`
sin rastrear (1 692 inserciones, 212 borrados en total), más los informes
`PERF-W-{T1,S1,F1,O1,W1}.md` y documentación de otras rondas sin rastrear que
**no** se toca (`PERF-A*`, `PERF-BASE-*`, `PERF-R1-*`, borradores de release y
winget).

## 2. Reconciliación de solapes

### 2.1 `toast.rs` y `toast/`

- En el árbol final `src/toast.rs` **no** tiene cambios. F1 tocó
  `toast/{clock,queue,window}.rs` y T1 tocó `toast/thumbs.rs`: archivos
  disjuntos, y ambas versiones están presentes en el árbol integrado.
- El estado intermedio que citaba el informe de F1 (campos `budget_dirty` y
  `release_thumbs` en `toast.rs`/`toast/model.rs`) **no existe** en el árbol
  final: `git grep` no encuentra `budget_dirty` ni `release_thumbs`. La
  versión integrada del presupuesto vive en `toast/thumbs.rs`
  (`MAX_CACHED_BYTES`, `cached_thumb_bytes`, `evict_thumbs`), sin campos
  sueltos en la pila.
- `sync_toast_session` (antes `pub(super)` en `ui/notices.rs`) se retiró y
  **no quedan llamadores** en `src/`; solo aparece en informes históricos de
  `docs/`.
- La prueba `toast::queue` de la tarjeta desalojada y su miniatura une las dos
  áreas: pasa en la suite completa.

### 2.2 Árbol de módulos de `image_budget.rs`

T1 lo declaró con `#[path = "image_budget.rs"]` dentro de `panel_thumbs`
(con un re-export `pub(crate) use`) porque `main.rs` no era suyo en esa ronda.
El integrador sí puede tocar `main.rs`, así que se corrigió:

- `src/main.rs`: `#[cfg(any(windows, target_os = "linux"))] mod image_budget;`
  junto al resto de módulos multiplataforma.
- `src/panel_thumbs.rs` y `src/toast/thumbs.rs`: importan
  `crate::image_budget::unique_bytes`.
- Ya no hay ningún `#[path]` de código en `src/` (solo las menciones en
  comentarios de `platform/paths.rs`, preexistentes).

### 2.3 Avisos de `panel_thumbs.rs`

Los `dead_code` que citaban F1/O1/S1/W1 (`decoded_bytes`, `budget_bytes`,
`budget_dirty`, `release_thumbs`) ya no aparecen: `cargo check --locked
--all-targets` termina **sin ningún aviso**. El `expect(dead_code)` del
módulo sigue cumpliéndose.

## 3. Verificación exacta

| Comando | Resultado |
|---|---|
| `cargo check --locked --all-targets` | **exit 0**, 0 avisos |
| `cargo test --locked` | **1093 passed, 0 failed, 13 ignored** (exit 0) |
| `rustfmt --check --edition 2024 --config skip_children=true` sobre los 16 archivos tocados | **exit 0** |

Notas:

- El árbol base **no** era fmt-clean y no se reformateó código ajeno. Solo
  había diferencias en tres archivos de la tanda y todas en líneas nuevas:
  `src/image_budget.rs`, `src/toast/thumbs.rs` y `src/ui/session.rs`; se
  aplicó `rustfmt` únicamente a esos tres y ahora los 16 tocados pasan
  `--check` (con `skip_children`, para no arrastrar submódulos no tocados).
- La suite completa se ejecutó antes de la serie de commits y de nuevo tras
  mover `image_budget` a la raíz del crate: mismo resultado.

## 4. Revisión de reglas

- **`unsafe`:** las únicas líneas nuevas con `unsafe` están en
  `windows/gdi.rs` y `windows/overlay.rs`, dentro de la envoltura Win32
  existente (módulos con `#[allow(unsafe_code)]`). Ningún módulo sin ese
  permiso gana `unsafe`.
- **Dependencias:** `Cargo.toml` y `Cargo.lock` sin cambios.
- **API pública:** el crate es un binario sin `lib`; los añadidos son
  `pub`/`pub(crate)` dentro de módulos privados o `pub(super)`
  (`refresh_size`). `sync_toast_session` se retira sin llamadores.

## 5. Commits

| Hash | Mensaje | Archivos |
|---|---|---|
| `7fe791c` | `perf(thumbs): bound panel and toast thumbnail caches by decoded bytes` | `src/main.rs`, `src/image_budget.rs`, `src/panel_thumbs.rs`, `src/toast/thumbs.rs` |
| `26a7b08` | `perf(startup): honest startup marks and deferred first-frame work` | `src/ui/run.rs` |
| `c277e08` | `perf(toast): skip redundant polling, sizing and HUD repaints` | `src/toast/{clock,queue,window}.rs`, `src/ui/{session,notices}.rs` |
| `fcdfe44` | `perf(overlay): cap paint buffer memory and speed up pixel passes` | `src/platform/capture/{limits,mod,pixels}.rs`, `src/platform/capture/windows/{gdi,overlay}.rs` |
| `cb9695a` | `perf(prefs): coalesce save completions and drain the writer at exit` | `src/ui/settings_bridge.rs` |
| (este commit) | `docs(swarm): record the performance round 3c2 worker reports and integration` | los cinco `PERF-W-*.md` y este `PERF-I2.md` |

Sin push: la rama queda por delante de `origin/main`.

## 6. Riesgos restantes

- **Miniaturas, cuenta de bytes:** se cuenta `w*h*4` (mip 0); Rune retiene
  además ~1/3 para mips. Las decodificaciones pendientes o fallidas cuentan 0.
  Panel y aviso tienen `ImageCache` separadas: el mismo PNG se decodifica una
  vez por superficie.
- **Miniaturas, clave de caché:** `(ruta, escala)`, no `mtime+tamaño`; un
  archivo reemplazado en la misma ruta no se detecta (igual que antes).
- **Arranque:** `process_age()` se toma al entrar en `run()`, no al inicio de
  `main` (cubrir loader/DPI/mutex por separado sigue pendiente). La bandeja
  nace en `on_ready`: si `on_ready` no llegara (Rune tiene fallback de 1 s),
  no habría bandeja. `primer_frame` sigue siendo el alias legado de
  `on_ready`; la lectura honesta es `primer_frame_real`.
- **Aviso/HUD:** el memo del esquema nativo es por hilo (si `sync_hud` se
  llamara desde otro hilo, se reenviaría una vez por hilo). El refresco de
  tamaño en `poll` ya no relee el área de trabajo del monitor en cada tick;
  se relee en el siguiente cambio de tarjetas, `on_geometry` o `show`.
- **Overlay:** el pico de memoria sigue siendo teórico (no hay sonda de
  working set). Durante un arrastre el back buffer puede reasignarse; tras
  `release` el siguiente `WM_PAINT` vuelve a asignar. Si GDI falla se pinta
  directo (mismos píxeles, posible parpadeo). `run_overlay` no tiene prueba
  automática porque exige ventana real.
- **Preferencias:** la salida pierde lo pendiente si el proceso no pasa por el
  `fast_exit` de Rune (TerminateProcess, cierre forzado, pánico). El gancho
  es único (`OnceLock`): si otro componente registra el suyo antes, este no
  corre. El cierre puede esperar hasta 2 s al disco.
- **Medición:** la tanda valida código y pruebas, no cifras de arranque ni de
  memoria; las estimaciones de los informes siguen marcadas como H.
