//! The ITE 8291 wire protocol — ported directly from `ite8291r3.py`
//! (github.com/pobrn/ite8291r3-ctl, GPL-2.0-only).

use super::{KbdError, KbdTransport};
use std::collections::HashMap;

// ── Commands (ite8291r3.py `class commands`) ─────────────────────────
const SET_EFFECT: u8 = 8;
const SET_BRIGHTNESS: u8 = 9;
#[allow(dead_code)]
const SET_PALETTE_COLOR: u8 = 20; // upstream feature, unused by keyboard_controller.py
const SET_ROW_INDEX: u8 = 22;
#[allow(dead_code)]
const GET_FW_VERSION: u8 = 128; // exposed via `get_fw_version()` below, for diagnostics
const GET_EFFECT: u8 = 136;

// ── Row buffer layout (ite8291r3.py module constants) ────────────────
const NUM_ROWS: usize = 6;
const NUM_COLS: usize = 21;
const ROW_BUFFER_LEN: usize = 3 * NUM_COLS + 2; // 65
const ROW_BLUE_OFFSET: usize = 1; // + 0*NUM_COLS
const ROW_GREEN_OFFSET: usize = 1 + NUM_COLS; // 22
const ROW_RED_OFFSET: usize = 1 + 2 * NUM_COLS; // 43

/// One row's LED buffer: byte 0 padding, then 21 blue, 21 green, 21 red,
/// then 1 trailing padding byte (65 bytes total).
type RowBuf = [u8; ROW_BUFFER_LEN];

fn set_pixel(row: &mut RowBuf, col: usize, r: u8, g: u8, b: u8) {
    if col >= NUM_COLS {
        return;
    }
    row[ROW_RED_OFFSET + col] = r;
    row[ROW_GREEN_OFFSET + col] = g;
    row[ROW_BLUE_OFFSET + col] = b;
}

fn set_row_index(transport: &KbdTransport, row_idx: u8) -> Result<(), KbdError> {
    transport.send_ctrl(&[SET_ROW_INDEX, 0x00, row_idx])
}

/// `__set_effect_impl` — the single control-transfer op that underlies
/// SET_EFFECT (0x02 = write+apply), turn_off (control=0x01), and
/// enable_user_mode (effect id 51 = "direct/user" mode).
// The parameters ARE the 8 wire bytes of the SET_EFFECT packet, in wire
// order — collapsing them into a struct would only obscure the 1:1
// mapping to upstream's __set_effect_impl.
#[allow(clippy::too_many_arguments)]
fn set_effect_impl(
    transport: &KbdTransport,
    control: u8,
    effect: u8,
    speed: u8,
    brightness: u8,
    color: u8,
    direction_or_reactive: u8,
    save: u8,
) -> Result<(), KbdError> {
    transport.send_ctrl(&[SET_EFFECT, control, effect, speed, brightness, color, direction_or_reactive, save])
}

/// Switch the chip into "user/direct color" mode (effect id 51) at the
/// given brightness — required before pushing per-key or solid colors.
/// See module doc comment: brightness is passed explicitly here rather
/// than read back from hardware, to save a USB round trip.
fn enable_user_mode(transport: &KbdTransport, brightness: u8) -> Result<(), KbdError> {
    set_effect_impl(transport, 0x02, 51, 0, brightness, 0, 0, 0)
}

pub fn send_key_colors(
    transport: &KbdTransport,
    rc_map: &HashMap<(u8, u8), (u8, u8, u8)>,
    brightness: u8,
) -> Result<(), KbdError> {
    let mut rows: [RowBuf; NUM_ROWS] = [[0u8; ROW_BUFFER_LEN]; NUM_ROWS];
    for (&(row, col), &(r, g, b)) in rc_map {
        if (row as usize) < NUM_ROWS {
            set_pixel(&mut rows[row as usize], col as usize, r, g, b);
        }
    }

    enable_user_mode(transport, brightness)?;
    for (row_idx, buf) in rows.iter().enumerate() {
        set_row_index(transport, row_idx as u8)?;
        transport.send_data(buf)?;
    }
    Ok(())
}

pub fn send_monocolor(transport: &KbdTransport, r: u8, g: u8, b: u8, brightness: u8) -> Result<(), KbdError> {
    let mut row: RowBuf = [0u8; ROW_BUFFER_LEN];
    for col in 0..NUM_COLS {
        set_pixel(&mut row, col, r, g, b);
    }

    enable_user_mode(transport, brightness)?;
    for row_idx in 0..NUM_ROWS as u8 {
        set_row_index(transport, row_idx)?;
        transport.send_data(&row)?;
    }
    Ok(())
}

pub fn send_turn_off(transport: &KbdTransport) -> Result<(), KbdError> {
    // turn_off() == __set_effect_impl(control=0x01), everything else 0.
    set_effect_impl(transport, 0x01, 0, 0, 0, 0, 0, 0)
}

pub fn send_brightness(transport: &KbdTransport, level: u8) -> Result<(), KbdError> {
    if level > 50 {
        return Err(KbdError::InvalidBrightness(level));
    }
    transport.send_ctrl(&[SET_BRIGHTNESS, 0x02, level])
}

/// The four bytes that name an effect: id, speed, palette colour, direction.
pub(crate) type EffectBytes = [u8; 4];

/// Palette colour 8 makes the chip use its palette; the official app always sends it.
const PALETTE_COLOURS: u8 = 8;
const WAVE_TO_THE_RIGHT: u8 = 1;
/// The same byte as the direction: 1 means "only when a key is pressed".
const ON_KEY_PRESS: u8 = 1;

/// Effects the official app can set to light only around pressed keys.
pub fn reacts_to_keys(name: &str) -> bool {
    matches!(name, "reactive" | "ripple" | "aurora" | "spark")
}

fn effect_id(name: &str) -> Option<u8> {
    Some(match name {
        "breathing" => 0x02,
        "wave" => 0x03,
        "reactive" => 0x04,
        "rainbow" => 0x05,
        "ripple" => 0x06,
        "marquee" => 0x09,
        "raindrop" => 0x0A,
        "aurora" => 0x0E,
        "spark" => 0x11,
        _ => return None,
    })
}

/// What the official app sends for an effect; `None` for an unknown name.
pub(crate) fn effect_bytes(name: &str, speed: u8, on_key_press: bool) -> Option<EffectBytes> {
    let direction = if name == "wave" {
        WAVE_TO_THE_RIGHT
    } else if on_key_press && reacts_to_keys(name) {
        ON_KEY_PRESS
    } else {
        0
    };
    Some([effect_id(name)?, speed_byte(speed), PALETTE_COLOURS, direction])
}

/// Speeds are 1 (slowest) to 10 (fastest), and this keyboard counts the same
/// way, whatever the open-source driver's notes say (seen on hardware).
fn speed_byte(speed: u8) -> u8 {
    speed.clamp(1, 10)
}

pub fn send_effect(
    transport: &KbdTransport,
    name: &str,
    speed: u8,
    on_key_press: bool,
    brightness: u8,
) -> Result<(), KbdError> {
    let [id, speed, colour, direction] =
        effect_bytes(name, speed, on_key_press).ok_or_else(|| KbdError::UnknownEffect(name.to_string()))?;
    // Not saved: only `startup` writes what survives a power off.
    set_effect_impl(transport, 0x02, id, speed, brightness, colour, direction, 0)
}

/// Read firmware version: (high, low, test, customer). Not used by
/// `KeyboardController` yet, but handy for diagnostics/logging.
#[allow(dead_code)]
pub fn get_fw_version(transport: &KbdTransport) -> Result<(u8, u8, u8, u8), KbdError> {
    transport.send_ctrl(&[GET_FW_VERSION])?;
    let buf = transport.get_ctrl(8)?;
    Ok((buf[1], buf[2], buf[3], buf[4]))
}

/// Read the currently-active effect state (skips the 2-byte command
/// echo, matching upstream's `list(buf[2:])`).
#[allow(dead_code)]
pub fn get_effect(transport: &KbdTransport) -> Result<Vec<u8>, KbdError> {
    transport.send_ctrl(&[GET_EFFECT])?;
    let buf = transport.get_ctrl(8)?;
    Ok(buf[2..].to_vec())
}

#[cfg(test)]
mod speed_tests {
    use super::*;

    #[test]
    fn speed_one_is_the_slowest_byte() {
        // Seen on this keyboard: a larger byte runs faster.
        assert_eq!((speed_byte(1), speed_byte(5), speed_byte(10)), (1, 5, 10));
        assert_eq!((speed_byte(0), speed_byte(99)), (1, 10));
    }
}
