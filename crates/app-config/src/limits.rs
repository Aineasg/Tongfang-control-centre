//! Safety limits and timing for EC writes.

/// Pause after every EC register access. The vendor's software sleeps up to 6 ms
/// there (noted in the kernel's `uniwill-laptop` driver); 1 ms was chosen on
/// 12-19 after trying it. If the laptop ever powers off during a change, go back to 6.
pub const EC_PAUSE_MILLISECONDS: u64 = 1;

/// The saved profiles the mode button applies after Turbo, by name (any case).
pub const BUTTON_PROFILE_ON_MAINS: &str = "Gaming";
pub const BUTTON_PROFILE_ON_BATTERY: &str = "Battery_Mode";
/// How often the service takes the button back, should a sleep have reset it.
pub const BUTTON_RECLAIM_SECONDS: u64 = 10;

// Watts. The highest values are Turbo mode's, from the vendor's profile files.
pub const PL1_RANGE: (u8, u8) = (35, 145);
pub const PL2_RANGE: (u8, u8) = (45, 145);
pub const PL4_RANGE: (u8, u8) = (55, 145);
/// Custom mode's own defaults in the vendor app: PL1, PL2, PL4.
pub const CUSTOM_DEFAULT_LIMITS: (u8, u8, u8) = (75, 85, 100);

/// The CPU's maximum (TjMax), which the temperature limit counts down from.
pub const CPU_MAXIMUM_CELSIUS: u8 = 100;
/// Ends of the vendor app's temperature limit slider on this Intel platform.
pub const TEMPERATURE_LIMIT_RANGE: (u8, u8) = (75, 95);
/// The vendor's custom default, as recorded.
pub const DEFAULT_TEMPERATURE_LIMIT: u8 = 95;
/// Fan switch speed, milliseconds per 0.5%. 100 is the vendor slider's left end;
/// 700 is the highest value the vendor service was recorded writing.
pub const FAN_SWITCH_RANGE: (u16, u16) = (100, 700);
pub const FAN_SWITCH_STEP_MILLISECONDS: u16 = 100;

/// Saved custom setups, like the vendor app's list, and the longest name one takes.
pub const CUSTOM_SLOTS: usize = 5;
pub const LONGEST_SLOT_NAME: usize = 30;

/// Fan curve steps the editor changes. Step 0 is "below the first temperature".
pub const EDITABLE_CURVE_STEPS: usize = 11;
/// The hottest editable step must run the fans at least this fast, in percent.
pub const MINIMUM_HOTTEST_DUTY_PERCENT: u8 = 50;
/// A real table's first temperature step, in degrees, is inside this range.
pub const FIRST_STEP_TEMPERATURES: (u8, u8) = (30, 89);
/// How often, and how far apart, to check whether the EC has handed out a
/// factory table: five seconds in all, the vendor service's own time-out.
pub const TABLE_ANSWER_TRIES: usize = 100;
pub const TABLE_ANSWER_WAIT_MILLISECONDS: u64 = 50;

/// (PL1, PL2, PL4) watts for a ready mode written as custom mode, which the fan
/// slider does. PL1/PL2 are what the EC shows in that mode. PL4 is not readable
/// there: 100 is the vendor's custom default, turbo's must be at least its PL2.
pub const OFFICE_LIMITS: (u8, u8, u8) = (45, 45, 100);
pub const GAMING_LIMITS: (u8, u8, u8) = CUSTOM_DEFAULT_LIMITS;
pub const TURBO_LIMITS: (u8, u8, u8) = (145, 145, 145);

/// How fast the fans move to a new slider speed: the vendor's "fan switch
/// speed". 100 ms is the fastest in the vendor app's own profile files.
pub const SLIDER_FAN_SWITCH_MILLISECONDS: u16 = 100;
