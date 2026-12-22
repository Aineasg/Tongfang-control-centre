//! A mode chosen here that the EC does not report yet.

use std::time::{Duration, Instant};

use crate::notice::InForce;
use crate::sync::ec_watch::Profile;

/// The write takes up to 0.3 s and the limits up to about a second more.
const REPORTED_WITHIN: Duration = Duration::from_secs(3);

pub(crate) struct Awaited {
    pub(crate) mode: InForce,
    pub(crate) since: Instant,
    /// The system profile to go back to if the write fails.
    pub(crate) profile_before: Option<Profile>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    /// What the EC says is still the old mode: not news.
    Waiting,
    Arrived,
    GaveUp,
}

impl Awaited {
    pub(crate) fn progress(&self, seen: Option<&InForce>, now: Instant) -> Progress {
        if seen == Some(&self.mode) {
            Progress::Arrived
        } else if now.duration_since(self.since) >= REPORTED_WITHIN {
            Progress::GaveUp
        } else {
            Progress::Waiting
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_mode_is_ignored_until_the_new_one_arrives_or_time_runs_out() {
        let since = Instant::now();
        let awaited = Awaited { mode: InForce::Turbo, since, profile_before: None };
        let soon = since + Duration::from_millis(500);
        assert_eq!(awaited.progress(Some(&InForce::Gaming), soon), Progress::Waiting);
        assert_eq!(awaited.progress(None, soon), Progress::Waiting);
        assert_eq!(awaited.progress(Some(&InForce::Turbo), soon), Progress::Arrived);
        assert_eq!(awaited.progress(Some(&InForce::Gaming), since + REPORTED_WITHIN), Progress::GaveUp);
    }
}
