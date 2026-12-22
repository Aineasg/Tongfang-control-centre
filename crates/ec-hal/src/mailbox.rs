//! One EC register at a time, through the firmware's `INOU` methods: the EC's
//! RAM mapped into memory, which the vendor's Windows driver and the kernel's
//! `uniwill-laptop` driver use too.
//!
//! The other door, `\\_SB.AMW0.WMBC`, sleeps 60 ms inside the firmware for
//! every write, so a mode change took most of a minute.

use std::thread::sleep;
use std::time::Duration;

use app_config::ec_map::{EC_RAM_ADDRESS, EC_RAM_LENGTH};
use app_config::limits::EC_PAUSE_MILLISECONDS;

use crate::{EcError, acpi};

// A trait so every write sequence can be tested against a pretend EC.
pub trait Mailbox {
    fn read(&mut self, address: u16) -> Result<u8, EcError>;
    fn write(&mut self, address: u16, value: u8) -> Result<(), EcError>;
}

/// The real EC.
pub struct AcpiMailbox;

impl Mailbox for AcpiMailbox {
    fn read(&mut self, address: u16) -> Result<u8, EcError> {
        let reply = acpi::acpi_call_raw(&read_command(address)?)?;
        sleep(Duration::from_millis(EC_PAUSE_MILLISECONDS));
        parse_byte(&reply)
    }

    fn write(&mut self, address: u16, value: u8) -> Result<(), EcError> {
        let reply = acpi::acpi_call_raw(&write_command(address, value)?)?;
        sleep(Duration::from_millis(EC_PAUSE_MILLISECONDS));
        // MMRW answers a write with a number that means nothing; an error is text.
        parse_number(&reply)?;
        Ok(())
    }
}

/// MMRW reaches any physical address, so only the EC's own page gets through.
fn check_address(address: u16) -> Result<(), EcError> {
    if address < EC_RAM_LENGTH {
        return Ok(());
    }
    Err(EcError::Refused(format!("{address:#06x} is not an EC address")))
}

fn read_command(address: u16) -> Result<String, EcError> {
    check_address(address)?;
    Ok(format!("\\_SB.INOU.ECRR {address:#x}"))
}

/// `MMRW(address, 1 = write, 0 = one byte, value)` is what `ECRW` calls. `ECRW`
/// itself returns nothing, and `acpi_call` follows a null pointer then.
fn write_command(address: u16, value: u8) -> Result<String, EcError> {
    check_address(address)?;
    let physical = EC_RAM_ADDRESS + u32::from(address);
    Ok(format!("\\_SB.INOU.MMRW {physical:#x} 0x1 0x0 {value:#x}"))
}

/// `acpi_call` answers with `0x..`, or with a sentence when it failed.
fn parse_number(reply: &str) -> Result<u64, EcError> {
    let text = reply.trim_end_matches('\0').trim();
    let number = text.strip_prefix("0x").and_then(|digits| u64::from_str_radix(digits, 16).ok());
    number.ok_or_else(|| EcError::ParseResponse(format!("acpi_call returned {text:?}")))
}

fn parse_byte(reply: &str) -> Result<u8, EcError> {
    let number = parse_number(reply)?;
    u8::try_from(number).map_err(|_| EcError::ParseResponse(format!("{number:#x} is not one byte")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_asks_ecrr() {
        assert_eq!(read_command(0x0751).expect("command"), "\\_SB.INOU.ECRR 0x751");
    }

    /// Not ECRW: it returns nothing, and acpi_call crashes on that.
    #[test]
    fn a_write_uses_the_method_under_ecrw_that_returns_a_value() {
        let command = write_command(0x0751, 0xA0).expect("command");
        assert_eq!(command, "\\_SB.INOU.MMRW 0xfe410751 0x1 0x0 0xa0");
    }

    /// MMRW writes physical memory, so the address must stay in the EC's page.
    #[test]
    fn addresses_outside_the_ec_window_are_refused() {
        assert!(read_command(0x1000).is_err());
        assert!(write_command(0x1000, 0).is_err());
    }

    #[test]
    fn only_a_single_byte_is_a_read_value() {
        assert_eq!(parse_byte("0x2d\0").expect("byte"), 0x2D);
        for bad in ["0xfffffffe", "Error: AE_NOT_FOUND", "not called", ""] {
            assert!(parse_byte(bad).is_err(), "{bad:?}");
        }
    }
}
