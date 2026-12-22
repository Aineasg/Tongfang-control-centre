//! `describe`: every control a shell can offer, so that a new one appears there
//! without a change to the shell. `value` is where `status` reports it; choosing
//! runs `args` of the control followed by `args` of the option.

use serde_json::{Value, json};

use super::words::EFFECTS;

/// Brightness steps offered, as (label, value).
const LEVELS: [(&str, u8); 5] = [("Off", 0), ("25%", 13), ("50%", 25), ("75%", 38), ("100%", 50)];

fn option(label: &str, word: impl ToString) -> Value {
    json!({ "label": label, "args": [word.to_string()] })
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

pub(crate) fn describe() -> Value {
    let profiles = [("Office", "office"), ("Balanced", "balanced"), ("Turbo", "turbo"), ("Custom", "custom")];
    let profiles: Vec<Value> = profiles.iter().map(|(label, word)| option(label, word)).collect();
    let levels: Vec<Value> = LEVELS.iter().map(|(label, level)| option(label, level)).collect();
    let effects: Vec<Value> = EFFECTS.iter().map(|name| option(&capitalised(name), name)).collect();
    json!({ "ok": true, "controls": [
        { "id": "profile", "section": "power", "label": "Power profile", "kind": "buttons",
          "args": ["profile"], "value": "fan.mode", "options": profiles },
        { "id": "custom_profile", "section": "power", "label": "Custom profiles", "kind": "list",
          "args": ["profile", "custom"], "value": "custom_selected", "source": "custom_profiles" },
        { "id": "fan", "section": "power", "label": "Fan speed", "kind": "slider",
          "args": ["fan"], "value": "fan.speed", "min": 0, "max": ec_hal::FAN_SPEED_MAX },
        { "id": "kbd_brightness", "section": "keyboard", "label": "Brightness", "kind": "buttons",
          "args": ["kbd-brightness"], "value": "kbd.brightness", "options": levels },
        { "id": "kbd_color", "section": "keyboard", "label": "Colour", "kind": "colour",
          "args": ["kbd-color"], "max": app_config::MAX_BRIGHTNESS },
        { "id": "kbd_effect", "section": "keyboard", "label": "Effect", "kind": "buttons",
          "args": ["kbd-effect"], "options": effects },
    ] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::words::request;

    /// Every choice offered must be a command that is accepted.
    #[test]
    fn everything_described_is_accepted() {
        for control in describe()["controls"].as_array().expect("controls") {
            let args = |value: &Value| -> Vec<String> {
                let list = value["args"].as_array().cloned().unwrap_or_default();
                list.iter().filter_map(|word| word.as_str().map(str::to_string)).collect()
            };
            let endings: Vec<Vec<String>> = match control["kind"].as_str() {
                Some("buttons") => control["options"].as_array().expect("options").iter().map(args).collect(),
                Some("slider") => vec![vec!["0".into()], vec!["100".into()]],
                Some("list") => vec![vec!["0".into()]],
                Some("colour") => vec![vec!["0".into(), "25".into(), "50".into()]],
                kind => panic!("unknown kind {kind:?}"),
            };
            for ending in endings {
                let words = [args(control), ending].concat();
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                assert!(request(&words).is_ok(), "{words:?}");
            }
        }
    }
}
