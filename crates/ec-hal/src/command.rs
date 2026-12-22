//! What the user can ask the EC to do.

use app_config::limits::{
    CUSTOM_DEFAULT_LIMITS, DEFAULT_TEMPERATURE_LIMIT, GAMING_LIMITS, OFFICE_LIMITS, TURBO_LIMITS,
};

use crate::{FactoryTables, FanSide, FanTable};

/// The vendor's three ready-made modes. "Gaming" is the middle one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReadyMode {
    Office,
    Gaming,
    Turbo,
}

impl ReadyMode {
    pub const ALL: [ReadyMode; 3] = [ReadyMode::Office, ReadyMode::Gaming, ReadyMode::Turbo];

    pub fn name(self) -> &'static str {
        match self {
            ReadyMode::Office => "Office",
            ReadyMode::Gaming => "Gaming",
            ReadyMode::Turbo => "Turbo",
        }
    }

    /// What the screens call the mode. `name` stays the stored identifier
    /// (saved profiles and the mode button use it), so only this differs.
    pub fn label(self) -> &'static str {
        match self {
            ReadyMode::Gaming => "Balanced",
            other => other.name(),
        }
    }

    pub(crate) fn limits(self) -> (u8, u8, u8) {
        match self {
            ReadyMode::Office => OFFICE_LIMITS,
            ReadyMode::Gaming => GAMING_LIMITS,
            ReadyMode::Turbo => TURBO_LIMITS,
        }
    }
}

/// The vendor's three battery protection modes, by the names its app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BatteryMode {
    /// Charges fully.
    HighCapacity,
    Balanced,
    /// Stops earliest; for a laptop that stays plugged in.
    Stationary,
}

impl BatteryMode {
    pub const ALL: [BatteryMode; 3] =
        [BatteryMode::HighCapacity, BatteryMode::Balanced, BatteryMode::Stationary];

    pub fn name(self) -> &'static str {
        match self {
            BatteryMode::HighCapacity => "High capacity",
            BatteryMode::Balanced => "Balanced",
            BatteryMode::Stationary => "Stationary",
        }
    }

    /// Bits 4-5 of the battery byte, as recorded.
    pub(crate) fn bits(self) -> u8 {
        match self {
            BatteryMode::Stationary => 0x20,
            BatteryMode::Balanced => 0x10,
            BatteryMode::HighCapacity => 0x00,
        }
    }
}

/// Custom mode: your own power limits and fan curve.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustomSettings {
    pub pl1_watts: u8,
    pub pl2_watts: u8,
    pub pl4_watts: u8,
    pub table: FanTable,
    /// Tells the EC to use the CPU and GPU curves separately.
    pub separate_fans: bool,
    /// Degrees the CPU is held under; `None` switches the limit off.
    pub temperature_limit: Option<u8>,
    /// How fast the fans change speed; `None` leaves it to the EC.
    pub fan_switch_milliseconds: Option<u16>,
}

impl CustomSettings {
    /// What the vendor app starts custom mode with: its default limits and the
    /// gaming factory table.
    pub fn official_default(tables: &FactoryTables) -> Self {
        let (pl1_watts, pl2_watts, pl4_watts) = CUSTOM_DEFAULT_LIMITS;
        Self::with_limits((pl1_watts, pl2_watts, pl4_watts), tables.gaming)
    }

    /// 100% at every temperature. The EC's own 100% is below what the fans can
    /// do, so such a setup is written with fan boost on.
    pub fn wants_fan_boost(&self) -> bool {
        // With one shared curve the EC follows the CPU's for both fans.
        self.table.is_always_full(FanSide::Cpu)
            && (!self.separate_fans || self.table.is_always_full(FanSide::Gpu))
    }

    /// These power limits and this table, everything else as the vendor starts it.
    pub(crate) fn with_limits((pl1_watts, pl2_watts, pl4_watts): (u8, u8, u8), table: FanTable) -> Self {
        Self {
            pl1_watts,
            pl2_watts,
            pl4_watts,
            table,
            separate_fans: false,
            temperature_limit: Some(DEFAULT_TEMPERATURE_LIMIT),
            fan_switch_milliseconds: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Command {
    Mode(ReadyMode),
    Custom(Box<CustomSettings>),
    Boost(bool),
    /// A ready mode with its fans never slower than `percent` (1 to 99). Written
    /// as custom mode: in a ready mode the EC ignores a changed fan curve.
    FanFloor { mode: ReadyMode, percent: u8 },
    /// The same floor on the user's own custom curve and limits.
    CustomFloor { settings: Box<CustomSettings>, percent: u8 },
    Battery(BatteryMode),
}

impl Command {
    /// Modes load a fan table; boost and battery changes do not.
    pub fn needs_factory_tables(&self) -> bool {
        matches!(self, Command::Mode(_) | Command::Custom(_)
            | Command::FanFloor { .. } | Command::CustomFloor { .. })
    }
}
