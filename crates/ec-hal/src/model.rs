//! Refuses controller and firmware writes on a laptop they were not recorded on:
//! another model may use the same registers for something else.

use app_config::model::{DMI_PRODUCT_NAME_PATH, TESTED_MODELS};

use crate::EcError;

fn check(product_name: Option<&str>) -> Result<(), EcError> {
    let name = product_name.map(str::trim).unwrap_or("unknown");
    if TESTED_MODELS.contains(&name) {
        return Ok(());
    }
    Err(EcError::UntestedModel(name.to_string()))
}

/// An unreadable name counts as untested: no write is the safe side.
pub fn check_this_machine() -> Result<(), EcError> {
    check(std::fs::read_to_string(DMI_PRODUCT_NAME_PATH).ok().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_listed_model_passes() {
        assert!(check(Some("X6RP57TW\n")).is_ok());
        let refused = check(Some("X6XX99XX")).expect_err("unlisted");
        assert!(refused.to_string().contains("X6XX99XX"), "{refused}");
    }

    #[test]
    fn an_unreadable_name_is_refused() {
        assert!(check(None).is_err());
    }
}
