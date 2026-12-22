//! The 96-byte fan table the EC follows: two fans, 16 steps each.
//!
//! For each fan: 16 "speed up at" temperatures, then 15 "slow down at"
//! temperatures, then 16 duties stored as percent times two. Step 0 is below the
//! first temperature; step N starts at temperature N-1.

use app_config::ec_map::{FAN_TABLE_LENGTH, FAN_TABLE_START};
use app_config::limits::{
    EDITABLE_CURVE_STEPS, FIRST_STEP_TEMPERATURES, MINIMUM_HOTTEST_DUTY_PERCENT,
};

use crate::EcError;

pub const STEPS: usize = 16;
const DUTY_OFFSET: usize = 0x20;
const SECOND_FAN_OFFSET: usize = 0x30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanSide {
    Cpu,
    Gpu,
}

impl FanSide {
    fn offset(self) -> usize {
        match self {
            FanSide::Cpu => 0,
            FanSide::Gpu => SECOND_FAN_OFFSET,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
// serde has no support for arrays this long, so it goes as a list.
#[serde(into = "Vec<u8>", try_from = "Vec<u8>")]
pub struct FanTable {
    bytes: [u8; FAN_TABLE_LENGTH],
}

impl From<FanTable> for Vec<u8> {
    fn from(table: FanTable) -> Self {
        table.bytes.to_vec()
    }
}

impl TryFrom<Vec<u8>> for FanTable {
    type Error = String;

    fn try_from(bytes: Vec<u8>) -> Result<Self, Self::Error> {
        let length = bytes.len();
        let bytes = bytes.try_into().map_err(|_| format!("a fan table is not {length} bytes"))?;
        Ok(Self { bytes })
    }
}

impl FanTable {
    pub fn from_bytes(bytes: [u8; FAN_TABLE_LENGTH]) -> Self {
        Self { bytes }
    }

    /// The byte the table holds for an EC address; 0 outside the table.
    pub fn byte(&self, address: u16) -> u8 {
        let offset = usize::from(address).checked_sub(usize::from(FAN_TABLE_START));
        offset.and_then(|offset| self.bytes.get(offset)).copied().unwrap_or(0)
    }

    /// The temperature at which `step` (1 to 15) begins.
    pub fn step_temperature(&self, side: FanSide, step: usize) -> u8 {
        let slot = step.clamp(1, STEPS) - 1;
        self.bytes[side.offset() + slot]
    }

    pub fn duty_percent(&self, side: FanSide, step: usize) -> u8 {
        let slot = step.min(STEPS - 1);
        self.bytes[side.offset() + DUTY_OFFSET + slot] / 2
    }

    pub fn set_duty_percent(&mut self, side: FanSide, step: usize, percent: u8) -> Result<(), EcError> {
        if step >= STEPS || percent > 100 {
            return Err(EcError::Refused(format!("no fan step {step} at {percent}%")));
        }
        self.bytes[side.offset() + DUTY_OFFSET + step] = percent * 2;
        Ok(())
    }

    /// 100% at every step a curve uses; the ones after are never reached.
    pub(crate) fn is_always_full(&self, side: FanSide) -> bool {
        (0..EDITABLE_CURVE_STEPS).all(|step| self.duty_percent(side, step) == 100)
    }

    /// Where the 32 duty bytes live, CPU then GPU.
    pub(crate) fn duty_addresses(&self) -> Vec<u16> {
        let mut addresses = Vec::new();
        for side in [FanSide::Cpu, FanSide::Gpu] {
            let start = FAN_TABLE_START + (side.offset() + DUTY_OFFSET) as u16;
            addresses.extend(start..start + STEPS as u16);
        }
        addresses
    }

    /// The same curve with no duty under `percent`, so never slower than before.
    pub fn with_minimum_percent(&self, percent: u8) -> FanTable {
        let lowest = percent.min(100) * 2;
        let mut floored = *self;
        for side in [FanSide::Cpu, FanSide::Gpu] {
            let start = side.offset() + DUTY_OFFSET;
            for duty in &mut floored.bytes[start..start + STEPS] {
                *duty = (*duty).max(lowest);
            }
        }
        floored
    }

    /// Whether these bytes look like a real table and not zeros or noise.
    pub fn check_believable(&self) -> Result<(), EcError> {
        let (lowest, highest) = FIRST_STEP_TEMPERATURES;
        for side in [FanSide::Cpu, FanSide::Gpu] {
            let top = (0..STEPS).map(|step| self.duty_percent(side, step)).max().unwrap_or(0);
            let first = self.step_temperature(side, 1);
            if top < MINIMUM_HOTTEST_DUTY_PERCENT || first < lowest || first > highest {
                return Err(EcError::FactoryTables("the bytes are not a believable table".into()));
            }
        }
        Ok(())
    }

    /// The rules for a curve a person edited: it never slows down as it gets
    /// hotter, and it reaches a safe speed at the top.
    pub fn check_curve(&self) -> Result<(), EcError> {
        for side in [FanSide::Cpu, FanSide::Gpu] {
            for step in 1..EDITABLE_CURVE_STEPS {
                if self.duty_percent(side, step) < self.duty_percent(side, step - 1) {
                    return Err(EcError::Refused(format!(
                        "the {side:?} fan would slow down when getting hotter (step {step})"
                    )));
                }
            }
            if self.duty_percent(side, EDITABLE_CURVE_STEPS - 1) < MINIMUM_HOTTEST_DUTY_PERCENT {
                return Err(EcError::Refused(format!(
                    "the {side:?} fan must reach {MINIMUM_HOTTEST_DUTY_PERCENT}% when hottest"
                )));
            }
        }
        Ok(())
    }
}
