# PANEL-I18N-01 · Panel: i18n de banda/OCR, texto OCR visible, a11y y teclado sin clic

Fecha: 2026-12-09 · Escritor único de `src/panel_view.rs` y `src/panel_activation.rs`.
No se editó `src/i18n.rs`, `src/ui.rs` ni ningún otro archivo de código.

## Cambios

### src/panel_view.rs
- `:237-248` claves i18n como constantes: `panel.printscreen.fix/fix_help/why/policy`, `action.ocr`, `action.ocr_busy`, `action.copy_ocr`, `panel.thumb.select/deselect`, `panel.more`, `panel.ocr.title`, `panel.ocr.clear`.
- `:254-273` `trf_or`: como `tr_or` pero con el marcador `{name}`; si la clave no existe usa el respaldo español y nunca pinta la clave.
- `:490-514` `thumbnail` recibe `lang`; la etiqueta accesible sale de `panel.thumb.select` / `panel.thumb.deselect` con `{name}`.
- `:562-632` nueva `ocr_text_area`: caja de solo lectura con el texto reconocido, texto seleccionable, scroll vertical (`min_h(0.0)`), título, X para descartarlo (`panel-ocr-clear`) y etiqueta de grupo.
- `:858-905` si hay `ocr_text`, el área OCR ocupa la fila de la tira de miniaturas (misma altura de 64, el panel no cambia de tamaño); sin texto, la tira sigue igual.
- `:881-899` el indicador `+N` lleva clave `panel-more` y etiqueta accesible `panel.more` con `{n}`.
- `:964` y `:984` tooltips de OCR y de copiar OCR por constantes (`action.ocr_busy`, `action.ocr`, `action.copy_ocr`).
- `:1038-1040` línea de estado con `role("status")` (Rune la convierte en región viva `polite`).
- `:2152-2328` pruebas nuevas (ver abajo).

### src/panel_activation.rs
- `:22-27` regla 2b documentada: un show pedido por el usuario es intención de teclado y `Visible` reintenta cuando la ventana ya se ve.
- `:98-101` nuevos `ActivationEvent::KeyboardRequested` y `ActivationEvent::Visible`.
- `:126` y `:136` campo `pending_keyboard`; `:158-162` acceso `keyboard_pending()`.
- `:188-206` `KeyboardRequested` arma y recuerda el pedido; `Visible` lo reintenta una vez; `Shown`/`Hidden`/`FocusLost`/`Clicked` lo limpian.
- `:460-525` cinco pruebas nuevas.

## Claves i18n nuevas que debe añadir el worker de src/i18n.rs

| clave | ES | EN |
|---|---|---|
| `action.copy_ocr` | Copiar texto reconocido | Copy recognized text |
| `action.ocr` | Reconocer texto (OCR) | Recognize text (OCR) |
| `action.ocr_busy` | Reconociendo texto… | Recognizing text… |
| `panel.more` | {n} capturas más | {n} more captures |
| `panel.ocr.clear` | Ocultar texto reconocido | Hide recognized text |
| `panel.ocr.title` | Texto reconocido | Recognized text |
| `panel.printscreen.fix` | Arreglar Impr Pant | Fix Print Screen |
| `panel.printscreen.fix_help` | Pide confirmación y cambia solo tu ajuste de Impr Pant; se puede revertir desde Ajustes. | Asks for confirmation and changes only your Print Screen setting; you can revert it from Settings. |
| `panel.printscreen.policy` | Windows lo retiene por una política del equipo. | Windows keeps it because of a machine policy. |
| `panel.printscreen.why` | Por qué | Why |
| `panel.thumb.deselect` | Quitar {name} de la selección | Remove {name} from selection |
| `panel.thumb.select` | Seleccionar {name} | Select {name} |

`{name}` y `{n}` son marcadores de `trf`: ES y EN deben declarar los mismos.
Quedan fuera (no son cadenas de `panel_view.rs`): el estado y el aviso dinámicos de la banda
(`printscreen_status_label` y `printscreen_notice`, generados en `ui.rs`/`printscreen.rs`) siguen en
español con idioma EN; traducirlos exige tocar esos archivos (REV-12 #3).

## Contrato para ui.rs (UI-01): teclado sin clic previo

Hoy `apply_panel` (ui.rs:1826-1831) llama a `run_panel_effect(effect)` sin distinguir el motivo, y
`run_panel_effect` (ui.rs:1748-1798) aplica `Shown` (restaura `WS_EX_NOACTIVATE`) en cada show.
La política nueva ya sabe armar en un show de usuario; falta el cableado:

1. `apply_panel`: calcular la intención antes de consumir el evento y pasarla.
```rust
fn apply_panel(&mut self, event: crate::panel_state::Event) {
    use crate::panel_state::Event;
    self.panel_visibility
        .set_auto_hide(self.preferences.auto_hide_panel);
    let keyboard = match event {
        Event::ShowRequested(reason) | Event::RevealAfterHide(reason) => {
            reason.is_explicit_user()
        }
        Event::TrayClicked | Event::Toggled => true,
        _ => false,
    };
    let effect = self.panel_visibility.apply(event);
    self.run_panel_effect(effect, keyboard);
}
```
2. `run_panel_effect(&mut self, effect, keyboard: bool)`: en la rama `Effect::Show`, después del bloque
   que hace `handle.show()` (ui.rs:1763-1767):
```rust
if keyboard {
    let activation = self
        .panel_activation
        .apply(crate::panel_activation::ActivationEvent::KeyboardRequested);
    // Si el show aún no llegó a la pantalla, Windows no puede enfocar:
    // on_visibility(true) reintenta con `Visible`.
    if self.handle.as_ref().is_some_and(|handle| handle.is_visible()) {
        self.run_panel_activation_effect(activation);
    }
}
```
   Las demás ramas ignoran `keyboard`.
3. En el `WindowSpec` del panel (junto a `on_created`, ui.rs:3383-3412), añadir:
```rust
.on_visibility(|s: &mut State, visible: bool, _tx: &mut Tx| {
    let event = if visible {
        crate::panel_activation::ActivationEvent::Visible
    } else {
        crate::panel_activation::ActivationEvent::Hidden
    };
    let effect = s.panel_activation.apply(event);
    s.run_panel_activation_effect(effect);
})
```

Con esto, abrir el panel desde la bandeja (o un futuro atajo «abrir panel») lo deja con teclado;
aparecer tras una captura o un sync no lo arma (esos motivos no son `is_explicit_user`). El clic
dentro del panel sigue armando por `panel-root.on_any_press` (panel_view.rs).
Prueba sugerida en ui.rs (sin Win32): tras `state.show_panel()`,
`state.panel_activation.keyboard_pending()` es verdadero; tras aplicar `ActivationEvent::Visible`
queda armado.

## Pruebas ejecutadas

- `cargo test --locked panel_view` → **29 ok, 0 fallos** (24 previas + 5 nuevas).
- `cargo test --locked panel_activation` → **22 ok, 0 fallos** (17 previas + 5 nuevas).
- `cargo test --locked` → **782 passed, 0 failed, 3 ignored**.

Nuevas de panel_view: área OCR visible y con scroll, X que la descarta, rol `status` de la línea de
estado, etiqueta del `+N`, etiquetas de miniatura en ES/EN y nombres exactos de las claves pedidas.
Sin release ni instalador; sin registro ni preferencias reales.

## Pendientes

- Añadir las 12 claves a `src/i18n.rs` (otro worker). Mientras falten, `tr_or`/`trf_or` muestran el
  respaldo español también en EN.
- Cablear ui.rs (UI-01) según el contrato. Sin él, `KeyboardRequested`/`Visible` existen y están
  probados, pero nadie los emite.
- Validación manual en la app real con lector de pantalla (área OCR con scroll, X, foco al abrir
  desde bandeja): no es comprobable en suite.
