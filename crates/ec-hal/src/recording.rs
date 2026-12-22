//! The vendor service's own writes, as recorded by `tools/fake-ec`.

use std::collections::HashMap;

use crate::EcError;

const RECORDING: &str = include_str!("../data/vendor_writes.json");

#[derive(Debug, Clone, Copy)]
pub(crate) enum Recording {
    Office,
    Gaming,
    Turbo,
    Custom,
    Boost,
}

impl Recording {
    fn key(self) -> &'static str {
        match self {
            Recording::Office => "office",
            Recording::Gaming => "gaming",
            Recording::Turbo => "turbo",
            Recording::Custom => "custom",
            Recording::Boost => "boost",
        }
    }
}

/// (address, value) in the order the service wrote them.
pub(crate) fn writes(recording: Recording) -> Result<Vec<(u16, u8)>, EcError> {
    let mut all: HashMap<String, Vec<(u16, u8)>> = serde_json::from_str(RECORDING)
        .map_err(|error| EcError::Refused(format!("the built-in recording is damaged: {error}")))?;
    all.remove(recording.key())
        .ok_or_else(|| EcError::Refused(format!("no recording called {}", recording.key())))
}
