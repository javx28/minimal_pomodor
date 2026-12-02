//! Estado de las fases y cuenta regresiva basada en un plazo monotónico.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Study,
    Break,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Study => "Estudio",
            Self::Break => "Descanso",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Study => Self::Break,
            Self::Break => Self::Study,
        }
    }
}

pub struct Timer {
    mode: Mode,
    total: Duration,
    paused_remaining: Duration,
    deadline: Option<Instant>,
}

impl Timer {
    pub fn new(duration: Duration) -> Self {
        Self {
            mode: Mode::Study,
            total: duration,
            paused_remaining: duration,
            deadline: None,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn running(&self) -> bool {
        self.deadline.is_some()
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        self.deadline
            .map_or(self.paused_remaining, |end| end.saturating_duration_since(now))
    }

    pub fn fraction(&self, now: Instant) -> f64 {
        if self.total.is_zero() {
            return 0.0;
        }
        (self.remaining(now).as_secs_f64() / self.total.as_secs_f64()).clamp(0.0, 1.0)
    }

    /// Congela el tiempo al pausar y crea un nuevo plazo al reanudar.
    pub fn toggle(&mut self, now: Instant) {
        if self.running() {
            self.paused_remaining = self.remaining(now);
            self.deadline = None;
        } else {
            self.deadline = Some(now + self.paused_remaining);
        }
    }

    pub fn select(&mut self, mode: Mode, duration: Duration) {
        self.mode = mode;
        self.total = duration;
        self.paused_remaining = duration;
        self.deadline = None;
    }

    pub fn untouched(&self) -> bool {
        !self.running() && self.paused_remaining == self.total
    }

    /// Procesa el vencimiento una sola vez, aunque el bucle GTK se retrase.
    pub fn advance(
        &mut self,
        now: Instant,
        next_duration: Duration,
        auto_start: bool,
    ) -> Option<Mode> {
        if !self.running() || !self.remaining(now).is_zero() {
            return None;
        }
        let finished = self.mode;
        self.select(finished.other(), next_duration);
        if auto_start {
            self.toggle(now);
        }
        Some(finished)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_and_resume_preserve_remaining_time() {
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut timer = Timer::new(second * 10);
        timer.toggle(start);
        timer.toggle(start + second * 3);
        assert_eq!(timer.remaining(start + second * 50), second * 7);
        timer.toggle(start + second * 50);
        assert_eq!(timer.remaining(start + second * 52), second * 5);
        assert_eq!(timer.fraction(start + second * 52), 0.5);
    }

    #[test]
    fn expiration_transitions_once_and_honors_auto_start() {
        let start = Instant::now();
        let study = Duration::from_secs(10);
        let rest = Duration::from_secs(5);
        let mut timer = Timer::new(study);
        timer.toggle(start);
        assert_eq!(timer.advance(start, rest, true), None);
        let transition = start + study + Duration::from_secs(1);
        assert_eq!(timer.advance(transition, rest, true), Some(Mode::Study));
        assert_eq!(timer.mode(), Mode::Break);
        assert_eq!(timer.remaining(transition), rest);
        assert!(timer.running());
        assert_eq!(timer.advance(transition, study, true), None);
        assert_eq!(timer.advance(transition + rest, study, false), Some(Mode::Break));
        assert_eq!(timer.mode(), Mode::Study);
        assert!(!timer.running());
    }

    #[test]
    fn selecting_or_resetting_stops_the_previous_deadline() {
        let now = Instant::now();
        let mut timer = Timer::new(Duration::from_secs(25 * 60));
        timer.toggle(now);
        timer.select(Mode::Break, Duration::from_secs(5 * 60));
        assert!(timer.untouched());
        assert_eq!(timer.fraction(now), 1.0);
        assert_eq!(timer.advance(now + Duration::from_secs(3600), Duration::ZERO, false), None);
    }
}
