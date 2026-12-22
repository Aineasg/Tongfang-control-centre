//! HID++ 2.0 messages: how to ask the mouse something.

use super::*;

impl LogitechG502 {
    // ── HID++ low-level I/O (ported from LogitechProtocolCommon.cpp) ─────

    pub(crate) fn make_long_fap(&self, feature_index: u8, feature_command: u8, data: &[u8]) -> [u8; LONG_MESSAGE_LEN] {
        let mut buf = [0u8; LONG_MESSAGE_LEN];
        buf[0] = LONG_MESSAGE;
        buf[1] = self.device_index;
        buf[2] = feature_index;
        buf[3] = feature_command;
        let n = data.len().min(16);
        buf[4..4 + n].copy_from_slice(&data[..n]);
        buf
    }

    pub(crate) fn send_fap_long(&self, feature_index: u8, feature_command: u8, data: &[u8]) -> Option<Vec<u8>> {
        let dev = self.dev.as_ref()?;
        let buf = self.make_long_fap(feature_index, feature_command, data);
        if let Err(e) = dev.write(&buf) {
            log::error!("HID++ I/O error: {e}");
            return None;
        }
        let mut resp = [0u8; FAP_RESPONSE_LEN];
        match dev.read_timeout(&mut resp, PROTOCOL_TIMEOUT_MS) {
            Ok(n) if n > 0 => Some(resp[..n].to_vec()),
            _ => None,
        }
    }

    pub(crate) fn flush_read_queue(&self) {
        let Some(dev) = &self.dev else { return };
        let mut buf = [0u8; 64];
        loop {
            match dev.read_timeout(&mut buf, 10) {
                Ok(n) if n > 0 => continue,
                _ => break,
            }
        }
    }

    // ── Feature discovery (HID++ 2.0 root queries) ───────────────────────

    /// Query the root feature (0x00) for a feature's index. Returns 0 if
    /// the feature is not supported.
    pub(crate) fn get_feature_index(&self, feature_page: u16) -> u8 {
        let data = [(feature_page >> 8) as u8, feature_page as u8];
        if let Some(resp) = self.send_fap_long(HIDPP_PAGE_ROOT_IDX, CMD_ROOT_GET_FEATURE, &data)
            && resp.len() >= 5 {
                log::debug!("Feature page {feature_page:#06x} -> index {:#04x}", resp[4]);
                return resp[4];
            }
        0
    }
}
