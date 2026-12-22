//! Names the mode in force from what the EC reports and what was recorded.

use crate::notice::InForce;

/// The saved profile the user applied, if custom mode is on.
pub(crate) fn custom_profile_in_force() -> Option<String> {
    let paths = ec_hal::Paths::standard().ok()?;
    if !ec_hal::custom_was_set(&paths) {
        return None;
    }
    let slots = app_core::EcDesk::new().custom_slots();
    slots.names.get(slots.selected).cloned()
}

pub(crate) fn profile_name(profile: &str) -> &'static str {
    match profile {
        "power-saver" => "Power saver",
        "performance" => "Performance",
        _ => "Balanced",
    }
}

/// `None` when the limits name no mode and nothing else does.
pub(crate) fn in_force(marker: (u8, u8), custom: Option<String>, picked: Option<&'static str>) -> Option<InForce> {
    if let Some(profile) = picked {
        return Some(InForce::Picked(profile));
    }
    if let Some(name) = custom {
        return Some(InForce::Custom(name));
    }
    match ec_hal::mode_from_limits(marker) {
        Some("Office") => Some(InForce::Office),
        Some("Gaming") => Some(InForce::Gaming),
        Some("Turbo") => Some(InForce::Turbo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_wins_over_limits_that_look_like_a_ready_mode() {
        let gaming_like = (0x4B, 0x4B);
        assert_eq!(in_force(gaming_like, None, None), Some(InForce::Gaming));
        assert_eq!(in_force(gaming_like, Some("Quiet".into()), None), Some(InForce::Custom("Quiet".into())));
        assert_eq!(in_force((1, 1), None, None), None);
        assert_eq!(in_force(gaming_like, None, Some("Performance")), Some(InForce::Picked("Performance")));
    }
}
