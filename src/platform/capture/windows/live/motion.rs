//! Política de muestreo y avance automático, sin efectos Win32.
use super::{Duration, Instant, PointI, RectI};

const DWELL: Duration = Duration::from_millis(350);
const STEP: Duration = Duration::from_millis(180);
const SETTLE: Duration = Duration::from_millis(300);
const IDLE: Duration = Duration::from_millis(150);

/// Al mantener el botón quieto reducimos lecturas de pantalla, no la
/// frecuencia de entrada. Tras la rueda seguimos la animación del navegador.
pub(super) struct Motion {
    fast_until: Instant,
    next_sample: Instant,
    next_step: Option<Instant>,
    armed: bool,
}

impl Motion {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            fast_until: now,
            next_sample: now + IDLE,
            next_step: None,
            armed: false,
        }
    }

    pub(super) fn moved(&mut self, now: Instant) {
        self.fast_until = now + SETTLE;
    }

    pub(super) fn sample_due(&mut self, now: Instant) -> bool {
        if now >= self.fast_until && now < self.next_sample {
            return false;
        }
        self.next_sample = now + IDLE;
        true
    }

    pub(super) fn manual_wheel(&mut self) {
        self.armed = false;
        self.next_step = None;
    }

    /// Solo al entrar desde arriba: ni pulsar en el borde ni girar allí
    /// la rueda activan por sí solos el avance automático.
    pub(super) fn step(&mut self, client: RectI, cursor: Option<PointI>, now: Instant) -> bool {
        let Some(p) = cursor.filter(|p| {
            p.x >= client.left && p.x < client.right && p.y >= client.top && p.y < client.bottom
        }) else {
            self.manual_wheel();
            return false;
        };
        let band = (client.height() / 8).clamp(1, 40);
        if p.y < client.bottom - band {
            self.armed = true;
            self.next_step = None;
            return false;
        }
        if !self.armed || now < *self.next_step.get_or_insert(now + DWELL) {
            return false;
        }
        self.next_step = Some(now + STEP);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_needs_entry_and_dwell_and_manual_input_stops_it() {
        let now = Instant::now();
        let mut motion = Motion::new(now);
        let area = RectI::new(-900, -600, -100, 0);
        let edge = Some(PointI::new(-200, -2));
        let middle = Some(PointI::new(-200, -300));
        assert!(!motion.step(area, edge, now));
        assert!(!motion.step(area, edge, now + DWELL));
        let start = now + DWELL;
        assert!(!motion.step(area, middle, start));
        assert!(!motion.step(area, edge, start));
        let due = start + DWELL;
        assert!(motion.step(area, edge, due));
        assert!(!motion.step(area, edge, due));
        assert!(motion.step(area, edge, due + STEP));
        motion.manual_wheel();
        assert!(!motion.step(area, edge, due + STEP + DWELL));
    }

    #[test]
    fn idle_sampling_backs_off_but_wheel_wakes_the_next_tick() {
        let now = Instant::now();
        let mut motion = Motion::new(now);
        assert!(!motion.sample_due(now + Duration::from_millis(16)));
        assert!(motion.sample_due(now + IDLE));
        motion.moved(now + IDLE);
        assert!(motion.sample_due(now + IDLE + Duration::from_millis(16)));
    }
}
