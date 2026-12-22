//! Steps the Redragon keyboard through two effects and back to plain red.

use std::thread::sleep;
use std::time::Duration;

const LOOK_TIME: Duration = Duration::from_secs(3);
const SPECTRUM_CYCLE: usize = 2;
const BREATHING: usize = 1;

fn main() {
    let mut app = app_core::AppState::new();
    println!("redragon connected: {}", app.redragon_connected());
    println!("-> Spectrum Cycle");
    app.set_redragon_effect(SPECTRUM_CYCLE, 50);
    sleep(LOOK_TIME);
    println!("-> Breathing");
    app.set_redragon_effect(BREATHING, 50);
    sleep(LOOK_TIME);
    println!("-> back to static red");
    app.set_redragon_color(255, 0, 0);
}
