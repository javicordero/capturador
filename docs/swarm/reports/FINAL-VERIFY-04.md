# FINAL-VERIFY-04 · Verificación única del lote de sonido/ajustes

Fecha: 2026-12-10 · Proyecto: C:\Users\Usuario\Desktop\capturador (Rust 2024,
Windows) · Árbol quieto al empezar; único escritor durante la verificación.

Lote verificado: **SND-UI-01** (sonido de captura + X/4,5 s del aviso) y
**SND-SET-01** (preferencias/Ajustes: `capture_sound`, tema Sistema por defecto,
idioma del sistema, reestructura de secciones, foco = selección). Ninguno de los
dos había compilado: esta pasada es su primera compilación y suite.

Resultado global: **VERDE**. Check OK, suite 830/0/3 y build debug OK.

## 1. `cargo check --locked --tests`

Primera pasada: **7 errores**, 0 fallos de aviso relevantes.

| Archivo:línea | Error | Corrección |
|---|---|---|
| `src/panel_theme.rs:205,240` | `E0425`: no existe `accent` en el literal de `dark_palette`/`light_palette` | Se añadió `let accent = rgb8(...)` en cada paleta y el campo pasó a `accent,` (mismo valor) |
| `src/preferences.rs:751` | `unsafe` bajo `#![deny(unsafe_code)]` (`GetUserDefaultUILanguage`) | `#[allow(unsafe_code)]` en `system_ui_language`, junto al comentario SAFETY ya existente |
| `src/sound.rs:266` | `E0502`: `plays` prestado mutable en el closure y leído después | Closure temporal por llamada (`&mut \|\| plays += 1`) en las tres pruebas |
| `src/ui.rs:4312,4318,4324` | `E0502`: mismo patrón en `only_a_successful_capture_requests_the_shutter_sound` | Closures temporales por llamada |

Antes de la suite se corrigieron además dos expectativas desfasadas por el lote,
documentadas en los informes de los workers: `ResetDefaults` ahora espera
`Theme::System` (antes `Dark`) y `DemoChoice::Tema` espera
`Section::General` (la alias `Apariencia` se canoniza).

Segunda pasada: **OK (exit 0)**, 0 errores; solo avisos `dead_code`
preexistentes, **38** en el target de pruebas.

## 2. `cargo test --locked` (suite completa)

Primera pasada: **828 passed, 2 failed, 3 ignored** (exit 101).

- `preferences::tests::explicit_recovery_salvages_unknown_and_repairs_known_fields_without_dropping_unknown`
  — `src/preferences.rs:3524`: `assertion left == right failed`,
  `left: Some(String("system"))`, `right: Some(String("dark"))`. La prueba
  esperaba el tema por defecto antiguo; se actualizó a `"system"`.
- `preferences::tests::system_locale_maps_to_language_with_spanish_primary_only`
  — `src/preferences.rs:2356`: `left: En`, `right: Es` para
  `Language::from_langid(0x0a0a)`. `0x0A0A` no es un LANGID español (sus 10 bits
  bajos son `0x20A`); el LANGID real de es-ES es `0x0C0A`. Se corrigió la
  prueba y el doc de `from_langid`; la implementación no cambió.

Repetición (única): **830 passed, 0 failed, 3 ignored** (833 ejecutadas, exit 0).
Las 3 ignoradas siguen siendo las sondas opt-in `reg01_t7_real_virtual_rect...`,
`memory_probe_4k_dib` y `manual_registry_roundtrip`.

## 3. `cargo build --locked` (debug)

El `.exe` estaba en uso: `capturador` **PID 34840**, ruta
`C:\Users\Usuario\Desktop\capturador\target\debug\capturador.exe` (coincide
con este target). Se cerró solo con `Stop-Process -Id 34840` y se compiló una vez.

- Resultado: **OK (exit 0)**, un intento, 14,93 s; **188 avisos `dead_code`**,
  sin errores.
- `target\debug\capturador.exe`: **81 412 608 bytes**,
  LastWriteTime **2026-12-10 00:24:25**.

Sin release ni instalador. No se tocó el registro real ni las preferencias
reales del usuario.

## 4. Documentación

`docs/swarm-status.md` → sección «Verificación vigente» actualizada con las
cifras reales (830/0/3, check OK, build OK, tamaño y fecha del .exe). Las cifras
anteriores quedaron como historia.

## Archivos tocados por esta verificación

- `src/panel_theme.rs`, `src/preferences.rs`, `src/sound.rs`, `src/ui.rs`
  (solo lo necesario para compilar y corregir las 2 pruebas fallidas)
- `docs/swarm-status.md`
- `docs/swarm/reports/FINAL-VERIFY-04.md` (este informe)

## Bloqueos

Ninguno. Sin release ni instalador (bloqueados por el usuario); las validaciones
en vivo siguen pendientes según el tablero.
