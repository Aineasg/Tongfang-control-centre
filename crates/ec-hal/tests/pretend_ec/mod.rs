//! A pretend EC: remembers every byte and hands out made-up factory tables.

use std::collections::HashMap;

use ec_hal::{EcError, FactoryTables, FanTable, Mailbox};

pub struct PretendEc {
    values: HashMap<u16, u8>,
    pub writes: Vec<(u16, u8)>,
    /// False imitates an EC that ignores the factory table request.
    pub answers: bool,
}

/// A believable table that differs per factory number in its first temperature.
fn made_up_table(number: u8) -> FanTable {
    let mut bytes = [0xFF_u8; 0x60];
    for base in [0x00, 0x30] {
        for slot in 0..10 {
            bytes[base + slot] = 48 + number + 4 * slot as u8;
        }
        for slot in 0..16 {
            bytes[base + 0x20 + slot] = (slot as u8 * 10).min(100) * 2;
        }
    }
    FanTable::from_bytes(bytes)
}

// Not every test file that shares this module needs it.
#[allow(dead_code)]
pub fn made_up_tables() -> FactoryTables {
    FactoryTables { turbo: made_up_table(1), gaming: made_up_table(2), office: made_up_table(3) }
}

impl PretendEc {
    pub fn new() -> Self {
        Self { values: HashMap::new(), writes: Vec::new(), answers: true }
    }

    pub fn value(&self, address: u16) -> u8 {
        self.values.get(&address).copied().unwrap_or(0)
    }

    pub fn set(&mut self, address: u16, value: u8) {
        self.values.insert(address, value);
    }

    fn copy_factory_table(&mut self) {
        let table = made_up_table(self.value(0x0F5F));
        for address in 0x0F00..0x0F60 {
            self.set(address, table.byte(address));
        }
    }
}

impl Mailbox for PretendEc {
    fn read(&mut self, address: u16) -> Result<u8, EcError> {
        Ok(self.value(address))
    }

    fn write(&mut self, address: u16, value: u8) -> Result<(), EcError> {
        self.writes.push((address, value));
        self.set(address, value);
        if self.answers && address == 0x0F5E && value == 0xC9 && self.value(0x0F5D) == 0xFD {
            self.copy_factory_table();
        }
        Ok(())
    }
}
