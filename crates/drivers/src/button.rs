//! Push-button debouncing.

/// Contacts must agree for this long before a change is accepted.
pub const DEBOUNCE_MS: u64 = 20;

/// A debounced edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Pressed,
    Released,
}

/// Debouncer for one button. Feed it raw samples; it reports clean edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Debouncer {
    pressed: bool,
    /// The raw level that differs from `pressed`, and since when.
    candidate_since: Option<u64>,
}

impl Debouncer {
    pub const fn new() -> Debouncer {
        Debouncer {
            pressed: false,
            candidate_since: None,
        }
    }

    /// The debounced state.
    pub const fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Feeds one raw sample (`true` = contact closed) taken at `now_ms`.
    pub fn update(&mut self, raw_pressed: bool, now_ms: u64) -> Option<Edge> {
        if raw_pressed == self.pressed {
            self.candidate_since = None;
            return None;
        }
        let since = *self.candidate_since.get_or_insert(now_ms);
        if now_ms.saturating_sub(since) < DEBOUNCE_MS {
            return None;
        }
        self.pressed = raw_pressed;
        self.candidate_since = None;
        Some(if raw_pressed {
            Edge::Pressed
        } else {
            Edge::Released
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_press_and_release() {
        let mut b = Debouncer::new();
        assert_eq!(b.update(true, 0), None);
        assert_eq!(b.update(true, 19), None);
        assert_eq!(b.update(true, 20), Some(Edge::Pressed));
        assert!(b.is_pressed());
        assert_eq!(b.update(true, 500), None);
        assert_eq!(b.update(false, 600), None);
        assert_eq!(b.update(false, 620), Some(Edge::Released));
    }

    #[test]
    fn bounce_is_filtered() {
        let mut b = Debouncer::new();
        let mut edges = 0;
        for (t, level) in [(0, true), (2, false), (3, true), (5, false), (6, true)] {
            edges += b.update(level, t).is_some() as u32;
        }
        assert_eq!(edges, 0);
        assert_eq!(b.update(true, 26), Some(Edge::Pressed));
    }

    #[test]
    fn short_glitches_are_ignored() {
        let mut b = Debouncer::new();
        for t in 0..100 {
            assert_eq!(b.update(t % 15 == 0, t), None);
        }
        assert!(!b.is_pressed());
    }
}
