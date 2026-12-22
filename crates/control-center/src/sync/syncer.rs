//! One poll: follow the power source, then the EC, then other programs. What
//! was chosen in this program arrives as `News` and does not wait for a poll.

use std::fs::File;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use crate::news::News;
use crate::notice::{Announcer, InForce};
use crate::sync::ac_debounce::AcDebounce;
use crate::sync::awaited::{Awaited, Progress};
use crate::sync::battery_mode::{
    BatteryState, apply_battery_savings, leftover_from_an_earlier_run, restore_battery_savings,
};
use crate::sync::button_fallback::{
    FALLBACK_GRACE, FALLBACK_SUPPRESS, next_in_cycle, profile_label, spawn_pmsf_abort_watcher,
};
use crate::sync::cpu::reassert_cpu_cap;
use crate::sync::ec_watch::{BATTERY_MARKER, EcState, Profile, decide_transition, profile_for, read_state};
use crate::sync::in_force::{custom_profile_in_force, in_force, profile_name};
use crate::sync::profiles_daemon::{current_system_profile, set_profile, spawn_profile_watcher};

/// Coarse on purpose: each pass runs a program and a D-Bus round trip.
const RECONCILE_INTERVAL: Duration = Duration::from_secs(5);
const BATTERY_PROFILE: Profile = ("power-saver", "Battery");
/// Set after battery mode when what was there before is not known.
const DEFAULT_PROFILE: Profile = ("balanced", "Balanced");

/// The EC's mode, when it has one, replaces this on the next polls; with custom
/// limits nothing else would take the machine off power-saver.
fn profile_after_battery(before: Option<&str>) -> Profile {
    before.and_then(profile_label).unwrap_or(DEFAULT_PROFILE)
}

pub(crate) struct Syncer {
    ec_io: File,
    /// While `Some`, the machine is on battery and the EC is not followed.
    battery: Option<BatteryState>,
    /// The system profile from before battery mode.
    profile_before_battery: Option<String>,
    /// While this service holds the mode button, `mode_button` handles presses.
    pub(crate) button_is_ours: bool,
    ac: AcDebounce,
    last_state: Option<EcState>,
    /// Seen once, waiting to be seen again before it is acted on.
    pending: Option<EcState>,
    /// What this service last set; reconciling compares against this.
    last_applied: Option<Profile>,
    last_reconcile: Instant,
    button_presses: mpsc::Receiver<()>,
    /// A button press waiting to see whether the EC reports it itself.
    pending_fallback: Option<Instant>,
    last_real_change: Option<Instant>,
    /// Stops the on-battery profile correction from repeating.
    profile_drift_reported: bool,
    /// Set from a choice until the EC reports it.
    awaited: Option<Awaited>,
    announcer: Announcer,
    /// A profile picked elsewhere, until the EC's mode changes.
    picked: Option<&'static str>,
    /// The mode `picked` was made over.
    picked_over: Option<((u8, u8), Option<String>)>,
}

impl Syncer {
    pub(crate) fn new(ec_io: File, news: Sender<News>) -> Self {
        spawn_profile_watcher(news);
        Self {
            ec_io,
            battery: leftover_from_an_earlier_run(),
            profile_before_battery: None,
            button_is_ours: false,
            ac: AcDebounce::new(Instant::now()),
            last_state: None,
            pending: None,
            last_applied: None,
            last_reconcile: Instant::now(),
            button_presses: spawn_pmsf_abort_watcher(),
            pending_fallback: None,
            last_real_change: None,
            profile_drift_reported: false,
            awaited: None,
            announcer: Announcer::default(),
            picked: None,
            picked_over: None,
        }
    }

    pub(crate) fn tick(&mut self) {
        self.note_button_press();
        let state = read_state(&self.ec_io);
        self.follow_power_source(state);
        if self.battery.is_some() {
            self.hold_battery_mode();
            self.announcer.see(Some(InForce::BatterySaver));
            return;
        }
        let custom = custom_profile_in_force();
        if self.is_still_arriving(state, custom.as_ref()) {
            return;
        }
        self.follow_ec(state, custom.is_some());
        self.run_button_fallback();
        if self.last_reconcile.elapsed() >= RECONCILE_INTERVAL {
            self.reconcile();
        }
        if let Some(state) = state {
            self.announce(state, custom);
        }
    }

    /// Acts at once. On battery neither a choice nor a pick changes anything
    /// here: battery mode holds the profile.
    pub(crate) fn hear(&mut self, news: News) {
        if self.battery.is_some() {
            return;
        }
        match news {
            News::Chosen(mode) => self.follow_choice(mode),
            News::ChoiceFailed => self.undo_choice(),
            News::ProfileChanged => self.reconcile(),
        }
    }

    fn follow_choice(&mut self, mode: InForce) {
        let profile_before = self.last_applied;
        // Custom limits have no profile of their own; the present one stays.
        if let Some((profile, label)) = profile_for(&mode) {
            set_profile(profile, label);
            self.last_applied = Some((profile, label));
        }
        self.pending_fallback = None;
        self.last_real_change = Some(Instant::now());
        self.picked = None;
        self.announcer.say(mode.clone());
        self.awaited = Some(Awaited { mode, since: Instant::now(), profile_before });
    }

    /// The polls then find and announce the mode that is really in force.
    fn undo_choice(&mut self) {
        let Some(awaited) = self.awaited.take() else { return };
        if let Some((profile, label)) = awaited.profile_before {
            set_profile(profile, label);
            self.last_applied = Some((profile, label));
        }
    }

    /// True while the EC still reports the mode from before a choice.
    fn is_still_arriving(&mut self, state: Option<EcState>, custom: Option<&String>) -> bool {
        let Some(awaited) = &self.awaited else { return false };
        let seen = state.and_then(|state| in_force(state.marker, custom.cloned(), None));
        let waited = awaited.since.elapsed().as_millis();
        match awaited.progress(seen.as_ref(), Instant::now()) {
            Progress::Waiting => return true,
            Progress::Arrived => {
                log::info!("power: the EC reports {:?} {waited} ms after it was chosen", awaited.mode);
                // Already acted on.
                self.last_state = state;
                self.pending = state;
            }
            Progress::GaveUp => {
                log::warn!("power: the EC does not report {:?} after {waited} ms", awaited.mode);
                // Forgotten, so that whatever it does report is followed.
                self.last_state = None;
            }
        }
        self.awaited = None;
        false
    }

    fn announce(&mut self, state: EcState, custom: Option<String>) {
        let mode = (state.marker, custom);
        if self.picked_over.as_ref() != Some(&mode) {
            self.picked = None;
        }
        let seen = in_force(state.marker, mode.1.clone(), self.picked);
        self.picked_over = Some(mode);
        self.announcer.see(seen);
    }

    /// Undo battery mode before the service stops.
    pub(crate) fn finish(&mut self) {
        if let Some(state) = self.battery.take() {
            log::info!("power: shutting down while on battery — reverting first");
            restore_battery_savings(&state);
            // So that the next run does not take power-saver for your choice.
            let (profile, label) = profile_after_battery(self.profile_before_battery.as_deref());
            set_profile(profile, label);
        }
    }

    fn note_button_press(&mut self) {
        // Always drained, so presses made on battery do not fire later.
        let mut pressed = false;
        while self.button_presses.try_recv().is_ok() {
            pressed = true;
        }
        // The log line arrives about a second after the EC change it belongs to.
        let handled = self.last_real_change.is_some_and(|at| at.elapsed() < FALLBACK_SUPPRESS);
        if pressed && !handled && !self.button_is_ours && self.pending_fallback.is_none() {
            self.pending_fallback = Some(Instant::now());
        }
    }

    /// Enter battery mode on either sign of battery; leave only when both
    /// agree, because uncapping while unplugged is the failure that matters.
    fn follow_power_source(&mut self, state: Option<EcState>) {
        let marker_says_battery = state.is_some_and(|state| state.marker == BATTERY_MARKER);
        let on_ac = self.ac.update(ec_hal::is_on_ac() && !marker_says_battery, Instant::now());
        if !on_ac && self.battery.is_none() {
            self.profile_before_battery = current_system_profile();
            // The profile first: with cores offline, setting it fails.
            set_profile(BATTERY_PROFILE.0, BATTERY_PROFILE.1);
            self.last_applied = Some(BATTERY_PROFILE);
            self.profile_drift_reported = false;
            self.battery = Some(apply_battery_savings());
        } else if on_ac
            && let Some(saved) = self.battery.take() {
                restore_battery_savings(&saved);
                // After the cores are back, for the same reason.
                let before = self.profile_before_battery.take();
                let (profile, label) = profile_after_battery(before.as_deref());
                set_profile(profile, label);
                self.last_applied = Some((profile, label));
                // What was last seen is stale after battery mode.
                self.last_state = None;
                self.last_reconcile = Instant::now();
            }
    }

    fn hold_battery_mode(&mut self) {
        // The button does nothing on battery.
        self.pending_fallback = None;
        if self.last_reconcile.elapsed() < RECONCILE_INTERVAL {
            return;
        }
        self.last_reconcile = Instant::now();
        if let Some(battery) = &self.battery {
            reassert_cpu_cap(&battery.cpu_freqs);
        }
        let drifted = current_system_profile().as_deref() != Some(BATTERY_PROFILE.0);
        if drifted && !self.profile_drift_reported {
            log::warn!("power: profile drifted off battery power-saver — correcting once");
            set_profile(BATTERY_PROFILE.0, BATTERY_PROFILE.1);
            self.profile_drift_reported = true;
        }
    }

    /// Act on a change only once it has been read twice in a row.
    fn follow_ec(&mut self, state: Option<EcState>, custom: bool) {
        let Some(state) = state else {
            log::warn!("power: could not read EC state this cycle");
            return;
        };
        if self.pending != Some(state) {
            self.pending = Some(state);
            return;
        }
        if self.last_state == Some(state) {
            return;
        }
        // Custom limits can look like a ready mode's; its profile is left alone.
        let transition = decide_transition(self.last_state, state).filter(|_| !custom);
        if let Some((profile, label)) = transition {
            set_profile(profile, label);
            self.last_applied = Some((profile, label));
            self.pending_fallback = None;
            self.last_real_change = Some(Instant::now());
        }
        self.last_state = Some(state);
    }

    /// The EC reported nothing in time, so step to the next profile.
    fn run_button_fallback(&mut self) {
        if !self.pending_fallback.is_some_and(|at| at.elapsed() >= FALLBACK_GRACE) {
            return;
        }
        let (profile, label) = next_in_cycle(self.last_applied);
        set_profile(profile, &format!("{label} (PMSF fallback)"));
        self.last_applied = Some((profile, label));
        self.pending_fallback = None;
    }

    /// A profile picked elsewhere is adopted, never forced back.
    fn reconcile(&mut self) {
        self.last_reconcile = Instant::now();
        let Some((expected, label)) = self.last_applied else { return };
        let Some(actual) = current_system_profile() else { return };
        if actual == expected {
            return;
        }
        match profile_label(&actual) {
            Some(picked) => {
                log::info!("power: adopting \"{actual}\", picked outside this service");
                self.last_applied = Some(picked);
                let name = profile_name(picked.0);
                self.picked = Some(name);
                self.announcer.say(InForce::Picked(name));
            }
            None => {
                log::warn!("power: unknown profile \"{actual}\", restoring {label}");
                set_profile(expected, label);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_battery_mode_never_stays_on_power_saver_by_accident() {
        assert_eq!(profile_after_battery(Some("performance")).0, "performance");
        assert_eq!(profile_after_battery(None).0, "balanced");
    }
}
