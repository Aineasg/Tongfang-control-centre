//! Mirrors the EC's active mode onto power-profiles-daemon, and enforces a
//! power-saving state while on battery.
//!
//! Runs as a thread of the service. Needs `control-center-hw-perms.service`
//! to have made the sysfs files it writes non-root — see `system/README.md`.
//!
//! ## One source: the power limits in force
//!
//! `0x6A/0x6B` (EC `0x046A/0x046B`) are PL1/PL2 as they apply right now, so
//! they follow the mode however it was set. `0x8D` used to be read as "the
//! mode byte"; it is the EC mailbox's data register and holds whatever the
//! last EC call carried, which made the profile jump around whenever any
//! tool talked to the EC.
//!
//! Reads use `pread` at fixed offsets, never the whole window:
//! a full 256-byte read costs ~223ms (the `ec_sys` debugfs handler
//! busy-waits per byte) versus ~1ms for the 3 bytes needed here. A change
//! must read identical twice before it's acted on, so a torn read can't
//! flap the profile.
//!
//! ## Other sources of change
//!
//! Anything else can call `powerprofilesctl` too — the shell's own power
//! menu, most often. A slow pass (`RECONCILE_INTERVAL`) compares the live
//! profile against the one last applied here and **adopts** a mismatch
//! rather than overwriting it; forcing it back instead meant a profile
//! picked in the shell got silently reverted seconds later.
//!
//! It compares against the last *applied* profile rather than re-deriving
//! one from EC state: re-deriving would "correct" away a profile picked in
//! the shell while the EC had not changed.
//!
//! ## Battery mode
//!
//! `power-saver` alone is only an EPP hint to the CPU governor on this
//! system (`intel_pstate`, no real `PlatformDriver`), so it can still
//! turbo. On battery this also caps `scaling_max_freq`, takes most cores
//! offline, drops the panel to `BATTERY_REFRESH_HZ`, sets PCIe ASPM to
//! `powersave` and shortens the audio codec's idle timeout. EC-driven mode
//! changes are ignored entirely until AC returns.
//!
//! No GPU tuning: the dGPU powers itself down when unused.
//!
//! ## Restoring without corrupting
//!
//! Record-what-you-overwrote breaks here: if the daemon is killed while on
//! battery, the next run records the *battery* values as the originals and
//! restores to those forever. So where a setting has a fixed hardware
//! "off" value, restore targets that instead — `cpuinfo_max_freq`, the
//! panel's highest advertised mode. ASPM and the audio timeout have no
//! such anchor, so they fall back to a known default if the captured value
//! is already the battery one (`capture_restore_value`), with
//! `install_shutdown_handler` covering the ordinary restart case.
mod ac_debounce;
mod awaited;
mod battery_mode;
mod button_fallback;
mod cpu;
mod display;
mod ec_watch;
mod in_force;
mod profiles_daemon;
pub(crate) mod shutdown;
mod syncer;
mod sysfs_settings;

use std::fs::File;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::news::News;

/// For changes this program did not make: about twice this before acting,
/// because a change is read twice. Its own arrive as `News`, at once.
const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// `None` when this machine has no readable EC window. The thread ends, undoing
/// battery mode, once shutdown is requested.
pub(crate) fn spawn(
    button_is_ours: bool,
    news: Sender<News>,
    heard: Receiver<News>,
) -> std::io::Result<Option<JoinHandle<()>>> {
    let ec_io = match File::open(ec_watch::EC_SYS_IO_PATH) {
        Ok(file) => file,
        Err(error) => {
            log::error!("not following the EC: cannot open {}: {error}", ec_watch::EC_SYS_IO_PATH);
            return Ok(None);
        }
    };
    let mut syncer = syncer::Syncer::new(ec_io, news);
    syncer.button_is_ours = button_is_ours;
    let thread = std::thread::Builder::new().name("power".into()).spawn(move || {
        syncer.tick();
        while !shutdown::requested() {
            match heard.recv_timeout(POLL_INTERVAL) {
                Ok(news) => syncer.hear(news),
                Err(RecvTimeoutError::Timeout) => syncer.tick(),
                // The syncer keeps a sender, so this cannot happen; never spin on it.
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        syncer.finish();
    })?;
    Ok(Some(thread))
}
