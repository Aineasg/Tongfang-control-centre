//! Which laptops the EC and firmware values were recorded on.

/// Add a model here only after its vendor Control Center's values were compared
/// with `ec_map` and `vendor_writes.json` (user, 2026-12-20).
pub const TESTED_MODELS: &[&str] = &["X6RP57TW"];

pub const DMI_PRODUCT_NAME_PATH: &str = "/sys/class/dmi/id/product_name";
