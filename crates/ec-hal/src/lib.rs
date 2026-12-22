//! The embedded controller (EC): the official Control Center's writes, replayed,
//! and the read-only sensors.
//!
//! - `recording` + `sequence`: what a command writes, taken from a recording of
//!   the vendor's service.
//! - `apply`: writing those steps.
//! - `factory`: the EC's own fan tables.
//! - `control`: the one entry point the GUI and command-line tool use.
//! - `state` and `sensors`: reading.

/// Raw `/proc/acpi/call` transport, also used by `battery-hal` for one ACPI method.
pub mod acpi;
mod hotkeys;
mod hotkeys_socket;
mod apply;
mod command;
mod control;
mod error;
pub mod factory;
mod fan_speed;
mod fan_table;
mod floor_move;
mod mailbox;
pub mod model;
mod recording;
mod remembered;
mod sensors;
mod sequence;
mod state;

pub use apply::apply;
pub use command::{BatteryMode, Command, CustomSettings, ReadyMode};
pub use control::{Paths, factory_tables, mode_state, run};
pub use error::EcError;
pub use factory::FactoryTables;
pub use fan_speed::{FAN_SPEED_AUTO, FAN_SPEED_MAX, fan_speed_command};
pub use fan_table::{FanSide, FanTable};
pub use hotkeys::{Hotkey, watch_events, watch_hotkeys};
pub use mailbox::{AcpiMailbox, Mailbox};
pub use remembered::{boost_was_set, custom_was_set, fan_floor_was_set};
pub use sensors::{
    SensorReadings, is_on_ac, mode_from_limits, read_limits, read_sensors,
};
pub use sequence::{Step, build};
pub use state::{ActiveMode, ModeState};
