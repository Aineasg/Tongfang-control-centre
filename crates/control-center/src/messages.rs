//! What the window asks the hardware thread to do, and what it reports back.

use std::collections::HashMap;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use app_core::{BiosSettings, ClockOffsets, CustomSlots};
use battery_hal::{BatteryStatus, Config, Report};
use ec_hal::{ActiveMode, Command, CustomSettings, FactoryTables, ModeState, SensorReadings};
use gpu_hal::GpuInfo;

#[derive(Serialize, Deserialize)]
pub enum EcRequest {
    /// A mode, custom setup, fan boost or battery protection change.
    Write(Command),
    /// The fan slider was let go; what that writes depends on the mode.
    FanSpeed(u8),
    /// Ask the EC for its factory fan tables.
    ReadFactoryTables,
    ApplyCustom { slot: usize, settings: Box<CustomSettings>, gpu: Option<ClockOffsets> },
    TurboOverclock(bool),
    RenameCustomSlot { slot: usize, name: String },
    ReadModeState,
    /// The profile selected on disk, which another program may have changed.
    ApplySelected,
    /// A saved profile as it is, by number.
    ApplySlot(usize),
    /// The mode button was pressed. Only the service sends these three.
    #[serde(skip)]
    ModeButton,
    #[serde(skip)]
    ClaimModeButton,
    #[serde(skip)]
    Stop,
}

/// Everything that is not an EC change.
#[derive(Serialize, Deserialize)]
pub enum Cmd {
    /// Colour several keys with one keyboard update.
    KeyboardZones(Vec<(u32, u8, u8, u8)>),
    KeyboardFill(u8, u8, u8),
    KeyboardBrightness(u8),
    /// A keyboard light key was pressed; true for brighter.
    KeyboardLightKey(bool),
    /// Kept by the keyboard itself through a power off.
    KeyboardStartup(u8, u8, u8),
    /// Name, speed 1-10, and whether it waits for key presses.
    KeyboardEffect(String, u8, bool),
    /// The same, kept by the keyboard through a power off.
    KeyboardStartupEffect(String, u8, bool),
    /// Name, speed and colour; `None` stops it.
    KeyboardAnimation(Option<(String, u8, [u8; 3])>),
    RedragonColor(u8, u8, u8),
    RedragonEffect(usize, i32),
    LogitechColor(u8, u8, u8),
    SaveProfile(String),
    LoadProfile(String),
    BatteryOptimize(Box<Config>),
    BatteryRestore,
    BatteryMeasurePower,
    /// A window opened: look for devices plugged in since the service started.
    ReconnectDevices,
    /// The BIOS menu was changed, so read it again.
    RefreshBios,
    /// Only the service sends this.
    #[serde(skip)]
    Stop,
}

/// An EC change being written right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Writing {
    pub title: String,
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Message {
    pub text: String,
    pub is_error: bool,
}

/// The newest state of everything, copied by the window before each frame.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Telemetry {
    pub sensors: Option<SensorReadings>,
    pub gpu: GpuInfo,
    pub mode_state: Option<ModeState>,
    pub writing: Option<Writing>,
    /// The mode written a moment ago; the limits in `sensors` may still name the old one.
    pub just_written: Option<ActiveMode>,
    /// Service only: what `just_written` is made from.
    #[serde(skip)]
    pub written: Option<(ActiveMode, Instant)>,
    /// EC requests sent and not yet finished.
    pub queued: usize,
    pub factory: Option<FactoryTables>,
    /// Goes up when `custom` is replaced, so edits are not overwritten otherwise.
    pub custom_version: u64,
    /// The last mode read failed, so it has to be asked for again.
    pub mode_read_failed: bool,
    pub custom_slots: CustomSlots,
    /// Turbo also raises the GPU's core clock.
    pub turbo_oc: bool,
    /// What LACT has now; `None` when it does not answer.
    pub gpu_offsets: Option<ClockOffsets>,
    pub keyboard_colors: HashMap<u32, (u8, u8, u8)>,
    pub keyboard_brightness: u8,
    /// Counts light key presses, so the slider knows when to move.
    pub light_key_presses: u64,
    /// What is lit instead of `keyboard_colors`: an animation, effect or saved colour.
    #[serde(with = "frame_as_list")]
    pub keyboard_frame: Option<app_core::anim::Frame>,
    pub keyboard_note: Option<String>,
    /// Another program holds it, so nothing sent to it arrives.
    pub keyboard_missing: bool,
    pub profiles: Vec<String>,
    /// (Redragon, Logitech) connected.
    pub devices: (bool, bool),
    pub battery: BatteryStatus,
    pub battery_report: Option<Report>,
    pub battery_saver_on: bool,
    pub battery_busy: bool,
    /// `None` when the firmware variable cannot be read.
    pub bios: Option<BiosSettings>,
    pub bios_busy: bool,
    /// The root helper that changes the BIOS menu is installed.
    pub oc_menu_helper: bool,
    /// Goes up with every frame the window draws; it stops while hidden.
    pub frames_drawn: u64,
    /// Waiting to be shown once.
    pub messages: Vec<Message>,
    /// Window only: the BIOS menu was changed and the service must re-read it.
    #[serde(skip)]
    pub bios_changed: bool,
    /// EC requests the service has had from this window.
    pub ec_seen: u64,
}

/// A frame's keys are pairs, which JSON cannot use as names.
mod frame_as_list {
    use app_core::anim::Frame;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    type Entry = ((u8, u8), (u8, u8, u8));

    pub fn serialize<S: Serializer>(frame: &Option<Frame>, serializer: S) -> Result<S::Ok, S::Error> {
        let list: Option<Vec<Entry>> =
            frame.as_ref().map(|frame| frame.iter().map(|(&key, &colour)| (key, colour)).collect());
        list.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Frame>, D::Error> {
        let list = Option::<Vec<Entry>>::deserialize(deserializer)?;
        Ok(list.map(|list| list.into_iter().collect()))
    }
}
