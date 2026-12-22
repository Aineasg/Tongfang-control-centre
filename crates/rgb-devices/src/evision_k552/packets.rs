//! The 64-byte reports the keyboard understands.

use super::*;

impl EvisionK552 {
    // ── Protocol: low-level packet sending (ported from C++) ─────────────

    /// Checksum = sum of bytes `[3..64]`, stored little-endian at `[1..3]`.
    pub(crate) fn compute_checksum(buf: &mut [u8; 64]) {
        let checksum: u32 = buf[3..64].iter().map(|&b| b as u32).sum();
        buf[1] = (checksum & 0xFF) as u8;
        buf[2] = ((checksum >> 8) & 0xFF) as u8;
    }

    pub(crate) fn send_packet(&self, buf: &[u8; 64]) {
        let Some(dev) = &self.dev else { return };
        if let Err(e) = dev.write(buf) {
            log::error!("Evision HID write error: {e}");
            return;
        }
        let mut resp = [0u8; 64];
        if let Err(e) = dev.read_timeout(&mut resp, 300) {
            log::debug!("Evision HID read (response) error: {e}");
        }
    }

    /// Send the Begin packet (command 0x01). No checksum needed.
    pub(crate) fn send_begin(&self) {
        let mut buf = [0u8; 64];
        buf[0] = 0x04;
        buf[1] = COMMAND_BEGIN;
        buf[3] = COMMAND_BEGIN;
        self.send_packet(&buf);
    }

    /// Send the End packet (command 0x02). No checksum needed.
    pub(crate) fn send_end(&self) {
        let mut buf = [0u8; 64];
        buf[0] = 0x04;
        buf[1] = COMMAND_END;
        buf[3] = COMMAND_END;
        self.send_packet(&buf);
    }

    /// Send a Set Parameter packet (command 0x06).
    pub(crate) fn send_parameter(&self, parameter: u8, param_data: &[u8]) {
        let mut buf = [0u8; 64];
        buf[0] = 0x04;
        buf[3] = COMMAND_SET_PARAMETER;
        buf[4] = param_data.len() as u8;
        buf[5] = parameter;
        let end = (8 + param_data.len()).min(64);
        buf[8..end].copy_from_slice(&param_data[..end - 8]);
        Self::compute_checksum(&mut buf);
        self.send_packet(&buf);
    }

    /// Send the full mode + parameters packet (8 bytes of param data).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn send_mode_ex(&self, mode: u8, brightness: u8, speed: u8, direction: u8, random_flag: u8, r: u8, g: u8, b: u8) {
        self.send_parameter(0, &[mode, brightness, speed, direction, random_flag, r, g, b]);
    }

    #[allow(dead_code)]
    pub(crate) fn send_mode(&self, mode: u8) {
        self.send_parameter(PARAMETER_MODE, &[mode]);
    }
}
