//! Lets the main loop finish battery mode cleanly on stop.

use std::sync::atomic::{AtomicBool, Ordering};

/// Set from the `SIGTERM`/`SIGINT` handler, polled by the main loop.
static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn on_terminate(_sig: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

/// Reverts battery mode on a normal stop/restart. Can't help against
/// `SIGKILL`, which is why the restores anchor to hardware values too.
pub(crate) fn install_shutdown_handler() {
    // SAFETY: the handler only performs an atomic store, which is
    // async-signal-safe; it touches no allocator, lock or FILE state.
    unsafe {
        libc::signal(libc::SIGTERM, on_terminate as *const () as libc::sighandler_t);
        libc::signal(libc::SIGINT, on_terminate as *const () as libc::sighandler_t);
    }
}

pub(crate) fn requested() -> bool {
    SHUTDOWN.load(Ordering::SeqCst)
}
