//! ITE 8291 built-in RGB keyboard controller.
//!
//! Ported from `core/keyboard_controller.py`, which delegated all wire-level
//! work to the third-party `ite8291r3_ctl` pip package
//! (github.com/pobrn/ite8291r3-ctl). The protocol below is a direct, faithful
//! port of that library's `ite8291r3.py` (GPL-2.0-only), reimplemented here
//! without a runtime Python dependency.
//!
//! ## Protocol summary
//! The chip is controlled entirely via USB **control transfers** (HID
//! SET_REPORT/GET_REPORT on a feature report, report ID 0, interface 1) for
//! commands, plus plain **interrupt OUT writes** for pushing per-row LED
//! color data. There's no vendor-specific framing beyond that — no checksums,
//! no ACK packets.
//!
//! ## Two deliberate deviations from upstream, for lower latency
//! 1. **No brightness read-back.** Upstream's `enable_user_mode(brightness=None)`
//!    queries the device's *current* brightness via an extra GET_REPORT
//!    control transfer before every color push, when the caller doesn't pass
//!    one explicitly — which `keyboard_controller.py` never did. Since this
//!    struct already tracks `brightness` locally (kept in sync by
//!    `set_brightness`), we pass it explicitly instead and skip that round
//!    trip entirely. Functionally identical as long as `set_brightness` was
//!    called at least once (same as upstream after its first read), but one
//!    fewer USB transaction per color update.
//! 2. **Effects send your brightness and palette colour 8**, as the official app
//!    does (see `protocol::effect_bytes`), not upstream's defaults.

mod controller;
mod state;
mod transport;
pub use controller::KeyboardController;
pub use transport::KbdTransport;
pub use protocol::reacts_to_keys;


pub mod anim;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KbdError {
    #[error("USB error: {0}")]
    Usb(#[from] rusb::Error),
    #[error("ITE 8291 keyboard not found on USB bus (vendor 048d, product in {0:?})")]
    NotFound(Vec<u16>),
    #[error("no OUT endpoint found on interface {0}")]
    NoOutEndpoint(u8),
    #[error("brightness must be between 0 and 50 inclusive (got {0})")]
    InvalidBrightness(u8),
    #[error("unknown effect: {0}")]
    UnknownEffect(String),
}

pub const VENDOR_ID: u16 = 0x048D;
/// Known-good product IDs from the upstream library, PLUS 0x600B — this
/// exact laptop's chip reports 048d:600b, which isn't in upstream's list
/// (mirrors the Python file's `ite.PRODUCT_IDS.append(0x600B)` patch).
pub const PRODUCT_IDS: [u16; 4] = [0x6004, 0x6006, 0x600B, 0xCE00];

mod protocol;
mod startup;
