//! The EC's factory fan tables: asked for the way the vendor service does, and
//! kept in the database so they are only asked for once.

use std::collections::BTreeMap;
use std::thread::sleep;
use std::time::Duration;

use app_config::ec_map::{
    APP_PRESENT, FAN_TABLE_CONTROL, FAN_TABLE_LENGTH, FAN_TABLE_ON_BIT, FAN_TABLE_START, SERVICE_START_WRITES,
    TABLE_REQUEST_NUMBER, TABLE_REQUEST_PASSWORD, TABLE_REQUEST_PASSWORD_HIGH,
    TABLE_REQUEST_PASSWORD_LOW,
};
use app_config::limits::{TABLE_ANSWER_TRIES, TABLE_ANSWER_WAIT_MILLISECONDS};

use store::Db;

use crate::{EcError, FanTable, Mailbox, ReadyMode};

/// The numbers the EC knows its tables by.
const TURBO_NUMBER: u8 = 1;
const GAMING_NUMBER: u8 = 2;
const OFFICE_NUMBER: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FactoryTables {
    pub turbo: FanTable,
    pub gaming: FanTable,
    pub office: FanTable,
}

impl FactoryTables {
    pub fn for_mode(&self, mode: ReadyMode) -> &FanTable {
        match mode {
            ReadyMode::Office => &self.office,
            ReadyMode::Gaming => &self.gaming,
            ReadyMode::Turbo => &self.turbo,
        }
    }
}

/// Ask for all three tables. The EC copies each one over the live table, so a
/// live table is switched off meanwhile and put back afterwards, also on failure.
pub fn read_all(mailbox: &mut dyn Mailbox) -> Result<FactoryTables, EcError> {
    let control = mailbox.read(FAN_TABLE_CONTROL)?;
    let present = mailbox.read(APP_PRESENT)?;
    let table_is_on = control & FAN_TABLE_ON_BIT != 0;
    let mut live = Vec::new();
    if table_is_on {
        for address in table_addresses() {
            live.push((address, mailbox.read(address)?));
        }
        mailbox.write(FAN_TABLE_CONTROL, control & !FAN_TABLE_ON_BIT)?;
    }
    let tables = request_all(mailbox);
    // The start writes change who the EC thinks is in charge.
    mailbox.write(APP_PRESENT, present)?;
    if table_is_on {
        for (address, value) in live {
            mailbox.write(address, value)?;
        }
        mailbox.write(FAN_TABLE_CONTROL, control)?;
    }
    tables
}

fn request_all(mailbox: &mut dyn Mailbox) -> Result<FactoryTables, EcError> {
    for (address, value) in SERVICE_START_WRITES {
        mailbox.write(address, value)?;
    }
    // The service asks in this order.
    let gaming = request(mailbox, GAMING_NUMBER)?;
    let office = request(mailbox, OFFICE_NUMBER)?;
    let turbo = request(mailbox, TURBO_NUMBER)?;
    Ok(FactoryTables { turbo, gaming, office })
}

fn table_addresses() -> std::ops::Range<u16> {
    FAN_TABLE_START..FAN_TABLE_START + FAN_TABLE_LENGTH as u16
}

/// One table. The EC shows it has answered by overwriting the password.
fn request(mailbox: &mut dyn Mailbox, number: u8) -> Result<FanTable, EcError> {
    let (low, high) = TABLE_REQUEST_PASSWORD;
    mailbox.write(TABLE_REQUEST_NUMBER, number)?;
    mailbox.write(TABLE_REQUEST_PASSWORD_LOW, low)?;
    mailbox.write(TABLE_REQUEST_PASSWORD_HIGH, high)?;
    for _ in 0..TABLE_ANSWER_TRIES {
        let still_low = mailbox.read(TABLE_REQUEST_PASSWORD_LOW)?;
        let still_high = mailbox.read(TABLE_REQUEST_PASSWORD_HIGH)?;
        if (still_low, still_high) != (low, high) {
            return read_table(mailbox);
        }
        sleep(Duration::from_millis(TABLE_ANSWER_WAIT_MILLISECONDS));
    }
    Err(EcError::FactoryTables(format!("the EC did not hand out table {number}")))
}

fn read_table(mailbox: &mut dyn Mailbox) -> Result<FanTable, EcError> {
    let mut bytes = [0_u8; FAN_TABLE_LENGTH];
    for (address, byte) in (FAN_TABLE_START..).zip(bytes.iter_mut()) {
        *byte = mailbox.read(address)?;
    }
    let table = FanTable::from_bytes(bytes);
    table.check_believable()?;
    Ok(table)
}

/// Their name in the database.
const NAME: &str = "factory_tables";

/// The saved text maps a table number to (address, value) pairs.
type Listed = BTreeMap<u8, Vec<(u16, u8)>>;

pub fn save(tables: &FactoryTables, db: &Db) -> Result<(), EcError> {
    let numbered = [
        (TURBO_NUMBER, tables.turbo),
        (GAMING_NUMBER, tables.gaming),
        (OFFICE_NUMBER, tables.office),
    ];
    let mut listed = Listed::new();
    for (number, table) in numbered {
        listed.insert(number, table_addresses().map(|address| (address, table.byte(address))).collect());
    }
    let text = serde_json::to_string(&listed)
        .map_err(|error| EcError::FactoryTables(error.to_string()))?;
    db.write(NAME, &text)?;
    Ok(())
}

/// `None` when they were never saved.
pub fn load(db: &Db) -> Result<Option<FactoryTables>, EcError> {
    let Some(text) = db.read(NAME)? else {
        return Ok(None);
    };
    let listed: Listed = serde_json::from_str(&text)
        .map_err(|error| EcError::FactoryTables(format!("the saved tables are damaged: {error}")))?;
    let turbo = listed_table(&listed, TURBO_NUMBER)?;
    let gaming = listed_table(&listed, GAMING_NUMBER)?;
    let office = listed_table(&listed, OFFICE_NUMBER)?;
    Ok(Some(FactoryTables { turbo, gaming, office }))
}

fn listed_table(listed: &Listed, number: u8) -> Result<FanTable, EcError> {
    let pairs = listed
        .get(&number)
        .ok_or_else(|| EcError::FactoryTables(format!("table {number} is missing from the saved copy")))?;
    let mut bytes = [0_u8; FAN_TABLE_LENGTH];
    for &(address, value) in pairs {
        let offset = usize::from(address).wrapping_sub(usize::from(FAN_TABLE_START));
        match bytes.get_mut(offset) {
            Some(byte) => *byte = value,
            None => return Err(EcError::FactoryTables(format!("address {address:#06x} is not in a table"))),
        }
    }
    let table = FanTable::from_bytes(bytes);
    table.check_believable()?;
    Ok(table)
}
