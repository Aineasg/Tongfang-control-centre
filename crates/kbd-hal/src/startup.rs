//! What the keyboard shows by itself after power off, one colour or one of its
//! effects: the packets the official app sends, copied from USB captures of it.

use std::time::Duration;

use app_config::rgb::{EFFECT_PALETTE, STARTUP_PACKET_PAUSE_MILLISECONDS, STARTUP_PALETTE_REST};

use crate::{KbdError, KbdTransport, protocol};

/// One 8-byte command to the keyboard.
type Packet = [u8; 8];

const SET_PALETTE_COLOUR: u8 = 0x14;
/// Slots 1..=7 are the live effect's colours, 9..=15 the start-up effect's.
const FIRST_LIVE_SLOT: u8 = 1;
const FIRST_STARTUP_SLOT: u8 = 9;
/// Start-up effect 1 (one colour), 4, saved. Meaning of the 4 unknown; as captured.
const SET_STARTUP_EFFECT: Packet = [0x1a, 0x00, 0x01, 0x04, 0x00, 0x00, 0x00, 0x01];
/// Effect 1 (one colour), speed 3, palette colour 8, no direction: as captured.
const ONE_COLOUR: protocol::EffectBytes = [0x01, 0x03, 0x08, 0x00];
/// SET_EFFECT and "apply".
const EFFECT_HEAD: [u8; 2] = [0x08, 0x02];
const SAVE: u8 = 0x01;

fn palette_packet(slot: u8, (red, green, blue): (u8, u8, u8)) -> Packet {
    [SET_PALETTE_COLOUR, 0x00, slot, red, green, blue, 0x00, 0x00]
}

/// `first_colour` is 0-255 per channel, `brightness` 0-50. The order is the capture's.
fn packets(first_colour: (u8, u8, u8), effect: protocol::EffectBytes, brightness: u8) -> Vec<Packet> {
    let mut palette = vec![first_colour];
    palette.extend_from_slice(&STARTUP_PALETTE_REST);
    let mut list = Vec::new();
    for (slot, &entry) in (FIRST_STARTUP_SLOT..).zip(&palette) {
        list.push(palette_packet(slot, entry));
    }
    list.push(SET_STARTUP_EFFECT);
    for index in (0..palette.len()).rev() {
        list.push(palette_packet(FIRST_LIVE_SLOT + index as u8, palette[index]));
    }
    let [command, apply] = EFFECT_HEAD;
    let [id, speed, colour_slot, direction] = effect;
    list.push([command, apply, id, speed, brightness, colour_slot, direction, SAVE]);
    list
}

/// Takes about two and a half seconds, as in the official app.
pub(crate) fn save_colour(transport: &KbdTransport, colour: (u8, u8, u8), brightness: u8) -> Result<(), KbdError> {
    send(transport, packets(colour, ONE_COLOUR, brightness))
}

pub(crate) fn save_effect(transport: &KbdTransport, effect: protocol::EffectBytes, brightness: u8) -> Result<(), KbdError> {
    send(transport, packets(EFFECT_PALETTE[0], effect, brightness))
}

/// The live slots, highest first, as captured.
fn effect_palette_packets() -> Vec<Packet> {
    let mut list = Vec::new();
    for (index, &colour) in EFFECT_PALETTE.iter().enumerate().rev() {
        list.push(palette_packet(FIRST_LIVE_SLOT + index as u8, colour));
    }
    list
}

/// Give the effects their colours, so the window knows what they are.
pub(crate) fn send_effect_palette(transport: &KbdTransport) -> Result<(), KbdError> {
    send(transport, effect_palette_packets())
}

fn send(transport: &KbdTransport, list: Vec<Packet>) -> Result<(), KbdError> {
    for packet in list {
        transport.send_ctrl(&packet)?;
        std::thread::sleep(Duration::from_millis(STARTUP_PACKET_PAUSE_MILLISECONDS));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The official app saving light blue at full brightness, captured 2026-12-19.
    const CAPTURED: [Packet; 16] = [
        [0x14, 0, 0x09, 0x00, 0xff, 0xff, 0, 0],
        [0x14, 0, 0x0a, 0xff, 0x7b, 0x00, 0, 0],
        [0x14, 0, 0x0b, 0xff, 0xb7, 0x00, 0, 0],
        [0x14, 0, 0x0c, 0x00, 0xff, 0x00, 0, 0],
        [0x14, 0, 0x0d, 0x00, 0xff, 0xff, 0, 0],
        [0x14, 0, 0x0e, 0x00, 0x00, 0xff, 0, 0],
        [0x14, 0, 0x0f, 0x8b, 0x00, 0xff, 0, 0],
        [0x1a, 0, 0x01, 0x04, 0, 0, 0, 0x01],
        [0x14, 0, 0x07, 0x8b, 0x00, 0xff, 0, 0],
        [0x14, 0, 0x06, 0x00, 0x00, 0xff, 0, 0],
        [0x14, 0, 0x05, 0x00, 0xff, 0xff, 0, 0],
        [0x14, 0, 0x04, 0x00, 0xff, 0x00, 0, 0],
        [0x14, 0, 0x03, 0xff, 0xb7, 0x00, 0, 0],
        [0x14, 0, 0x02, 0xff, 0x7b, 0x00, 0, 0],
        [0x14, 0, 0x01, 0x00, 0xff, 0xff, 0, 0],
        [0x08, 0x02, 0x01, 0x03, 0x32, 0x08, 0, 0x01],
    ];

    #[test]
    fn saving_a_colour_sends_exactly_what_the_official_app_sent() {
        assert_eq!(packets((0, 255, 255), ONE_COLOUR, 50), CAPTURED);
    }

    /// What the official app sends just before an effect, captured 2026-12-19.
    #[test]
    fn the_effect_palette_is_sent_as_the_official_app_sent_it() {
        let captured = [
            [0x14, 0, 0x07, 0x8b, 0x00, 0xff, 0, 0],
            [0x14, 0, 0x06, 0x00, 0x00, 0xff, 0, 0],
            [0x14, 0, 0x05, 0x00, 0xff, 0xff, 0, 0],
            [0x14, 0, 0x04, 0x00, 0xff, 0x00, 0, 0],
            [0x14, 0, 0x03, 0xff, 0xb7, 0x00, 0, 0],
            [0x14, 0, 0x02, 0xff, 0x7b, 0x00, 0, 0],
            [0x14, 0, 0x01, 0x88, 0x00, 0xff, 0, 0],
        ];
        assert_eq!(effect_palette_packets(), captured);
    }

    /// The official app saving effects as start-up, captured 2026-12-19: wave,
    /// breathing, and the reactive effect set to react to key presses.
    #[test]
    fn saving_an_effect_ends_with_what_the_official_app_sent() {
        let captured = [
            (("wave", false), [0x08, 0x02, 0x03, 0x0a, 0x32, 0x08, 0x01, 0x01]),
            (("breathing", false), [0x08, 0x02, 0x02, 0x0a, 0x32, 0x08, 0x00, 0x01]),
            (("reactive", true), [0x08, 0x02, 0x04, 0x0a, 0x32, 0x08, 0x01, 0x01]),
        ];
        for ((name, on_key_press), last) in captured {
            // The recordings carry speed byte 0x0a.
            let effect = protocol::effect_bytes(name, 10, on_key_press).unwrap();
            let sent = packets(EFFECT_PALETTE[0], effect, 50);
            assert_eq!(sent.len(), CAPTURED.len(), "{name}");
            assert_eq!(sent[0], [0x14, 0, 0x09, 0x88, 0x00, 0xff, 0, 0], "{name}");
            assert_eq!(sent[7], CAPTURED[7], "{name}");
            assert_eq!(sent[15], last, "{name}");
        }
    }
}
