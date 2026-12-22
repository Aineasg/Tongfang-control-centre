//! Everything that can go wrong while talking to the EC.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum EcError {
    #[error("acpi_call is not loaded (a locked-down kernel such as cachyos-eac refuses it)")]
    AcpiUnavailable,
    #[error("this laptop model ({0}) is not tested, so nothing is written to its controller or firmware")]
    UntestedModel(String),
    #[error("the EC gave an unreadable answer: {0}")]
    ParseResponse(String),
    #[error("sudo failed: {0}")]
    SudoFailed(String),
    #[error("refused: {0}")]
    Refused(String),
    #[error("factory fan tables: {0}")]
    FactoryTables(String),
    #[error("another change is still being written to the EC")]
    Busy,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
