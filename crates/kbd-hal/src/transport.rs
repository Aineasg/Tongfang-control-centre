//! The USB connection to the keyboard chip.

use std::time::Duration;

use rusb::{Context, DeviceHandle, UsbContext};

use crate::{KbdError, PRODUCT_IDS, VENDOR_ID};

pub(crate) const INTERFACE_NUM: u8 = 1;

// ── HID control-transfer constants (from ite8291r3.py's __send_ctrl/__get_ctrl) ──
// bmRequestType = build_request_type(direction, CTRL_TYPE_CLASS, CTRL_RECIPIENT_INTERFACE)
pub(crate) const REQ_TYPE_HOST_TO_DEVICE_CLASS_IFACE: u8 = 0x21; // OUT | class | interface
pub(crate) const REQ_TYPE_DEVICE_TO_HOST_CLASS_IFACE: u8 = 0xA1; // IN  | class | interface
pub(crate) const HID_SET_REPORT: u8 = 0x09;
pub(crate) const HID_GET_REPORT: u8 = 0x01;
pub(crate) const HID_REPORT_FEATURE_ID0: u16 = 0x0300; // wValue: (HID feature report type << 8) | report ID 0
pub(crate) const WINDEX_INTERFACE_1: u16 = 0x0001;
pub(crate) const CTRL_TIMEOUT: Duration = Duration::from_millis(300);

/// An opened, claimed handle to the ITE 8291 controller.
pub struct KbdTransport {
    handle: DeviceHandle<Context>,
    out_endpoint: u8,
    detached_kernel_driver: bool,
}

impl KbdTransport {
    /// Find + open the ITE 8291 on the USB bus, detaching the kernel HID
    /// driver from interface 1 if needed (mirrors the Python fallback path —
    /// the "relaxed USB search", which is the path this exact chip needs
    /// anyway since its 048d:600b id isn't in upstream's default list and
    /// its bcdDevice may not match upstream's strict `get()` check).
    pub fn open() -> Result<Self, KbdError> {
        let context = Context::new()?;
        let devices = context.devices()?;

        for device in devices.iter() {
            let desc = match device.device_descriptor() {
                Ok(d) => d,
                Err(_) => continue,
            };
            if desc.vendor_id() != VENDOR_ID || !PRODUCT_IDS.contains(&desc.product_id()) {
                continue;
            }

            let handle = device.open()?;
            let mut detached = false;
            if handle.kernel_driver_active(INTERFACE_NUM).unwrap_or(false) {
                handle.detach_kernel_driver(INTERFACE_NUM)?;
                detached = true;
            }
            handle.claim_interface(INTERFACE_NUM)?;

            let out_endpoint = find_out_endpoint(&device, INTERFACE_NUM)?;

            log::info!(
                "ITE 8291 opened at bus {} addr {} (VID:PID {:04x}:{:04x}, OUT ep {:#04x})",
                device.bus_number(),
                device.address(),
                desc.vendor_id(),
                desc.product_id(),
                out_endpoint
            );

            return Ok(Self { handle, out_endpoint, detached_kernel_driver: detached });
        }

        Err(KbdError::NotFound(PRODUCT_IDS.to_vec()))
    }

    /// HID SET_REPORT (feature, report ID 0) on interface 1 — used for every
    /// command byte (SET_EFFECT, SET_BRIGHTNESS, SET_ROW_INDEX, ...).
    /// Zero-pads to 8 bytes, matching `__send_ctrl`'s `payload += (0,) * (8 - len(payload))`.
    pub(crate) fn send_ctrl(&self, payload: &[u8]) -> Result<(), KbdError> {
        let mut buf = [0u8; 8];
        let n = payload.len().min(8);
        buf[..n].copy_from_slice(&payload[..n]);
        self.handle.write_control(
            REQ_TYPE_HOST_TO_DEVICE_CLASS_IFACE,
            HID_SET_REPORT,
            HID_REPORT_FEATURE_ID0,
            WINDEX_INTERFACE_1,
            &buf,
            CTRL_TIMEOUT,
        )?;
        Ok(())
    }

    /// HID GET_REPORT (feature, report ID 0) on interface 1 — used by
    /// `get_fw_version`/`get_effect`.
    pub(crate) fn get_ctrl(&self, length: usize) -> Result<Vec<u8>, KbdError> {
        let mut buf = vec![0u8; length];
        self.handle.read_control(
            REQ_TYPE_DEVICE_TO_HOST_CLASS_IFACE,
            HID_GET_REPORT,
            HID_REPORT_FEATURE_ID0,
            WINDEX_INTERFACE_1,
            &mut buf,
            CTRL_TIMEOUT,
        )?;
        Ok(buf)
    }

    /// Plain interrupt OUT write — used to push a 65-byte row color buffer
    /// after a `SET_ROW_INDEX` control transfer selects which row it's for.
    pub(crate) fn send_data(&self, payload: &[u8]) -> Result<(), KbdError> {
        self.handle.write_interrupt(self.out_endpoint, payload, CTRL_TIMEOUT)?;
        Ok(())
    }
}

impl Drop for KbdTransport {
    fn drop(&mut self) {
        let _ = self.handle.release_interface(INTERFACE_NUM);
        if self.detached_kernel_driver {
            let _ = self.handle.attach_kernel_driver(INTERFACE_NUM);
        }
    }
}

pub(crate) fn find_out_endpoint(device: &rusb::Device<Context>, interface_num: u8) -> Result<u8, KbdError> {
    let config = device.active_config_descriptor()?;
    for interface in config.interfaces() {
        if interface.number() != interface_num {
            continue;
        }
        for descriptor in interface.descriptors() {
            for endpoint in descriptor.endpoint_descriptors() {
                if endpoint.direction() == rusb::Direction::Out {
                    return Ok(endpoint.address());
                }
            }
        }
    }
    Err(KbdError::NoOutEndpoint(interface_num))
}
