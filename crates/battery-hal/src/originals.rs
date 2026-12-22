//! What to remember as "before". On battery the unplug service (`control-center daemon`)
//! has already set its own values; saving those would have Restore write them
//! back after AC returns, so the normal value is saved instead.

use app_config::battery::{
    AUTO_ASPM_POLICY, AUTO_MAX_FREQ_KHZ, AUTO_PREFERENCE, NORMAL_ASPM_POLICY, NORMAL_PREFERENCE,
};

pub(crate) fn frequency_to_restore(now: String, hardware: Option<String>, unplugged: bool) -> String {
    if unplugged && now == AUTO_MAX_FREQ_KHZ.to_string() {
        return hardware.unwrap_or(now);
    }
    now
}

pub(crate) fn aspm_to_restore(now: String, unplugged: bool) -> String {
    if unplugged && now == AUTO_ASPM_POLICY {
        return NORMAL_ASPM_POLICY.to_string();
    }
    now
}

pub(crate) fn preference_to_restore(now: String, unplugged: bool) -> String {
    if unplugged && now == AUTO_PREFERENCE {
        return NORMAL_PREFERENCE.to_string();
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unplug_services_values_are_not_saved_on_battery() {
        let hardware = Some("5800000".to_string());
        assert_eq!(frequency_to_restore("2100000".into(), hardware, true), "5800000");
        assert_eq!(aspm_to_restore("powersave".into(), true), "default");
        assert_eq!(preference_to_restore("power".into(), true), "balance_performance");
    }

    #[test]
    fn on_mains_the_current_value_is_the_users_own() {
        assert_eq!(frequency_to_restore("2100000".into(), Some("5800000".into()), false), "2100000");
        assert_eq!(aspm_to_restore("powersave".into(), false), "powersave");
        assert_eq!(preference_to_restore("power".into(), false), "power");
    }
}
