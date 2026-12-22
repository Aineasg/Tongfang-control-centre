//! Tells the user which power mode is in force, whoever changed it: a banner
//! in the desktop shell and Noctalia's on-screen popup.

use std::process::Command;

use crate::popup::Popup;

/// How many polls in a row must agree: a write changes the limits before the
/// custom marker is there, and one torn read must not reach the screen.
const SIGHTINGS_BEFORE_SPEAKING: u32 = 3;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum InForce {
    Office,
    Gaming,
    Turbo,
    /// The saved profile's name.
    Custom(String),
    BatterySaver,
    /// A system power profile picked outside this program.
    Picked(&'static str),
}

impl InForce {
    /// (banner title, mode name, Noctalia icon).
    pub(crate) fn words(&self) -> (&'static str, String, &'static str) {
        match self {
            InForce::Office => ("Power mode", "Office".into(), "leaf"),
            InForce::Gaming => ("Power mode", "Balanced".into(), "scale"),
            InForce::Turbo => ("Power mode", "Turbo".into(), "rocket"),
            InForce::Custom(name) => ("Power mode", format!("Custom · {name}"), "adjustments"),
            InForce::BatterySaver => ("Power mode", "Battery saver".into(), "leaf"),
            InForce::Picked(profile) => ("Power profile", (*profile).into(), "gauge"),
        }
    }
}

#[derive(Default)]
pub(crate) struct Announcer {
    popup: Popup,
    settled: Option<InForce>,
    candidate: Option<InForce>,
    sightings: u32,
}

impl Announcer {
    /// What is new and should be said. The first mode seen is only remembered:
    /// nothing changed when the service started.
    pub(crate) fn settle(&mut self, seen: InForce) -> Option<InForce> {
        if self.candidate.as_ref() == Some(&seen) {
            self.sightings = self.sightings.saturating_add(1);
        } else {
            self.candidate = Some(seen.clone());
            self.sightings = 1;
        }
        if self.sightings < SIGHTINGS_BEFORE_SPEAKING || self.settled.as_ref() == Some(&seen) {
            return None;
        }
        let first = self.settled.is_none();
        self.settled = Some(seen.clone());
        (!first).then_some(seen)
    }

    /// Something seen on a poll.
    pub(crate) fn see(&mut self, seen: Option<InForce>) {
        if let Some(mode) = seen.and_then(|mode| self.settle(mode)) {
            self.show(&mode);
        }
    }

    /// Something known for certain, such as a press: said at once.
    pub(crate) fn say(&mut self, mode: InForce) {
        if self.accept(&mode) {
            self.show(&mode);
        }
    }

    /// False when it was already said.
    fn accept(&mut self, mode: &InForce) -> bool {
        self.candidate = None;
        self.sightings = 0;
        let new = self.settled.as_ref() != Some(mode);
        self.settled = Some(mode.clone());
        new
    }

    fn show(&mut self, mode: &InForce) {
        let (title, name, icon) = mode.words();
        self.popup.show(title, &name);
        let osd = Command::new("noctalia").args(["msg", "osd-show", icon, &name]).output();
        // Noctalia not running is normal in other desktops.
        if let Err(error) = osd {
            log::debug!("no Noctalia popup: {error}");
        }
        log::info!("popup shown: {name}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(announcer: &mut Announcer, mode: InForce, times: u32) -> Vec<InForce> {
        (0..times).filter_map(|_| announcer.settle(mode.clone())).collect()
    }

    #[test]
    fn the_first_mode_is_quiet_and_a_change_is_said_once() {
        let mut announcer = Announcer::default();
        assert_eq!(seen(&mut announcer, InForce::Office, 10), []);
        assert_eq!(seen(&mut announcer, InForce::Turbo, 10), [InForce::Turbo]);
        assert_eq!(seen(&mut announcer, InForce::Office, 10), [InForce::Office]);
    }

    #[test]
    fn a_mode_seen_for_a_moment_is_not_said() {
        let mut announcer = Announcer::default();
        seen(&mut announcer, InForce::Office, 10);
        assert_eq!(seen(&mut announcer, InForce::Gaming, SIGHTINGS_BEFORE_SPEAKING - 1), []);
        let custom = InForce::Custom("Quiet".into());
        assert_eq!(seen(&mut announcer, custom.clone(), 10), [custom]);
    }

    #[test]
    fn a_chosen_mode_is_said_at_once_and_not_again_when_polled() {
        let mut announcer = Announcer::default();
        seen(&mut announcer, InForce::Office, 10);
        assert!(announcer.accept(&InForce::Turbo));
        assert!(!announcer.accept(&InForce::Turbo));
        assert_eq!(seen(&mut announcer, InForce::Turbo, 10), []);
        // The write failed: the mode still in force is said again.
        assert_eq!(seen(&mut announcer, InForce::Office, 10), [InForce::Office]);
    }

    #[test]
    fn another_saved_profile_counts_as_a_change() {
        let mut announcer = Announcer::default();
        seen(&mut announcer, InForce::Custom("Quiet".into()), 10);
        let loud = InForce::Custom("Loud".into());
        assert_eq!(seen(&mut announcer, loud.clone(), 10), std::slice::from_ref(&loud));
        assert_eq!(loud.words().1, "Custom · Loud");
    }
}
