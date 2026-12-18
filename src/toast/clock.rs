//! Tiempos y animación: reloj simulado, plazos por tarjeta, desvanecido y el
//! hook `poll` que lo avanza con el reloj real de Rune.
use std::time::Duration;

use rune::Tx;

use super::*;

impl ToastStack {
    /// Opacidad actual de `id` en `0.0..=1.0`. Durante el desvanecido baja
    /// linealmente desde 1 hasta 0 en [`FADE_MS`].
    pub fn opacity(&self, id: u64) -> f32 {
        let Some(card) = self.cards.iter().find(|card| card.id == id) else {
            return 0.0;
        };
        match card.fade_started_ms {
            Some(start) => {
                let elapsed = self.now_ms.saturating_sub(start);
                if elapsed >= FADE_MS {
                    0.0
                } else {
                    1.0 - elapsed as f32 / FADE_MS as f32
                }
            }
            None => 1.0,
        }
    }

    /// `true` si la tarjeta ya empezó a desvanecerse.
    pub fn is_fading(&self, id: u64) -> bool {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .is_some_and(|card| card.fade_started_ms.is_some())
    }

    /// Milisegundos hasta el próximo cambio automático (empezar a desvanecer
    /// o retirar). `None` con la pila vacía o solo con capturas de sesión
    /// persistentes. Nunca devuelve 0.
    pub fn next_deadline(&self) -> Option<u64> {
        self.cards
            .iter()
            .filter_map(|card| match card.fade_started_ms {
                Some(start) => Some(start.saturating_add(FADE_MS).saturating_sub(self.now_ms)),
                None => card
                    .deadline_ms
                    .map(|deadline| deadline.saturating_sub(self.now_ms)),
            })
            .map(|remaining| remaining.max(1))
            .min()
    }

    fn has_fading(&self) -> bool {
        self.cards.iter().any(|card| card.fade_started_ms.is_some())
    }

    /// Olvida la base del reloj de [`poll`] cuando no queda ninguna alarma
    /// pendiente: sin `wake_after` no habrá polls que sigan el tiempo, así que
    /// el hueco de ocio no debe aplicarse de golpe al plazo de una tarjeta
    /// nueva (su plazo se calcula con `now_ms`, que quedaría viejo).
    pub(super) fn reset_clock_if_idle(&mut self) {
        if self.cards.is_empty() {
            self.last_poll_ms = None;
        }
    }

    /// Avanza el reloj `delta_ms` (nada si el plazo está en pausa) y resuelve
    /// desvanecidos y retiradas. Devuelve `true` si cambió algo que la vista
    /// dibuje.
    ///
    /// `paused` cubre el puntero encima del aviso **y** un arrastre en curso:
    /// el tiempo restante se conserva y se reanuda exacto al soltar, porque
    /// cada `poll` actualiza su base aunque el delta no se aplique.
    pub fn tick(&mut self, delta_ms: u64, paused: bool) -> bool {
        let mut changed = false;
        // El acuse de copia caduca con el reloj real aunque el puntero siga
        // encima del aviso (la pausa por hover conserva los plazos de tarjeta).
        if delta_ms > 0
            && let Some(feedback) = &mut self.copy_feedback
        {
            feedback.remaining_ms = feedback.remaining_ms.saturating_sub(delta_ms);
            if feedback.remaining_ms == 0 {
                self.copy_feedback = None;
                changed = true;
            }
        }
        let advanced = !paused && !self.capture_paused && delta_ms > 0;
        if advanced {
            self.now_ms = self.now_ms.saturating_add(delta_ms);
        }
        for card in &mut self.cards {
            card.pending_poll = false;
            if card.fade_started_ms.is_none()
                && card
                    .deadline_ms
                    .is_some_and(|deadline| self.now_ms >= deadline)
            {
                card.fade_started_ms = card.deadline_ms;
                changed = true;
            }
        }
        let before = self.cards.len();
        self.cards.retain(|card| match card.fade_started_ms {
            Some(start) => self.now_ms < start.saturating_add(FADE_MS),
            None => true,
        });
        if self.cards.len() != before {
            self.sync_thumbs();
            changed = true;
        }
        // Mientras el desvanecido avanza, la opacidad cambia en cada fotograma:
        // hay que declararlo para que Rune vuelva a pintar. `wake_after` solo
        // despierta; un `poll` que devuelve `false` no redibuja.
        changed |= advanced && self.has_fading();
        changed
    }

    /// Reloj simulado actual, en milisegundos.
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }
}
/// Hook `poll` de Rune: avanza con el reloj real (segundos desde el arranque),
/// consulta el puntero, programa el próximo `wake_after` y esconde la ventana
/// cuando la pila queda vacía.
///
/// Con el puntero encima se despierta cada [`HOVER_POLL_MS`] para detectar la
/// salida; durante el desvanecido, cada [`FADE_FRAME_MS`]; el resto del tiempo,
/// solo al vencer el plazo. Sin tarjetas no hay ninguna alarma pendiente.
pub fn poll(s: &mut ToastStack, seconds: f64, tx: &mut Tx) -> bool {
    let clock_ms = if seconds.is_finite() && seconds > 0.0 {
        (seconds * 1000.0) as u64
    } else {
        0
    };

    // Sin tarjetas no hay plazo que seguir ni geometría que consultar: ni
    // puntero, ni monitores, ni ventana. La base del reloj se olvida para que
    // el ocio no se aplique de golpe al próximo aviso (FULL-13-01).
    if s.cards.is_empty() {
        if s.is_window_visible() || s.wants_show() {
            s.hide_window();
        }
        s.last_poll_ms = None;
        return false;
    }

    let delta = s
        .last_poll_ms
        .map_or(0, |last| clock_ms.saturating_sub(last));
    if s.last_poll_ms.is_none_or(|last| clock_ms > last) {
        s.last_poll_ms = Some(clock_ms);
    }

    let inside = s.hovered || s.pointer_inside();
    let paused = inside || s.dragging || s.capture_paused;
    let cards_before = s.cards.len();
    // Rune puede dormir entre dos altas. Solo las tarjetas que ya estaban
    // en el poll anterior consumen ese intervalo.
    if !paused && delta > 0 {
        for card in &mut s.cards {
            if card.pending_poll {
                if let Some(deadline) = &mut card.deadline_ms {
                    *deadline = deadline.saturating_add(delta);
                }
            }
        }
    }
    let changed = s.tick(delta, paused);

    if s.cards.is_empty() {
        s.hide_window();
        // Sin tarjetas no queda alarma: no habrá polls que sigan el reloj, y
        // el ocio hasta el próximo aviso no debe aplicarse de golpe.
        s.last_poll_ms = None;
        return changed;
    }

    // La pila solo cambia de tamaño al retirarse una tarjeta: la opacidad del
    // desvanecido y la pausa por hover no lo mueven. Reajustar en cada poll
    // costaba enumerar monitores y consultar ventana activa y cursor ~14 veces
    // por desvanecido (60 Hz) sin que cambiara nada. Un cambio de DPI o de
    // monitor llega por `on_geometry`/`show`, que sí reajustan.
    if s.window_visible && s.cards.len() != cards_before {
        s.sync_window();
    }

    if s.capture_paused {
        // Mientras la captura congela el aviso no hay alarma que seguir:
        // reanudar reinicia la base del reloj y no se pierde el hueco oculto.
    } else if inside {
        tx.wake_after(Duration::from_millis(HOVER_POLL_MS));
    } else if s.has_fading() {
        tx.wake_after(Duration::from_millis(FADE_FRAME_MS));
    } else if let Some(remaining) = match (s.next_deadline(), s.copy_feedback_remaining_ms()) {
        (Some(card), Some(feedback)) => Some(card.min(feedback)),
        (card, feedback) => card.or(feedback),
    } {
        tx.wake_after(Duration::from_millis(remaining));
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    #[test]
    fn a_lone_capture_fades_at_4500_and_is_gone_at_4720() {
        let mut s = stack();
        push(&mut s, 1, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));

        assert!(!s.tick(AUTO_DISMISS_MS - 1, false));
        assert_eq!(s.count(), 1);
        assert!(!s.is_fading(1));
        assert_eq!(s.opacity(1), 1.0);

        assert!(s.tick(1, false), "a 4500 empieza el desvanecido");
        assert!(s.is_fading(1));
        assert!((s.opacity(1) - 1.0).abs() < 1e-6);

        assert!(
            s.tick(FADE_MS / 2, false),
            "el desvanecido se declara como cambio para que se repinte"
        );
        assert!((s.opacity(1) - 0.5).abs() < 0.01, "{}", s.opacity(1));

        assert!(s.tick(FADE_MS / 2 - 1, false), "sigue desvaneciéndose");
        assert_eq!(s.count(), 1, "a 4719 aún está");
        assert!(s.tick(1, false), "a 4720 se retira");
        assert_eq!(s.count(), 0);
        assert!(s.is_empty());
        assert_eq!(s.window_height_pt(), 0.0);
    }

    /// Poll con la pila vacía: no toca el reloj, no guarda base y no pide
    /// geometría (la consulta del puntero quedó después del caso vacío).
    #[test]
    fn an_empty_stack_poll_does_nothing_and_keeps_no_clock_base() {
        let mut s = stack();
        let mut tx = Tx::default();
        assert!(!poll(&mut s, 10.0, &mut tx));
        assert_eq!(s.now_ms(), 0);
        assert_eq!(s.last_poll_ms, None);
        // Un aviso inmediatamente después conserva su plazo entero.
        push(&mut s, 1, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    /// FULL-13-01: tras un ocio largo sin alarmas pendientes (pila vacía) el
    /// poll no vuelca todo el hueco en el reloj; un aviso nuevo conserva sus
    /// 4,5 s y el reloj sigue avanzando con el poll siguiente.
    #[test]
    fn a_push_after_a_long_idle_gap_keeps_its_full_deadline() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        assert!(
            !poll(&mut s, 1.0, &mut tx),
            "el primer poll solo fija la base"
        );
        assert!(
            poll(&mut s, 8.0, &mut tx),
            "a los 7 s la tarjeta ya se desvaneció y se retiró"
        );
        assert!(s.is_empty());

        // La pila vacía no programa ningún `wake_after`: pasan 10 minutos sin
        // polls y el siguiente llega justo después de empujar un aviso nuevo.
        push(&mut s, 2, false);
        poll(&mut s, 601.0, &mut tx);
        assert!(
            s.contains(2),
            "el aviso nuevo no puede expirar por el ocio anterior"
        );
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "conserva sus 4,5 s enteros"
        );

        poll(&mut s, 601.5, &mut tx);
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS - 500),
            "el reloj vuelve a avanzar con el poll siguiente"
        );
    }

    /// FULL-13-01 (segunda pata): descartar la última tarjeta no programa un
    /// poll inmediato, así que `last_poll_ms` sigue apuntando al pasado. Si un
    /// aviso nuevo llega antes del siguiente poll, esa base vieja no puede
    /// aplicarse de golpe a su plazo.
    #[test]
    fn a_push_after_dismissing_the_last_card_does_not_inherit_the_old_clock() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        assert!(!poll(&mut s, 1.0, &mut tx), "el primer poll fija la base");
        assert!(s.dismiss(1));
        // Sin poll entre el descarte y la captura: la base aún es 1 s.
        push(&mut s, 2, false);
        poll(&mut s, 601.0, &mut tx);
        assert_eq!(s.now_ms(), 0, "el ocio no se aplica al reloj simulado");
        assert!(
            s.contains(2),
            "el aviso nuevo no puede expirar por el reloj viejo"
        );
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
    }

    #[test]
    fn new_session_capture_stays_without_a_deadline() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, true);
        poll(&mut s, 1.0, &mut tx);
        push(&mut s, 2, true);
        poll(&mut s, 2.0, &mut tx);
        poll(&mut s, 5.75, &mut tx);
        poll(&mut s, 600.0, &mut tx);
        assert_eq!(s.ids(), [1, 2]);
        assert_eq!(s.next_deadline(), None);
        assert!((1..=2).all(|id| !s.is_fading(id) && s.opacity(id) == 1.0));
    }

    /// FULL-13-03: cada poll que avanza el desvanecido declara cambio para que
    /// Rune repinte la opacidad intermedia (el `wake_after` solo despierta).
    #[test]
    fn every_fade_frame_reports_a_change() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        poll(&mut s, 1.0, &mut tx);
        assert!(poll(&mut s, 5.5, &mut tx), "a 4,5 s empieza el desvanecido");
        assert!(
            poll(&mut s, 5.516, &mut tx),
            "16 ms después la opacidad bajó y hay que repintar"
        );
        assert!((s.opacity(1) - (1.0 - 16.0 / FADE_MS as f32)).abs() < 0.01);
    }

    #[test]
    fn hovering_pauses_the_clock_and_resumes_the_remaining_time() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(3_000, false);
        assert_eq!(s.next_deadline(), Some(1_500));

        s.tick(60_000, true);
        assert_eq!(s.now_ms(), 3_000, "con el puntero encima no avanza");
        assert_eq!(s.next_deadline(), Some(1_500));

        s.tick(1_499, false);
        assert!(!s.is_fading(1));
        s.tick(1, false);
        assert!(s.is_fading(1), "reanuda el restante exacto");
    }

    #[test]
    fn an_action_restarts_the_timer_of_its_card() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(4_400, false);
        assert_eq!(s.next_deadline(), Some(100));
        s.act(Command::Copy, Some(1));
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        assert!(!s.is_fading(1));
    }

    /// El acuse de copia caduca con el reloj real aunque el puntero siga
    /// encima del aviso, sin tocar el plazo de la tarjeta.
    #[test]
    fn copy_confirmation_expires_while_the_pointer_pauses_the_card_clock() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.act(Command::Copy, Some(1));
        assert_eq!(
            s.confirmation_key(Command::Copy, Some(1)),
            Some("toast.copied")
        );
        assert!(!s.tick(COPY_FEEDBACK_MS - 1, true));
        assert!(s.confirmation_key(Command::Copy, Some(1)).is_some());
        assert!(s.tick(1, true), "caducar el acuse pide repintar");
        assert_eq!(s.confirmation_key(Command::Copy, Some(1)), None);
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "no altera los plazos de las tarjetas"
        );
    }

    /// Usar una tarjeta de sesión no le añade un plazo: sigue siendo persistente.
    #[test]
    fn an_action_keeps_a_session_card_persistent() {
        let mut s = stack();
        push(&mut s, 1, true);
        s.tick(4_400, false);
        assert_eq!(s.next_deadline(), None);
        s.act(Command::Copy, Some(1));
        assert_eq!(s.next_deadline(), None);
        s.tick(60_000, false);
        assert!(s.contains(1));
        assert!(!s.is_fading(1));
    }

    /// En sesión las capturas no caducan por tiempo: siguen visibles tras 4,5 s
    /// y tras un intervalo largo, sin desvanecerse.
    #[test]
    fn session_cards_stay_visible_without_expiring() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        assert_eq!(s.next_deadline(), None);

        assert!(!s.tick(AUTO_DISMISS_MS - 1, false));
        assert_eq!(s.count(), 3, "ninguna se ha ido");
        assert!((1..=3).all(|id| !s.is_fading(id)));

        assert!(!s.tick(AUTO_DISMISS_MS, false));
        assert!(!s.tick(60_000, false));
        assert_eq!(s.ids(), [1, 2, 3]);
        assert!((1..=3).all(|id| !s.is_fading(id) && s.opacity(id) == 1.0));
    }

    /// El tope de la pila es lo único que retira capturas de sesión: al superar
    /// `MAX_VISIBLE` desaparece la más antigua, y las demás siguen sin plazo.
    #[test]
    fn session_cards_only_disappear_when_evicted_at_the_cap() {
        let mut s = stack();
        for id in 1..=MAX_VISIBLE as u64 {
            push(&mut s, id, true);
        }
        s.tick(60_000, false);
        assert_eq!(s.count(), MAX_VISIBLE);
        assert_eq!(s.next_deadline(), None);

        push(&mut s, MAX_VISIBLE as u64 + 1, true);
        assert_eq!(s.count(), MAX_VISIBLE);
        assert!(!s.contains(1), "desaparece la más antigua");
        assert!(s.contains(MAX_VISIBLE as u64 + 1));
        assert_eq!(s.next_deadline(), None);
    }

    /// Pasar a sesión fija las capturas visibles: pierden el plazo y dejan de
    /// desvanecerse. Al salir de sesión recuperan un plazo nuevo.
    #[test]
    fn switching_session_clears_and_restores_the_capture_deadline() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.tick(1_000, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 1_000));
        s.set_session(true);
        assert_eq!(s.next_deadline(), None);
        s.tick(60_000, false);
        assert!(s.contains(1));
        assert!(!s.is_fading(1));

        s.set_session(false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        s.tick(AUTO_DISMISS_MS, false);
        assert!(s.is_fading(1));
    }

    /// Iniciar una captura oculta el aviso y congela el reloj sin consumir el
    /// plazo: al reanudar reaparece con el tiempo restante exacto, también si
    /// entre medias no hubo polls porque la ventana estaba oculta.
    #[test]
    fn capture_pause_hides_freezes_and_resumes_the_remaining_time() {
        let mut s = stack();
        push(&mut s, 1, false);
        s.show();
        assert!(s.wants_show());
        s.tick(3_000, false);
        assert_eq!(s.next_deadline(), Some(1_500));

        assert!(s.set_capture_paused(true));
        assert!(s.is_capture_paused());
        assert!(
            !s.wants_show(),
            "el aviso oculto no conserva intención de mostrarse"
        );
        assert!(
            !s.tick(60_000, false),
            "el aviso congelado ignora el reloj real aunque el poll no venga pausado"
        );
        assert_eq!(s.now_ms(), 3_000);
        assert_eq!(s.next_deadline(), Some(1_500));
        assert!(s.contains(1));
        assert!(!s.is_fading(1));
        assert!(!s.set_capture_paused(true), "la pausa es idempotente");

        let mut tx = Tx::default();
        poll(&mut s, 1.0, &mut tx);
        poll(&mut s, 10.0, &mut tx);
        assert_eq!(s.now_ms(), 3_000, "el hueco oculto no avanza el reloj");

        assert!(s.set_capture_paused(false));
        assert!(!s.is_capture_paused());
        assert!(s.wants_show());
        assert!(!s.set_capture_paused(false), "reanudar es idempotente");
        // Primer poll tras reanudar: solo fija la base, no cobra el hueco oculto.
        poll(&mut s, 20.0, &mut tx);
        assert_eq!(s.now_ms(), 3_000);
        assert_eq!(s.next_deadline(), Some(1_500));
        poll(&mut s, 20.5, &mut tx);
        assert_eq!(s.now_ms(), 3_500);
        assert_eq!(s.next_deadline(), Some(1_000));
        assert!(
            poll(&mut s, 21.5, &mut tx),
            "a los 1,5 s restantes empieza el desvanecido"
        );
        assert!(s.is_fading(1));
    }

    /// En sesión la pausa por captura también oculta y conserva las tarjetas,
    /// que siguen sin plazo al reanudar.
    #[test]
    fn capture_pause_keeps_session_cards_and_their_visibility_intent() {
        let mut s = stack();
        for id in 1..=3 {
            push(&mut s, id, true);
        }
        s.show();
        assert!(s.wants_show());
        s.set_capture_paused(true);
        assert!(!s.wants_show());
        s.tick(60_000, false);
        s.set_capture_paused(false);
        assert!(s.wants_show());
        assert_eq!(s.ids(), [1, 2, 3]);
        assert_eq!(s.next_deadline(), None);
        assert!((1..=3).all(|id| !s.is_fading(id)));
    }

    /// El plazo se pausa mientras dura el arrastre y se reanuda con el tiempo
    /// restante exacto: el hueco de la pausa no se vuelca de golpe al reloj.
    #[test]
    fn a_drag_pauses_the_clock_and_resumes_without_a_catch_up() {
        let mut s = stack();
        let mut tx = Tx::default();
        push(&mut s, 1, false);
        poll(&mut s, 1.0, &mut tx);
        s.dragging = true;
        poll(&mut s, 5.0, &mut tx);
        assert_eq!(s.now_ms(), 0, "durante el arrastre el reloj no avanza");
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        s.dragging = false;
        poll(&mut s, 5.1, &mut tx);
        assert_eq!(s.now_ms(), 100, "solo el delta desde el último poll");
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 100));
    }
}
