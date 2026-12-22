//! Battery mode's PCIe and audio power settings.

/// `/sys/module/pcie_aspm/parameters/policy` reads like
/// `[default] performance powersave powersupersave ` — the bracketed word
/// is the active one.
pub(crate) const ASPM_POLICY_PATH: &str = "/sys/module/pcie_aspm/parameters/policy";

pub(crate) fn current_aspm_policy() -> Option<String> {
    let text = std::fs::read_to_string(ASPM_POLICY_PATH).ok()?;
    text.split_whitespace().find_map(|w| Some(w.strip_prefix('[')?.strip_suffix(']')?.to_string()))
}

/// HD-audio codec idle power-save timeout, in seconds — `0` disables it.
/// Checked live on this hardware: readable/writable once
/// `control-center-hw-perms.service` covers it (root:root 0644 by default).
pub(crate) const AUDIO_POWER_SAVE_PATH: &str = "/sys/module/snd_hda_intel/parameters/power_save";

/// Battery values, and what to restore if the captured "original" already
/// equals one (meaning an earlier run died before restoring). Fallbacks:
/// `default` is a real ASPM policy; 10 is this kernel's
/// `CONFIG_SND_HDA_POWER_SAVE_DEFAULT`, unoverridden by `modprobe.d`.
pub(crate) use app_config::battery::{
    AUTO_ASPM_POLICY as ASPM_BATTERY_VALUE, NORMAL_ASPM_POLICY as ASPM_FALLBACK_VALUE,
};
pub(crate) const AUDIO_BATTERY_VALUE: &str = "1";
pub(crate) const AUDIO_FALLBACK_VALUE: &str = "10";

/// Refuses to record the battery value as if it were the user's.
pub(crate) fn capture_restore_value(current: Option<String>, battery_value: &str, fallback: &str, what: &str) -> String {
    match current {
        Some(v) if v != battery_value => v,
        Some(_) => {
            log::warn!(
                "power: {what} was already at the battery setting ({battery_value}) \
                 before battery mode started — a previous run must have been killed without \
                 restoring, so falling back to {fallback} rather than making it permanent"
            );
            fallback.to_string()
        }
        None => {
            log::warn!("power: could not read {what}, will restore it to {fallback}");
            fallback.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_keeps_a_genuine_pre_battery_value() {
        let got = capture_restore_value(Some("10".into()), AUDIO_BATTERY_VALUE, AUDIO_FALLBACK_VALUE, "audio");
        assert_eq!(got, "10");
    }

    /// Observed for real: the audio timeout was found at 1s while on AC.
    #[test]
    fn capture_refuses_to_record_the_battery_value() {
        let got = capture_restore_value(
            Some(AUDIO_BATTERY_VALUE.into()),
            AUDIO_BATTERY_VALUE,
            AUDIO_FALLBACK_VALUE,
            "audio",
        );
        assert_eq!(got, AUDIO_FALLBACK_VALUE);

        let got = capture_restore_value(
            Some(ASPM_BATTERY_VALUE.into()),
            ASPM_BATTERY_VALUE,
            ASPM_FALLBACK_VALUE,
            "aspm",
        );
        assert_eq!(got, ASPM_FALLBACK_VALUE);
    }

    #[test]
    fn capture_falls_back_when_the_value_is_unreadable() {
        let got = capture_restore_value(None, ASPM_BATTERY_VALUE, ASPM_FALLBACK_VALUE, "aspm");
        assert_eq!(got, ASPM_FALLBACK_VALUE);
    }
}
