//! Cola de tarjetas: consulta del contenido visible y mutaciones de la pila
//! (empujar capturas o textos, descartar, reiniciar plazo y emitir acciones).
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::toast::model::{CardContent, CopyFeedback};

use super::*;

impl ToastStack {
    /// Número de tarjetas (incluidas las que se están desvaneciendo).
    pub fn count(&self) -> usize {
        self.cards.len()
    }

    /// `true` si no queda ninguna tarjeta.
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Identificadores en orden visible (arriba → abajo).
    pub fn ids(&self) -> Vec<u64> {
        self.cards.iter().map(|card| card.id).collect()
    }

    /// Ruta del PNG de `id`, si la tarjeta sigue viva y es una captura.
    pub fn path(&self, id: u64) -> Option<&Path> {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .and_then(Card::path)
    }

    /// Texto de `id` si es una tarjeta de texto.
    pub fn message_text(&self, id: u64) -> Option<&str> {
        self.cards
            .iter()
            .find(|card| card.id == id)
            .and_then(Card::message)
    }

    /// `true` si `id` es una tarjeta de texto (sin miniatura).
    pub fn is_message(&self, id: u64) -> bool {
        self.message_text(id).is_some()
    }

    /// `true` si `id` está en la pila.
    pub fn contains(&self, id: u64) -> bool {
        self.cards.iter().any(|card| card.id == id)
    }

    /// `true` si el modo sesión está activo.
    pub fn in_session(&self) -> bool {
        self.session
    }

    /// Añade una captura al aviso y devuelve su `id`.
    ///
    /// **En sesión se apila** al final (las anteriores no se mueven) con el
    /// tope de [`MAX_VISIBLE`]: al llegar a él se descarta la más antigua. La
    /// pila se considera en sesión si ya lo estaba o si esta captura llega con
    /// `session`. Las capturas de sesión **no caducan por tiempo**: se quedan
    /// hasta que el tope desaloja la más antigua o se retiran explícitamente.
    ///
    /// **Fuera de sesión no se apila**: la nueva captura reemplaza a la
    /// anterior y reinicia su plazo de [`AUTO_DISMISS_MS`], así que nunca hay
    /// más de una tarjeta suelta.
    ///
    /// Una captura **nunca convive con una tarjeta de texto**: si había un
    /// aviso de sesión, se retira antes de empujar.
    pub fn push(
        &mut self,
        id: u64,
        path: impl Into<PathBuf>,
        _created: SystemTime,
        dimensions: (u32, u32),
        session: bool,
    ) -> u64 {
        self.reset_clock_if_idle();
        // Un aviso de texto es exclusivo: la captura lo sustituye.
        self.cards.retain(Card::is_capture);
        let in_session = self.session || session;
        if !in_session {
            // Fuera de sesión el aviso no acumula: la nueva captura sustituye
            // a la anterior y su plazo vuelve a empezar.
            self.cards.clear();
            self.copy_feedback = None;
        }
        self.cards.push(Card {
            id,
            content: CardContent::Capture {
                path: path.into(),
                dimensions,
            },
            selected: false,
            pending_poll: true,
            deadline_ms: if in_session {
                None
            } else {
                Some(self.now_ms.saturating_add(AUTO_DISMISS_MS))
            },
            fade_started_ms: None,
        });
        if session {
            self.set_session(true);
        }
        // Capacidad: al llegar al tope cae la más antigua. Un solo drenado
        // (no un `remove(0)` por tarjeta); `sync_thumbs` suelta después las
        // miniaturas de las desalojadas.
        let overflow = self.cards.len().saturating_sub(MAX_VISIBLE);
        if overflow > 0 {
            self.cards.drain(..overflow);
        }
        self.sync_thumbs();
        id
    }

    /// Muestra un aviso breve de texto (sin miniatura) y devuelve su id.
    ///
    /// Es **exclusivo**: sustituye la pila actual en vez de apilarse, así que un
    /// aviso de sesión nunca se mezcla con miniaturas. Lleva el mismo plazo
    /// ([`AUTO_DISMISS_MS`]) que cualquier tarjeta efímera: es un vistazo por
    /// naturaleza y no se queda fijo, ni siquiera en sesión.
    pub fn push_message(&mut self, text: impl Into<String>) -> u64 {
        self.reset_clock_if_idle();
        self.message_seq = self.message_seq.wrapping_add(1);
        let id = MESSAGE_ID_BASE.wrapping_add(self.message_seq);
        self.cards.clear();
        self.copy_feedback = None;
        self.cards.push(Card {
            id,
            content: CardContent::Message { text: text.into() },
            selected: false,
            pending_poll: true,
            deadline_ms: Some(self.now_ms.saturating_add(AUTO_DISMISS_MS)),
            fade_started_ms: None,
        });
        id
    }

    /// Activa o desactiva el modo sesión.
    ///
    /// Decide si las capturas se apilan y si se conservan sin caducar: al
    /// entrar en sesión las capturas visibles pierden su plazo; al salir, las
    /// que seguían persistentes reciben un plazo nuevo de [`AUTO_DISMISS_MS`].
    /// Las tarjetas de texto siempre conservan el suyo.
    pub fn set_session(&mut self, session: bool) {
        if self.session == session {
            return;
        }
        self.session = session;
        for card in &mut self.cards {
            if !card.is_capture() {
                continue;
            }
            if session {
                card.deadline_ms = None;
                card.fade_started_ms = None;
            } else if card.deadline_ms.is_none() {
                card.pending_poll = true;
                card.deadline_ms = Some(self.now_ms.saturating_add(AUTO_DISMISS_MS));
            }
        }
    }

    /// Idioma actual de las etiquetas accesibles y ayudas de las tarjetas.
    pub fn language(&self) -> Language {
        self.language
    }

    /// Quita la tarjeta `id`. Devuelve `true` si existía.
    pub fn dismiss(&mut self, id: u64) -> bool {
        let before = self.cards.len();
        self.cards.retain(|card| card.id != id);
        if self.cards.len() != before {
            if self.hovered_card == Some(id) {
                self.hovered_card = None;
            }
            if self
                .copy_feedback
                .is_some_and(|feedback| feedback.target.is_none() || feedback.target == Some(id))
            {
                self.copy_feedback = None;
            }
            self.sync_thumbs();
            true
        } else {
            false
        }
    }

    /// Reinicia el plazo de `id` si es una tarjeta efímera (lo usan las
    /// acciones: usar una tarjeta vuelve a darle [`AUTO_DISMISS_MS`]). Las
    /// capturas de sesión no tienen plazo y siguen sin caducar.
    pub fn restart_timer(&mut self, id: u64) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.id == id) {
            card.fade_started_ms = None;
            card.pending_poll = true;
            if card.deadline_ms.is_some() {
                card.deadline_ms = Some(self.now_ms.saturating_add(AUTO_DISMISS_MS));
            }
        }
    }

    /// Solo tarjetas visibles, en el orden de la pila.
    pub(super) fn selected_ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.cards
            .iter()
            .filter(|card| card.selected)
            .map(|card| card.id)
    }

    pub(super) fn toggle_selection(&mut self, id: u64) {
        let before = self.group_height();
        if let Some(card) = self.cards.iter_mut().find(|c| c.id == id && c.is_capture()) {
            card.selected = !card.selected;
            self.copy_feedback = None;
            self.restart_timer(id);
            if before != self.group_height() {
                self.sync_window();
            }
        }
    }

    /// Clave del texto de confirmación visible en la barra `target` para
    /// `command`, si el acuse de copia sigue activo.
    pub(super) fn confirmation_key(
        &self,
        command: Command,
        target: Option<u64>,
    ) -> Option<&'static str> {
        let feedback = self
            .copy_feedback
            .filter(|feedback| feedback.command == command && feedback.target == target)?;
        Some(match feedback.command {
            Command::Copy => "toast.copied",
            Command::CopyPaths if feedback.count > 1 => "toast.paths_copied",
            Command::CopyPaths => "toast.path_copied",
            _ => return None,
        })
    }

    /// Milisegundos que queda al acuse visual de copia, si está activo.
    pub(super) fn copy_feedback_remaining_ms(&self) -> Option<u64> {
        self.copy_feedback.map(|feedback| feedback.remaining_ms)
    }

    pub(super) fn act(&mut self, command: Command, target: Option<u64>) {
        let ids = match target {
            Some(id) => vec![id],
            None => self.selected_ids().collect(),
        };
        if ids.is_empty() {
            return;
        }
        for &id in &ids {
            self.restart_timer(id);
            if matches!(command, Command::Open | Command::ShowInFolder) {
                self.prepare_open(id);
            }
        }
        let count = ids.len();
        self.copy_feedback = match command {
            Command::Copy | Command::CopyPaths => Some(CopyFeedback {
                command,
                target,
                count,
                remaining_ms: COPY_FEEDBACK_MS,
            }),
            _ => None,
        };
        (self.on_action)(Action { command, ids });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::test_support::*;

    /// Política del borde: al llegar al tope se descarta la más antigua; la
    /// pila llena sigue cabiendo en pantalla y ninguna tarjeta se sale.
    #[test]
    fn the_stack_keeps_the_newest_cards_and_never_leaves_the_screen() {
        let mut s = stack();
        for id in 1..=8 {
            push(&mut s, id, true);
            assert!(s.count() <= MAX_VISIBLE);
        }
        assert_eq!(s.ids(), vec![5, 6, 7, 8], "se descarta la más antigua");
        assert!(
            s.thumbnail(4).is_none(),
            "la tarjeta desalojada suelta su miniatura"
        );
        assert!(s.window_height_pt() > 0.0);
        let mut previous_bottom = 0.0;
        for index in 0..MAX_VISIBLE {
            let (_, y, _, h) = s.card_rect(index).expect("fila visible");
            assert!(y >= previous_bottom, "solape en la fila {index}");
            assert!(
                y + h <= s.window_height_pt(),
                "la fila {index} se sale de la ventana"
            );
            previous_bottom = y + h;
        }
    }

    /// Fuera de sesión no se apila: cada captura suelta reemplaza a la anterior
    /// y reinicia su plazo de 4,5 s desde la última.
    #[test]
    fn loose_captures_replace_the_previous_card_and_restart_the_deadline() {
        let mut s = stack();
        for id in 1..=5 {
            push(&mut s, id, false);
            assert_eq!(s.ids(), vec![id], "una sola tarjeta suelta");
            assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        }
        s.tick(4_000, false);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS - 4_000));
        push(&mut s, 6, false);
        assert_eq!(s.ids(), vec![6], "la nueva sustituye a la anterior");
        assert_eq!(
            s.next_deadline(),
            Some(AUTO_DISMISS_MS),
            "el plazo se reinicia desde la última"
        );
    }

    /// En sesión sí se apila, hasta [`MAX_VISIBLE`] (cae la más antigua), y
    /// las capturas no caducan por tiempo.
    #[test]
    fn session_captures_stack_up_to_max_visible() {
        let mut s = stack();
        for id in 1..=6 {
            push(&mut s, id, true);
        }
        assert!(s.in_session());
        assert_eq!(s.ids(), vec![3, 4, 5, 6]);
        assert_eq!(s.count(), MAX_VISIBLE);
        assert_eq!(s.next_deadline(), None, "ninguna tarjeta caduca por tiempo");
        s.tick(60_000, false);
        assert_eq!(s.ids(), vec![3, 4, 5, 6]);
    }

    /// El aviso de texto es una tarjeta sola, siempre efímera (también en
    /// sesión) y nunca se apila: el siguiente lo sustituye.
    #[test]
    fn message_cards_are_exclusive_and_always_transient_even_in_session() {
        let mut s = stack();
        s.set_session(true);
        let first = s.push_message("Sesión iniciada");
        assert_eq!(s.count(), 1);
        assert_eq!(s.message_text(first), Some("Sesión iniciada"));
        assert!(s.is_message(first));
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        // Pasar a sesión no le quita el plazo a la tarjeta de texto.
        s.set_session(true);
        assert_eq!(s.next_deadline(), Some(AUTO_DISMISS_MS));
        // Otra la sustituye: nunca hay dos.
        let second = s.push_message("Sesión finalizada");
        assert_eq!(s.ids(), vec![second]);
        assert!(!s.contains(first));
        // Se desvanece y se retira sola.
        s.tick(AUTO_DISMISS_MS, false);
        assert!(s.is_fading(second));
        s.tick(FADE_MS, false);
        assert!(s.is_empty());
        assert!(s.in_session(), "la sesión sigue activa sin tarjetas");
    }

    /// Una captura retira el aviso de texto: nunca se mezclan miniaturas y
    /// texto en la misma pila.
    #[test]
    fn a_capture_replaces_a_message_card() {
        let mut s = stack();
        s.set_session(true);
        let message = s.push_message("Sesión iniciada");
        s.push(7, png(7), SystemTime::now(), LANDSCAPE, true);
        assert_eq!(s.ids(), vec![7]);
        assert!(!s.contains(message));
        assert!(!s.is_message(7));
        assert_eq!(
            s.next_deadline(),
            None,
            "la captura de sesión no caduca por tiempo"
        );
    }

    /// La regla de `push`: apila si la pila ya está en sesión o si la captura
    /// entrante es de sesión; si no, deja solo la nueva. En ambos casos la
    /// pila queda en sesión y sus capturas dejan de caducar por tiempo.
    #[test]
    fn push_stacks_when_the_stack_or_the_capture_is_in_session() {
        // Pila en sesión + captura suelta: se apila y ambas se conservan.
        let mut s = stack();
        push(&mut s, 1, true);
        push(&mut s, 2, false);
        assert_eq!(s.ids(), vec![1, 2]);
        assert_eq!(s.next_deadline(), None);

        // Pila suelta + captura de sesión: se apila y ambas se conservan.
        let mut s = stack();
        push(&mut s, 1, false);
        push(&mut s, 2, true);
        assert_eq!(s.ids(), vec![1, 2]);
        assert!(s.in_session());
        assert_eq!(s.next_deadline(), None);

        // Ambas sueltas: reemplazo, nunca dos tarjetas.
        let mut s = stack();
        push(&mut s, 1, false);
        push(&mut s, 2, false);
        assert_eq!(s.ids(), vec![2]);
    }

    /// Una captura deja una tarjeta; N de sesión dejan una pila de N de arriba
    /// a abajo, con tope [`MAX_VISIBLE`] que descarta la más antigua.
    #[test]
    fn one_capture_is_one_card_and_n_captures_stack_top_to_bottom() {
        let mut s = stack();
        push(&mut s, 1, false);
        assert_eq!(s.ids(), vec![1]);
        assert_eq!(s.window_height_pt(), s.card_size_pt(0).unwrap().1);

        for id in 2..=6 {
            push(&mut s, id, true);
        }
        assert_eq!(s.ids(), vec![3, 4, 5, 6], "máximo 4: cae la más antigua");
        assert_eq!(s.count(), MAX_VISIBLE);
        let positions = s.card_positions();
        assert_eq!(positions.len(), MAX_VISIBLE);
        for pair in positions.windows(2) {
            assert!(
                pair[1].1 > pair[0].1,
                "las tarjetas se apilan de arriba abajo"
            );
        }
    }

    /// El acuse visual de copiar nombra la acción y usa plural para un lote;
    /// cambiar la selección o lanzar otra acción lo retira.
    #[test]
    fn copy_actions_confirm_with_a_plural_label_for_a_group() {
        let mut s = stack();
        for id in 1..=2 {
            push(&mut s, id, true);
        }
        s.act(Command::CopyPaths, Some(1));
        assert_eq!(
            s.confirmation_key(Command::CopyPaths, Some(1)),
            Some("toast.path_copied")
        );
        assert_eq!(s.confirmation_key(Command::CopyPaths, Some(2)), None);
        assert_eq!(s.confirmation_key(Command::Copy, Some(1)), None);

        s.toggle_selection(1);
        assert_eq!(
            s.confirmation_key(Command::CopyPaths, Some(1)),
            None,
            "cambiar la selección retira el acuse"
        );
        s.toggle_selection(2);
        s.act(Command::CopyPaths, None);
        assert_eq!(
            s.confirmation_key(Command::CopyPaths, None),
            Some("toast.paths_copied")
        );
        assert_eq!(s.confirmation_key(Command::CopyPaths, Some(1)), None);

        s.act(Command::Save, Some(1));
        assert_eq!(
            s.confirmation_key(Command::CopyPaths, None),
            None,
            "otra acción retira el acuse"
        );
        s.act(Command::Copy, Some(2));
        assert_eq!(
            s.confirmation_key(Command::Copy, Some(2)),
            Some("toast.copied")
        );
    }

    /// El idioma es consultable: la sincronización del panel lo compara antes
    /// de volver a actualizar la vista del aviso.
    #[test]
    fn the_language_is_readable_after_setting_it() {
        let mut s = stack();
        let initial = s.language();
        s.set_language(Language::En);
        assert_eq!(s.language(), Language::En);
        s.set_language(initial);
        assert_eq!(s.language(), initial);
    }
}
