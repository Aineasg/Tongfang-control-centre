//! Writes a list of steps to the EC.

use std::collections::HashMap;

use crate::{EcError, Mailbox, Step};

/// Write every step in order, unchanged values included, as the vendor app does.
/// `progress` is told (writes done, writes in total).
pub fn apply(
    mailbox: &mut dyn Mailbox,
    steps: &[Step],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), EcError> {
    // What each address holds now, so a shared byte is read at most once.
    let mut known: HashMap<u16, u8> = HashMap::new();
    for (index, step) in steps.iter().enumerate() {
        let value = if step.mask == 0xFF {
            step.value
        } else {
            let current = match known.get(&step.address) {
                Some(&value) => value,
                None => mailbox.read(step.address)?,
            };
            (current & !step.mask) | (step.value & step.mask)
        };
        mailbox.write(step.address, value)?;
        known.insert(step.address, value);
        progress(index + 1, steps.len());
    }
    Ok(())
}
