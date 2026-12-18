# COPY-01 — «Estado de Impr Pant» decía la verdad al revés

Único archivo editado: `src/settings_texts.rs`, clave `settings.captures.printscreen_state` (solo `detail_es`/`detail_en`).

- Antes ES: «…significa que aún no se ha leído: el panel no consulta ni escribe ese ajuste.»
- Antes EN: «…it has not been read yet: this panel neither reads nor writes that setting.»
- Después ES: «…significa que aún no se ha leído; la lectura solo sirve para avisarte y no cambia nada por sí sola. Cualquier escritura requiere que confirmes el cambio en «Usar con Impr Pant».»
- Después EN: «…has not been read yet; reading only serves to warn you and changes nothing by itself. Any write requires you to confirm the change under “Use with Print Screen”.»

Hecho verificado: `ui.rs::refresh_printscreen` (`open_settings`, ui.rs:384) llama a `printscreen::state()`/policy → la app sí lee para avisar; la escritura (`use_capturador_for_printscreen`, ui.rs:1398+) solo tras `MessageDialog::warning` + confirmación. El texto nuevo no promete escritura. Label, hint, claves y estructura intactos; ES/EN en paridad.

Otras claves: no hay más textos sobre Impr Pant con esa contradicción. Detectadas fuera de alcance, **no editadas** (decisión del hub):
1. `settings.general.startup_state` (líneas 408-409): «no la lee ni la escribe», pero `runtime_status` llama a `startup::status()`.
2. `settings.status.not_checked` (822-823): «el panel no lo consulta», genérico e impreciso.
3. `src/settings.rs:1113`: «este panel no consulta ni escribe el registro» (archivo de otro propietario).

Pruebas (sin release, instalador, app ni registro): `cargo test --locked settings_texts` 9 OK; `cargo test --locked settings` 72 OK (538 filtradas); `cargo test --locked` 607 OK, 3 ignoradas, 0 fallos; `cargo check --locked` OK. Nota: el archivo está sin rastrear en git (`??`), por eso `git diff` sale vacío.

Pendiente: decidir si se corrigen las tres claves adyacentes (copy, no código).
