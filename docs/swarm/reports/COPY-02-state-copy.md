# COPY-02 — Tres textos que negaban lecturas que sí ocurren
Editados: `src/settings_texts.rs` (detalles de 2 claves) y `src/settings.rs` (descripción de `impr-pant-estado`). Claves, etiquetas, pistas y flujo de escritura intactos.
## 1. `settings.general.startup_state` (settings_texts.rs:408-409)
- ES antes: «…el panel no la lee ni la escribe.» → después: «…se lee solo para informar del estado y solo se escribe si activas el inicio con Windows.»
- EN antes: «…the panel neither reads nor writes it.» → después: «…it is only read to report the status, and only written when you enable Start with Windows.»
- Hecho: `ui.rs::runtime_status` (ui.rs:395) llama a `startup::status()` (lectura HKCU\…\Run); escritura solo por acción del usuario (`startup::set_enabled`, ui.rs:2167).
## 2. `settings.status.not_checked` (settings_texts.rs:822-823)
- ES antes: «…el panel no lo consulta.» → después: «La app aún no ha informado de este estado; todavía no se ha consultado.»
- EN antes: «…the panel does not check it.» → después: «The app has not reported this state yet; not checked yet.»
- Genérico y coherente con `settings.captures.printscreen_state` (COPY-01): no afirma que nadie consulte.
## 3. `src/settings.rs:1113` (fila «Estado de Impr Pant»)
- Antes: «Estado que informa la app; este panel no consulta ni escribe el registro.»
- Después: «Estado que informa la app; el registro solo se lee para avisarte y escribir exige confirmación.»
- Hecho: se lee al abrir Ajustes/mostrar panel (`open_settings` ui.rs:383, `refresh_printscreen` ui.rs:1375 → `printscreen::state()`); escritura solo tras confirmación (ui.rs:1398+).
## Pruebas (binario absoluto, PATH sin cargo)
- `cargo test --locked settings_texts`: 9 OK · `cargo test --locked settings`: 72 OK.
- `cargo test --locked`: 615 OK, 3 ignoradas, 0 fallos · `cargo check --locked` y `--features ocr`: OK (solo warnings previos).
- Ninguna prueba fijaba estos textos; paridad, longitudes y cobertura se mantienen.
## No tocado (dudoso, fuera de encargo)
- `settings.rs:954` «este panel no habla con Windows» (inicio): el panel no habla; el anfitrión sí. Defendible, no es uno de los tres casos.
- Comentarios `settings.rs:421-437` y `settings_texts.rs:787` (atajo «no lo calcula por su cuenta»): ciertos para la vista.
