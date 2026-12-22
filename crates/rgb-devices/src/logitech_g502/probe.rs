//! Asks a newly connected mouse what it has.

use super::*;

impl LogitechG502 {
    /// Get the device name and type via feature 0x0005.
    pub(crate) fn get_device_name(&mut self) {
        let name_feature_idx = self.get_feature_index(HIDPP_PAGE_DEVICE_NAME_TYPE);
        if name_feature_idx == 0 {
            log::warn!("Device name feature not supported");
            return;
        }

        let Some(resp) = self.send_fap_long(name_feature_idx, CMD_DEVICE_NAME_TYPE_GET_COUNT, &[]) else { return };
        if resp.len() < 5 {
            return;
        }
        let name_length = resp[4] as usize;

        self.device_name.clear();
        let mut offset = 0usize;
        while offset < name_length {
            let Some(resp) =
                self.send_fap_long(name_feature_idx, CMD_DEVICE_NAME_TYPE_GET_DEVICE_NAME, &[offset as u8])
            else {
                break;
            };
            let take = 16.min(name_length - offset);
            if resp.len() < 4 + take {
                break;
            }
            let chunk = &resp[4..4 + take];
            self.device_name.push_str(&String::from_utf8_lossy(chunk));
            offset += 16;
        }

        if let Some(resp) = self.send_fap_long(name_feature_idx, CMD_DEVICE_NAME_TYPE_GET_TYPE, &[])
            && resp.len() >= 5 {
                self.device_type_byte = resp[4];
            }

        if !self.device_name.is_empty() {
            self.state.name = self.device_name.clone();
        }
        log::info!("G502 device name: '{}' type={}", self.device_name, self.device_type_byte);
    }

    /// Query the RGB Effects feature (0x8070) for LED count + info. Also
    /// builds a mapping from mode values (`DEVICE_LED_ON` etc.) to effect
    /// indices, which is what the device expects in `data[1]` of the
    /// SET_EFFECT packet.
    pub(crate) fn get_rgb_config(&mut self) {
        if self.rgb_feature_index == 0 {
            log::warn!("No RGB feature index — G502 may not support RGB");
            return;
        }

        let Some(resp) = self.send_fap_long(self.rgb_feature_index, CMD_RGB_EFFECTS_GET_COUNT, &[]) else {
            log::warn!("Failed to get RGB LED count");
            return;
        };
        if resp.len() < 5 {
            log::warn!("Failed to get RGB LED count");
            return;
        }
        let led_count = resp[4];
        log::info!("G502 has {led_count} RGB LED zone(s)");

        self.leds.clear();
        self.state.zones.clear();
        self.mode_to_fx_index.clear();

        for i in 0..led_count {
            let Some(resp) = self.send_fap_long(self.rgb_feature_index, CMD_RGB_EFFECTS_GET_INFO, &[i]) else {
                continue;
            };
            if resp.len() < 8 {
                continue;
            }
            let location = ((resp[5] as u16) << 8) | resp[6] as u16;
            let fx_count = resp[7];
            let loc_name = LED_LOCATIONS.get(location as usize).copied().unwrap_or("Zone");

            self.leds.insert(i, LedInfo { location, fx: Vec::new() });
            self.state.zones.push(Zone::new(loc_name, 1));

            for j in 0..fx_count {
                let Some(fx_resp) = self.send_fap_long(self.rgb_feature_index, CMD_RGB_EFFECTS_GET_CONTROL, &[i, j])
                else {
                    continue;
                };
                if fx_resp.len() < 8 {
                    continue;
                }
                let mode = ((fx_resp[6] as u16) << 8) | fx_resp[7] as u16;
                if let Some(led) = self.leds.get_mut(&i) {
                    led.fx.push(FxInfo { index: j, mode });
                }
                if i == 0 {
                    self.mode_to_fx_index.insert(mode, j);
                    log::debug!("Effect {j}: mode={mode:#06x}");
                }
            }
        }

        log::info!("G502 zones discovered: {:?}", self.state.zones.iter().map(|z| &z.name).collect::<Vec<_>>());
        log::info!("G502 effect map: {:?}", self.mode_to_fx_index);
    }

    pub(crate) fn initialise_device(&mut self) {
        self.flush_read_queue();
        self.get_device_name();

        for page in [HIDPP_PAGE_RGB_EFFECTS1, HIDPP_PAGE_RGB_EFFECTS2] {
            let idx = self.get_feature_index(page);
            if idx > 0 {
                self.rgb_feature_index = idx;
                self.feature_page = page;
                log::info!("G502 RGB feature: page {page:#06x} index {idx:#04x}");
                break;
            }
        }

        if self.rgb_feature_index == 0 {
            log::error!("G502 does not support RGB Effects feature!");
            return;
        }

        self.get_rgb_config();
    }
}
