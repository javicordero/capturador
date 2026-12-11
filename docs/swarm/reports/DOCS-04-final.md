# DOCS-04 — cierre documental del bloque TGL/REMOVE/DROP/PS/TXT/CAP/VER

Fecha: 2026-12-09. Solo documentación. Sin tocar código ni `docs/capturas/**`.
No se re-midieron cifras: se transcriben las de VER-01 (tablero y `VER-01-final.md`).

## `docs/swarm-status.md`

- Encabezado: «2026-12-08 (SET/PNL/SIZE/OCR/CAP)» → «2026-12-09 (TGL / REMOVE /
  DROP / PS / TXT / CAP / VER)».
- Decisiones: nueva 6 (`start_on_login` retirado; el literal sobrevive solo como
  clave tolerada en `KNOWN_ROOT_KEYS`, `preferences.rs:214`, y se borra al
  guardar con `RETIRED_START_ON_LOGIN` + `root.retain`; no es campo ni ajuste) y
  nueva 7 (`Control::Choice` abre popup real, ya no cicla).
- Propiedad: `ui.rs` (PS-06/07 + demo CAP-03), `settings_view.rs` (DROP-01 tras
  TGL-01/REMOVE-01), `settings.rs` (DROP-01), `settings_texts.rs` (TXT-01),
  `preferences.rs` (REMOVE-01), `printscreen.rs` (PS-05, fila nueva),
  `docs/capturas/**` (CAP-03), trio de docs (DOCS-04).
- Registro: 9 filas nuevas (PS-05, TXT-01, REMOVE-01, TGL-01, PS-06, PS-07,
  DROP-01, CAP-03, VER-01), todas «cerrado» con su informe.
- Verificación vigente: 648/0/3 y 685/0/4, más `check` y `build` debug OK y
  release/instalador bloqueados. Cifras viejas retiradas (no se repiten).
- Pendiente: nuevas 10 (desplegable solo headless/reposo: falta ratón, teclado,
  clic fuera, apertura hacia arriba), 11 (auto-ocultado con
  `WS_EX_NOACTIVATE`: hipótesis sin verificar, no defecto) y 12 (DWORD 0
  confirmado ≠ la tecla abra Capturador hasta cerrar sesión).

## `docs/pruebas.md`

- Suite vigente y bloque «Puesto al día»: 648/3 y 685/4; el bloque pasa a
  DOCS-04 e incluye una línea de pruebas nuevas por módulo (knob, desplegable,
  migración, avisos de Impr Pant, textos de auto-ocultar).
- Rectificaciones mínimas de frases ya falsas: el paso 1 manual afirmaba que la
  banda de Impr Pant no se dibuja al arrancar (B-1 está corregido) y describía
  el texto antiguo de `Missing`; B-1 decía que la incoherencia de copy seguía
  abierta; el paso 3 ahora aclara que releer el DWORD no prueba la entrega de
  la tecla.

## `docs/plan.md`

- «Estado verificado» a 2026-12-09 y cifras 648/685 (también en la nota de la
  sección histórica).
- Un bullet en Ajustes con TGL-01/REMOVE-01/DROP-01, aclarando que «Iniciar con
  Windows» (`HKCU\...\Run`, `SetStartup`) es **otro** ajuste y sigue vigente.
- Pendientes manuales 9 (desplegable) y 10 (auto-ocultado/foco).

## Afirmaciones suavizadas / no demostradas

- El desplegable queda como «verificado headless y en captura en reposo»; la
  apertura hacia arriba en ventana pequeña se declara **no ejercitada**.
- El auto-ocultado sin foco previo queda como hipótesis, con la causa probable
  (`WS_EX_NOACTIVATE`) explícitamente sin confirmar.
- Ningún documento dice ya que la tecla Impr Pant funcione: solo que el valor
  quedó escrito y releído.

## Verificación ejecutada en este turno

- `findstr` de cifras viejas (616/653) en los tres documentos: 0 resultados.
- Lectura completa de las secciones editadas de `swarm-status.md` y de los
  párrafos tocados en `pruebas.md`/`plan.md`; sin pruebas de código (no aplica).

## Queda

- Nada pendiente en estos tres archivos. La interacción real del desplegable, el
  auto-ocultado y la entrega de Impr Pant siguen siendo pruebas del usuario.