# FULL-13 · Aviso flotante (revisión de solo lectura)

Fecha: 2026-12-09. Alcance: `src/toast.rs` y su integración en `src/ui.rs`
(creación de ventana, `on_created`, `show_toast`, sesión, demo y pruebas), más
`docs/swarm/reports/TOAST-GLASS-01.md` como contexto. No se editó código, docs
ni configuración; no se ejecutó `cargo`, ni pruebas, ni la app. Todo lo que
sigue es revisión estática; cada hallazgo lleva archivo:línea, evidencia y tipo
**Comprobado** (hecho del código) o **Sospecha** (depende de comportamiento del
scheduler o de Rune que no se puede demostrar aquí).

## Resumen

| ID | Severidad | Tipo | Título |
|---|---|---|---|
| FULL-13-01 | Alta | Sospecha | El reloj del `poll` se come el tiempo ocioso y puede expirar un aviso recién llegado |
| FULL-13-02 | Media | Comprobado | La raíz del aviso es una zona de arrastre y nada lo re-ancla tras moverlo |
| FULL-13-03 | Media | Sospecha | El desvanecido no se declara como cambio: `poll` devuelve `false` mientras la opacidad baja |
| FULL-13-04 | Baja | Comprobado | `push_message` no limpia las miniaturas retenidas |
| FULL-13-05 | Baja | Comprobado | La etiqueta accesible de la captura está fija en español |
| FULL-13-06 | Baja | Comprobado | El manejador de `Dismiss` no descarta la tarjeta de la pila |
| FULL-13-07 | Baja | Sospecha | El aviso se coloca en el monitor de la ventana en primer plano, no el de la captura |
| FULL-13-08 | Baja | Comprobado | El hover congela también un desvanecido ya iniciado |
| FULL-13-09 | Muy baja | Comprobado | Comentarios desalineados con sus constantes |
| FULL-13-10 | Baja | Comprobado | Huecos de prueba y API pública sin uso |

---

## Hallazgos

### FULL-13-01 · El reloj del `poll` se come el tiempo ocioso

**Tipo:** Sospecha · **Severidad:** Alta

**Evidencia.** `src/toast.rs:1186-1194`:

```rust
let delta = s.last_poll_ms.map_or(0, |last| clock_ms.saturating_sub(last));
...
let changed = s.tick(delta, inside);
```

`last_poll_ms` (toast.rs:248) solo se actualiza dentro de `poll`. `tick`
(toast.rs:661-665) suma el delta entero a `now_ms`. Los plazos se calculan en
`now_ms` al empujar: `now_ms + AUTO_DISMISS_MS` (toast.rs:573-577) y
`now_ms + MESSAGE_DISMISS_MS` (toast.rs:599).

Cuando la pila queda vacía, `poll` oculta la ventana y no programa ningún
`wake_after` (toast.rs:1196-1213): no hay polls durante el ocio. El siguiente
`poll` (el que dispara un nuevo aviso) aplica de golpe todo el hueco ocioso a
`now_ms`, y el plazo de la tarjeta recién creada (calculado con el `now_ms`
viejo) queda ya vencido: empieza a desvanecerse y se retira en el mismo
fotograma. Ejemplo: captura → 5,5 s → desvanecido → pila vacía → 10 min de ocio
→ nueva captura: plazo `now_old + 5500`, delta ≈ 600 000 ms, tarjeta expirada
antes de verse.

Si Rune drenara los updates *después* de llamar a `poll` en el mismo
fotograma, el delta se aplicaría antes del `push` y no se reproduciría; el
código no puede garantizar el orden, así que el reloj no es robusto en ningún
caso.

**Propuesta.** Acotar el delta a la cadencia real del aviso (p. ej.
`delta.min(1_000)`), o reponer `last_poll_ms = None` cuando la pila pasa de
vacía a no vacía (`push`/`push_message`), de modo que el primer poll tras el
ocio valga 0 y `now_ms` no salte. Extraer un paso puro (`advance(clock_ms)`) y
probar el caso «hueco de 10 min + aviso nuevo no expira».

### FULL-13-02 · La raíz es zona de arrastre y el aviso no se re-ancla

**Tipo:** Comprobado · **Severidad:** Media

**Evidencia.** `src/toast.rs:1444`: la raíz de la vista usa `.window_drag()`, así
que toda la ventana (tarjetas y bandas transparentes) es asa de arrastre. Tras
un arrastre no hay re-anclaje: `place` solo se llama al mostrar
(toast.rs:883), al cambiar el tamaño (toast.rs:950-962) o al cambiar de DPI
(toast.rs:916-928); `poll` llama a `refresh_size`, que retorna antes de mover si
el tamaño no cambió (toast.rs:954-958).

**Consecuencia.** Un clic-arrastre accidental mueve el aviso siempre-encima y
lo deja donde se suelte (puede quedar fuera de pantalla) hasta la próxima
captura que lo muestre o un cambio de DPI. La documentación del módulo
(toast.rs:3-20) solo describe anclaje abajo-derecha creciendo hacia arriba; en
los informes TOAST-* no se documenta el arrastre. Los huecos transparentes
también consumen el clic (no atraviesan al escritorio).

**Propuesta.** Quitar `window_drag()` de la raíz del aviso (no tiene controles
que lo necesiten), o re-colocar al terminar el arrastre o en cada `poll`
re-anclando aunque el tamaño no cambie. Si el arrastre es deliberado,
documentarlo y acotarlo.

### FULL-13-03 · El desvanecido no se declara como cambio

**Tipo:** Sospecha · **Severidad:** Media

**Evidencia.** `tick` (toast.rs:661-686) solo pone `changed = true` al
**empezar** un desvanecido o al **retirar** una tarjeta; mientras la opacidad
baja no marca cambio. `poll` devuelve ese `changed` (toast.rs:1214) y la
opacidad se calcula por reloj (toast.rs:479-494). La propia prueba
`a_lone_capture_fades_at_5500_and_is_gone_at_5720` fija el comportamiento
actual: `assert!(!s.tick(FADE_MS / 2, false))` (toast.rs:1834).

Si Rune usa el booleano del `poll` para decidir si redibuja, el desvanecido de
220 ms no se pinta: la tarjeta se dibuja a opacidad 1 al empezar y desaparece al
retirarse. `wake_after(FADE_FRAME_MS)` despierta, pero no hay garantía de
redibujo si no cambia el estado declarado. El comentario de `poll`
(toast.rs:1174-1179) promete lo contrario («Devuelve true si cambió algo que la
vista dibuje»).

**Propuesta.** Devolver `true` mientras haya tarjetas desvaneciéndose
(`changed |= self.has_fading()`), ajustar la prueba y comprobar en un frame
real que la opacidad intermedia se pinta.

### FULL-13-04 · `push_message` no limpia las miniaturas retenidas

**Tipo:** Comprobado · **Severidad:** Baja

**Evidencia.** `push_message` (toast.rs:592-603) hace `self.cards.clear()` sin
`sync_thumbs()`. Los demás caminos sí sincronizan: `push` (toast.rs:582),
`dismiss` (toast.rs:624-633) y `tick` al retirar (toast.rs:681-684). El mapa
`thumbs` (toast.rs:242) conserva imágenes decodificadas de tarjetas que ya no
existen y `thumbnail(id)` (toast.rs:755-757) sigue devolviendo un handle para un
id ausente de la pila.

**Impacto.** Retención de memoria acotada por `MAX_CACHED_THUMBS` (8) hasta la
siguiente operación que sincronice; no hay defecto visual porque la vista itera
`cards`.

**Propuesta.** Llamar a `self.sync_thumbs()` al final de `push_message` y añadir
una prueba `push_message` → `cached_thumbs() == 0` / `thumbnail(id).is_none()`.

### FULL-13-05 · Etiqueta accesible de la captura fija en español

**Tipo:** Comprobado · **Severidad:** Baja

**Evidencia.** `src/toast.rs:1367`: `.label("Captura de pantalla")` está
hardcodeada. La tarjeta de texto usa el mensaje ya localizado
(toast.rs:1394-1395) y la app es bilingüe (ES/EN, `i18n.rs`); en una UI en
inglés el lector de pantalla anuncia español.

**Propuesta.** Añadir una clave `toast.capture_label` a `i18n.rs`, guardar el
idioma activo en `ToastStack` (o pasarlo a la vista desde `ui.rs`) y usarla.

### FULL-13-06 · El manejador de `Dismiss` no descarta la tarjeta

**Tipo:** Comprobado · **Severidad:** Baja

**Evidencia.** `src/ui.rs:1533-1538`: `Action::Dismiss(id)` solo escribe
`self.message`; no retira la tarjeta de la pila (`t.dismiss(id)`). Hoy la vista
mínima no dibuja botones (toast.rs:147-161), así que es código latente, pero si
alguna entrada emite `Dismiss` la tarjeta permanece.

**Propuesta.** Descartarla de la pila (hace falta el `AppHandle` en el
callback) o retirar la variante y su cableado, ya que es histórica.

### FULL-13-07 · Monitor del aviso = monitor del primer plano, no el de la captura

**Tipo:** Sospecha · **Severidad:** Baja

**Evidencia.** `target_display` (toast.rs:1098-1108) resuelve
`platform::active_display()`, que devuelve el monitor de la ventana en primer
plano si existe (`src/platform.rs:508-523`); el puntero solo se consulta cuando
el target es `UnderPointer` (toast.rs:1083-1085). Tras capturar en un monitor
distinto al de la app en primer plano, el aviso puede aparecer en el monitor
equivocado (el tamaño también se calcula con esa área de trabajo,
toast.rs:932-943).

**Propuesta.** Para el aviso, preferir `DisplayTarget::UnderPointer` (el
usuario acaba de apuntar a la zona capturada) o pasar el monitor de la captura;
`resolve_display` ya está probado con ambos casos (toast.rs:2297-2351).

### FULL-13-08 · El hover congela también un desvanecido ya iniciado

**Tipo:** Comprobado · **Severidad:** Baja

**Evidencia.** `tick` (toast.rs:661-665) no avanza `now_ms` con el puntero
encima, así que una tarjeta que ya empezó a desvanecerse queda congelada; `poll`
programa `HOVER_POLL_MS` (toast.rs:1207-1208) y el aviso permanece visible (a
opacidad potencialmente casi 0) mientras el puntero siga encima. Está
documentado para el plazo (toast.rs:54-55), pero no para un desvanecido ya
iniciado.

**Propuesta.** Pausar solo tarjetas con plazo pendiente y dejar terminar el
desvanecido, o documentar que el hover también lo congela.

### FULL-13-09 · Comentarios desalineados con sus constantes

**Tipo:** Comprobado · **Severidad:** Muy baja

**Evidencia.**
- `src/toast.rs:1160` dice que la demo del aviso es `CAPTURADOR_DEMO_TOAST`, pero
  la exclusión de capturas se decide con `CAPTURADOR_DEMO` (toast.rs:1166). El
  comportamiento es coherente con `demo_toast_count`, que también exige
  `CAPTURADOR_DEMO` (`src/ui.rs:3447-3454`); el comentario es el que nombra la
  variable equivocada.
- `src/toast.rs:80-82` describe miniaturas de «320–400 pt de ancho» cuando
  `THUMB_MAX_WIDTH_PT = 360.0` (toast.rs:82): 400 pt es imposible.

**Propuesta.** Corregir ambos comentarios.

### FULL-13-10 · Huecos de prueba y API pública sin uso

**Tipo:** Comprobado · **Severidad:** Baja

**Evidencia.**
- Ninguna prueba llama a `toast::poll`: los tiempos se prueban con `tick`
  directo (toast.rs:1819-1860, 1885-1956), así que FULL-13-01/FULL-13-03 no
  tienen red.
- El camino real `set_window`/`on_created` (ui.rs:3961-3979) no se prueba: sin
  `WindowHandle` solo se cubre la decisión pura `wants_reveal`
  (toast.rs:2074-2080). TOAST-FIX-01 ya lo documenta como límite.
- `visible_height_pt` (toast.rs:425-434) y `window_handle` (toast.rs:838-841) no
  tienen ningún llamador en producción ni en pruebas.

**Propuesta.** Añadir pruebas puras del reloj (ver FULL-13-01) y de
`push_message` (FULL-13-04); retirar o usar la API muerta.

---

## Verificado sin defecto (alcance 13)

- **Vidrio translúcido.** `glass_fill` oscuro alfa 100/255 (39 %) y claro
  120/255 (47 %) (toast.rs:1275-1282); contorno 170/100 en oscuro y 150/130 en
  claro (toast.rs:1292-1304); brillo 26/60 (toast.rs:1307-1309); sombra por
  tarjeta 150/40 (toast.rs:1312-1318). La tarjeta de texto usa 225/232
  (88-91 %, toast.rs:1287-1289): legible sobre cualquier escritorio; el
  contraste de `text` sobre el peor fondo mezclado sigue holgado en ambos
  temas, aunque de «vidrio» le queda poco al aviso de texto. La miniatura es
  opaca y comparte el vidrio de la tarjeta (toast.rs:1336-1344).
- **Pila.** 1 fuera de sesión con reemplazo y plazo reiniciado (toast.rs:546-584);
  en sesión máximo 4 descartando la más antigua (toast.rs:121-122, 579-581).
- **Gap.** `CARD_GAP_PT = 8` incluido en el alto total (toast.rs:410-420) y
  probado también en el layout real (toast.rs:1720-1781).
- **Posición.** Anclaje abajo-derecha con crecimiento hacia arriba y recorte al
  área de trabajo, incluidos orígenes negativos y DPI 175 % (toast.rs:1041-1056,
  2199-2260).
- **Tiempo.** 5,5 s + 220 ms de desvanecido para una suelta; fija en sesión
  (toast.rs:1820-1883). La pausa por hover está probada (toast.rs:1846-1860).
- **Tarjetas de texto.** Exclusivas, siempre efímeras (2,8 s) incluso en sesión,
  y una captura las sustituye (toast.rs:1935-1970).
- **Transparencia.** `transparent: true` en las opciones (toast.rs:1140-1150);
  raíz y contenedor sin relleno/borde y limpieza transparente probadas
  (toast.rs:2598-2653); solo el aviso es transparente entre las ventanas propias
  (ui.rs:4251-4292).
- **Foco.** `no_activate(true)`, `tool_window`, `skip_taskbar` (toast.rs:1161-1167)
  y `set_panel_no_activate` al crear la ventana (toast.rs:811-814). No roba foco
  por opciones; el comportamiento real de foco no es verificable sin HWND.
- **Integración.** `show_toast` empuja y pide la ventana diferida en ese orden
  (ui.rs:1427-1446); `on_created` delega tamaño/posición/visibilidad en
  `set_window` (ui.rs:3961-3979); `toggle_session`/`finish` limpian y emiten un
  solo aviso de texto (ui.rs:1619-1665).

## Límites

No se ejecutó nada (sin cargo, sin tests, sin app): las pruebas existentes no se
re-ejecutaron y las cifras de TOAST-GLASS-01 (798 passed) son suyas, no de este
informe. Lo que depende de Rune (orden de `poll` frente a updates, semántica del
booleano de `poll`, foco y composición reales) queda como Sospecha. Para
reproducir en local sin tocar el perfil real:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\opencode\full-13\LocalAppData"
cargo test --locked toast::
```
