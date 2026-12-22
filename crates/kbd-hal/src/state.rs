//! The last lighting, saved because the chip cannot be read back.

use std::collections::HashMap;

use app_config::rgb::{MAX_BRIGHTNESS, TOTAL_ZONES};

/// Assumed per-zone colour on a first-ever run, when there's no saved state
/// and we have no way to read the current colours back off the chip.
/// Matches `app_config::settings::Settings::default_color`.
pub(crate) const DEFAULT_COLOR: (u8, u8, u8) = (50, 50, 50);

/// Its name in the database.
pub(crate) const STATE_NAME: &str = "lighting";

/// Per-zone colour map in the internal 0-50 range.
pub type ZoneColors = HashMap<u32, (u8, u8, u8)>;

/// Load persisted state. Format is one `zone:r,g,b` per line, plus a single
/// `brightness:N` line — plain text on purpose, so `kbd-hal` doesn't need a
/// serde dependency just for this and the file stays hand-inspectable.
pub(crate) fn load_state() -> Option<(ZoneColors, u8)> {
    let text = store::Db::standard().read(STATE_NAME).ok()??;
    let mut cache = HashMap::new();
    let mut brightness = 50u8;

    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("brightness:") {
            if let Ok(v) = rest.trim().parse::<u8>() {
                brightness = v.min(50);
            }
            continue;
        }
        let Some((zone_str, rgb_str)) = line.split_once(':') else { continue };
        let Ok(zone) = zone_str.trim().parse::<u32>() else { continue };
        let parts: Vec<&str> = rgb_str.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            continue;
        }
        let (Ok(r), Ok(g), Ok(b)) =
            (parts[0].parse::<u8>(), parts[1].parse::<u8>(), parts[2].parse::<u8>())
        else {
            continue;
        };
        cache.insert(zone, (r.min(MAX_BRIGHTNESS), g.min(MAX_BRIGHTNESS), b.min(MAX_BRIGHTNESS)));
    }

    if cache.is_empty() {
        return None;
    }

    // Fill in any zone the file didn't cover, so the map is always complete.
    for z in 0..TOTAL_ZONES {
        cache.entry(z).or_insert(DEFAULT_COLOR);
    }
    Some((cache, brightness))
}
