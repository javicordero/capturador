# VER-FIX · Correcciones de los hallazgos no bloqueantes de VER-FINAL

**Proyecto:** Capturador (Windows, Rust + Inno Setup 6) · **Fecha:** 2026-12-11
**Repo:** `C:\Users\Usuario\Desktop\capturador`
**Tipo:** corrección de los hallazgos no bloqueantes del informe
`docs/swarm/reports/VER-FINAL.md`. Sin red, sin telemetría, sin
administrador, sin tocar el registro real del usuario, sin simular entrada y
sin compilar ni ejecutar el instalador. Sin commits ni push: el working tree
(local y remoto) se conserva tal cual.

## 1. Hallazgo → cambio aplicado

| # | Hallazgo de VER-FINAL | Cambio aplicado |
|---|---|---|
| 1 | Media · `src/settings_texts.rs:829` · «se aplica solo al arrancar» | `src/settings_texts.rs:829-830`: `detail_es`/`detail_en` ahora dicen que el arranque no toma Impr Pant, que la toma se pide desde Ajustes con confirmación, que sin aprobación se usa el atajo alternativo y que el cambio se restaura desde Ajustes o desde Configuración de Windows. Paridad ES/EN y estilo del catálogo conservados. |
| 2 | Baja · «Reintentar registro» en guía e instalador | `packaging/impr-pant-guia.txt:17`: «pulsa «Reintentar» en Ajustes → Atajos de teclado». `packaging/capturador.iss:344` (antes `:335`): «usa Reintentar en Ajustes → Atajos de teclado». |
| 3 | Baja · `src/printscreen.rs:219-224` · `fallback_advice()` solo ofrecía Ctrl+Alt+X | `src/printscreen.rs:217-229`: el texto indica Ctrl+Alt+C por defecto y Ctrl+Alt+X como reserva si C está ocupado, sin prometer éxito. Prueba `:1908-1917` actualizada para exigir también Ctrl+Alt+C; sigue exigiendo que se nombre la reserva y que no se garantice el resultado. |
| 4 | Baja · `packaging/capturador.iss` · `ChangedAt` en hora local | `packaging/capturador.iss:170-199`: `UnixNow` calcula segundos UNIX UTC. Parte del reloj local y suma el sesgo vigente de Windows (`ActiveTimeBias`, reserva `Bias`, en minutos; UTC = local + sesgo), leído de `HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation`. El resultado sigue siendo `Cardinal` (DWORD) y el comentario documenta el cálculo. |
| 5 | Baja · rutas no legibles del desinstalador silencioso | `packaging/capturador.iss:494` y `:512`: los dos avisos de registro canónico ilegible pasan `NewRecord=True`, así que en silencio queda `Active=0` y `LastChange='unreadable'` como documenta `docs/instalador.md:365` (se elige dejar constancia). No se borra ningún valor del respaldo; el caso de la clave antigua sigue sin escribir en la clave canónica. |
| 6 | Baja · `src/settings.rs:353-354` · «la tarjeta se retiró» | `src/settings.rs:353-354`: el comentario dice que la tarjeta se reintrodujo en Ajustes (Atajo de captura / Impr Pant en Windows) y que `ui.rs` la consume. |
| 7 | Baja · `src/i18n.rs:177,1149` · «Reintentar registro» sin uso | Eliminadas la entrada `action.retry_registration` del catálogo y su aserción de prueba. No quedan referencias en `src/`. |
| 8 | Baja · `docs/fase-1.md:33` · «5 — No iniciada» | `docs/fase-1.md:33`: ahora «5 — En curso (parcial)»: existen configuración, atajos, localización, bandeja y distribución documentada; se dice explícitamente que no está validada, que la release está desfasada y que el instalador no se ha compilado ni probado. |

No se tocó `docs/swarm-status.md` ni ningún otro archivo fuera de los
anteriores.

Nota sobre el punto 4: la ayuda instalada de Inno Setup 6.7.3 no documenta
`DateTimeToUnix`/`DateUtils`; las funciones de fecha disponibles son
`Now`/`DecodeDate`/`DecodeTime`/`GetDateTimeString`. Por eso el equivalente
usado es el sesgo horario del registro de Windows, que `ActiveTimeBias` ya
ajusta al horario de verano.

## 2. Verificaciones

| Comprobación | Resultado |
|---|---|
| `rustfmt --edition 2024` sobre `settings_texts.rs`, `printscreen.rs`, `settings.rs`, `i18n.rs` | Exit 0. |
| `cargo fmt --all -- --check` | Exit 0, sin diferencias. |
| `cargo test --locked` | **885 pruebas: 882 passed, 0 failed, 3 ignored** (`test result: ok. 882 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 2.35s`), exit 0. |
| `cargo check --locked` | Exit 0, sin errores ni avisos. |
| `cargo check --locked --tests` | Exit 0, sin errores ni avisos. |
| Re-grep «Reintentar registro» (fuera de `docs/swarm/` histórico) | 0 coincidencias en `src/`, `packaging/`, `docs/` y `README.md`. |
| Re-grep «se aplica solo al arrancar» | 0 coincidencias fuera de los informes históricos de `docs/swarm/`. |
| Re-grep `action.retry_registration` | 0 coincidencias en `src/`. |
| Re-grep Ctrl+Alt+X en `fallback_advice` | Solo como reserva (`src/printscreen.rs:225`), con Ctrl+Alt+C como defecto (`:224`). |
| Revisión estática del `.iss` | 69 `begin` / 70 `end` (el `end` extra es el `case Month of`, igual que antes); 0 líneas con comillas simples impares; 21 funciones/procedimientos declarados, sin duplicados; BOM UTF-8 conservado en `.iss` y guía. |

## 3. Restos y pendientes

- **Instalador sin compilar:** por regla no se ejecutó ISCC. El cambio de
  `ChangedAt` (UTC) y los dos avisos silenciosos están revisados solo
  estáticamente; falta compilar con Inno Setup 6 y probar la instalación y el
  desinstalador reales.
- **Release desfasada:** sigue pendiente recompilar `target\release` antes de
  empaquetar.
- **Comentario vecino no incluido en el encargo:** `src/settings.rs:878` aún
  dice «el diálogo que la pintaba se retiró de Ajustes». No forma parte de los
  hallazgos asignados, así que no se modificó; conviene revisarlo en otra ronda.
- **Informes históricos:** `docs/swarm/reports/` conserva menciones a los
  textos antiguos («Reintentar registro», «se aplica solo al arrancar») como
  registro de hallazgos pasados; no son documentación viva.
- **Pendientes manuales de VER-FINAL:** matriz M-06, entrega física de Impr
  Pant, AltGr real, política en VM y capturas visuales siguen sin ejecutarse.
