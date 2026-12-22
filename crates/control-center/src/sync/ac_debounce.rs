//! Ignores a power source that flickers.

use std::time::{Duration, Instant};

/// A power-source change counts only once it has held this long. On
/// 2026-10-26 a plugged-in charger read as battery every 2-9 s; acting on
/// single reads swapped 60/240 Hz and hot-plugged 22 cores each time, so
/// the panel strobed and the desktop froze.
const AC_SETTLE: Duration = Duration::from_secs(5);

/// Holds the committed AC/battery state until a new raw reading has been
/// stable for `AC_SETTLE`. The first reading commits at once (startup).
pub(crate) struct AcDebounce {
    committed: Option<bool>,
    candidate: bool,
    since: Instant,
}

impl AcDebounce {
    pub(crate) fn new(now: Instant) -> Self {
        Self { committed: None, candidate: true, since: now }
    }

    pub(crate) fn update(&mut self, raw_on_ac: bool, now: Instant) -> bool {
        let Some(committed) = self.committed else {
            self.committed = Some(raw_on_ac);
            self.candidate = raw_on_ac;
            return raw_on_ac;
        };
        if raw_on_ac != self.candidate {
            self.candidate = raw_on_ac;
            self.since = now;
        }
        if self.candidate != committed && now.duration_since(self.since) >= AC_SETTLE {
            self.committed = Some(self.candidate);
            return self.candidate;
        }
        committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_bounces_never_switch_mode() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut d = AcDebounce::new(t0);
        assert!(d.update(true, at(0)), "first reading commits at once");
        // The 10-26 pattern: battery reads 1-4 s apart, never 5 s steady.
        for (ms, raw) in [(1000, false), (2500, true), (3000, false), (7000, true), (8000, false), (12000, true)] {
            assert!(d.update(raw, at(ms)), "bounce at {ms} ms must not leave AC");
        }
        assert!(d.update(true, at(30000)));
    }

    #[test]
    fn a_real_unplug_switches_after_settle() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut d = AcDebounce::new(t0);
        d.update(true, at(0));
        assert!(d.update(false, at(100)));
        assert!(d.update(false, at(5000)), "4.9 s is not settled yet");
        assert!(!d.update(false, at(5100)), "5 s steady on battery switches");
        assert!(!d.update(true, at(6000)), "replug must settle too");
        assert!(d.update(true, at(11000)));
        let mut d = AcDebounce::new(t0);
        assert!(!d.update(false, at(0)), "starting on battery commits at once");
    }
}
