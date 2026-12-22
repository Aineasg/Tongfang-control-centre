//! Turns command words into a request for the service, checking them first.

use app_config::limits::CUSTOM_SLOTS;
use ec_hal::{Command, FAN_SPEED_AUTO, FAN_SPEED_MAX, ReadyMode};

use crate::messages::{Cmd, EcRequest};
use crate::protocol::Request;

pub const EFFECTS: [&str; 9] = [
    "breathing", "wave", "reactive", "rainbow", "ripple", "raindrop", "marquee", "spark", "aurora",
];
const DEFAULT_SPEED: u8 = 5;
const FASTEST_SPEED: u8 = 10;

/// A whole number from 0 to `highest`.
fn number(text: &str, highest: u8) -> Option<u8> {
    text.parse::<u8>().ok().filter(|value| *value <= highest)
}

fn mode(mode: ReadyMode) -> Request {
    Request::Ec(EcRequest::Write(Command::Mode(mode)))
}

fn profile(words: &[&str]) -> Result<Request, String> {
    match words {
        ["office"] => Ok(mode(ReadyMode::Office)),
        ["balanced" | "gaming"] => Ok(mode(ReadyMode::Gaming)),
        ["turbo"] => Ok(mode(ReadyMode::Turbo)),
        ["custom"] => Ok(Request::Ec(EcRequest::ApplySelected)),
        ["custom", slot] => match slot.parse::<usize>() {
            Ok(slot) if slot < CUSTOM_SLOTS => Ok(Request::Ec(EcRequest::ApplySlot(slot))),
            _ => Err(format!("a saved profile is 0-{}", CUSTOM_SLOTS - 1)),
        },
        _ => Err("profile is office, balanced, turbo or custom [N]".to_string()),
    }
}

fn fan(word: &str) -> Result<Request, String> {
    let percent = match word {
        "auto" => Some(FAN_SPEED_AUTO),
        "boost" => Some(FAN_SPEED_MAX),
        number_word => number(number_word, FAN_SPEED_MAX),
    };
    let percent = percent.ok_or("fan is auto, boost or 0-100")?;
    Ok(Request::Ec(EcRequest::FanSpeed(percent)))
}

fn keyboard(words: &[&str]) -> Result<Request, String> {
    let brightest = app_config::MAX_BRIGHTNESS;
    let command = match words {
        ["kbd-brightness", level] => {
            Cmd::KeyboardBrightness(number(level, brightest).ok_or("brightness is 0-50")?)
        }
        ["kbd-color", red, green, blue] => {
            let channel = |text| number(text, brightest).ok_or("colour channels are 0-50");
            Cmd::KeyboardFill(channel(red)?, channel(green)?, channel(blue)?)
        }
        ["kbd-effect", name, rest @ ..] if EFFECTS.contains(name) && rest.len() <= 1 => {
            let speed = match rest.first() {
                Some(text) => number(text, FASTEST_SPEED).filter(|&speed| speed >= 1),
                None => Some(DEFAULT_SPEED),
            };
            Cmd::KeyboardEffect((*name).to_string(), speed.ok_or("speed is 1-10")?, false)
        }
        _ => return Err(super::USAGE.to_string()),
    };
    Ok(Request::Command(command))
}

pub(crate) fn request(words: &[&str]) -> Result<Request, String> {
    match words {
        ["profile", rest @ ..] => profile(rest),
        ["fan", word] => fan(word),
        _ => keyboard(words),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(words: &[&str]) -> String {
        request(words).map(|request| serde_json::to_string(&request).expect("json")).expect("accepted")
    }

    #[test]
    fn words_become_the_matching_request() {
        assert_eq!(json(&["profile", "balanced"]), r#"{"Ec":{"Write":{"Mode":"Gaming"}}}"#);
        assert_eq!(json(&["profile", "custom"]), r#"{"Ec":"ApplySelected"}"#);
        assert_eq!(json(&["profile", "custom", "4"]), r#"{"Ec":{"ApplySlot":4}}"#);
        assert_eq!(json(&["fan", "auto"]), r#"{"Ec":{"FanSpeed":0}}"#);
        assert_eq!(json(&["fan", "boost"]), r#"{"Ec":{"FanSpeed":100}}"#);
        assert_eq!(json(&["kbd-color", "1", "2", "3"]), r#"{"Command":{"KeyboardFill":[1,2,3]}}"#);
        assert_eq!(json(&["kbd-effect", "wave"]), r#"{"Command":{"KeyboardEffect":["wave",5,false]}}"#);
    }

    #[test]
    fn bad_words_never_become_a_request() {
        let bad: [&[&str]; 12] = [
            &["profile", "max"], &["fan", "custom"], &["fan", "101"], &["kbd-brightness", "51"],
            &["kbd-color", "1", "2"], &["kbd-color", "0", "0", "99"], &["kbd-effect", "strobe"],
            &["profile", "custom", "5"], &["profile", "custom", "x"],
            &["kbd-effect", "wave", "0"], &["kbd-effect", "wave", "11"], &["nope"],
        ];
        for words in bad {
            assert!(request(words).is_err(), "{words:?}");
        }
    }
}
