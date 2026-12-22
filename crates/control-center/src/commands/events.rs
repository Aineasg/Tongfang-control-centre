//! `events`: prints each hotkey notification as it arrives, to find out what a
//! key sends. With `--codes` it also asks the firmware which key it was.

pub(crate) fn run(with_codes: bool) {
    println!("Press keys; Ctrl+C ends.");
    let result = ec_hal::watch_events(with_codes, &mut |line| println!("{line}"));
    if let Err(error) = result {
        eprintln!("cannot watch the events: {error}");
        std::process::exit(1);
    }
}
