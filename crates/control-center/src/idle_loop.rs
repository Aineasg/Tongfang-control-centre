//! Runs the window's event loop, but lets it sleep while the window is hidden.
//!
//! eframe tells winit to poll (never sleep) when it wants a redraw. A window on
//! another Wayland workspace does not get that redraw, so the loop stays in
//! poll and burns a CPU core. Waiting is safe: a redraw that arrives wakes it.
//! `tools/pretend_desktop.py` tests the window while it is hidden.

use eframe::{AppCreator, EframeWinitApplication, NativeOptions, UserEvent};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::WindowId;

/// The same job as `eframe::run_native`, with the sleeping added.
pub fn run(name: &str, mut options: NativeOptions, creator: AppCreator<'_>) -> eframe::Result<()> {
    // With vsync the drawing call itself waits for the desktop's next frame. A
    // hidden window gets none, so the program froze and was called "not
    // responding". `wait_for_next_frame` paces the drawing instead.
    options.glow_options.vsync = false;
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    let window = eframe::create_native(name, options, creator, &event_loop);
    event_loop.run_app(&mut SleepsWhenIdle { window })?;
    Ok(())
}

/// Call once while drawing: the next redraw then comes when the desktop wants a
/// frame, which for a hidden window is when it is shown again.
pub(crate) fn wait_for_next_frame(frame: &eframe::Frame) {
    if let Some(window) = frame.winit_window() {
        window.pre_present_notify();
    }
}

/// Poll means "do not sleep"; every other choice of eframe's is kept.
fn sleep_instead_of_polling(flow: ControlFlow) -> ControlFlow {
    match flow {
        ControlFlow::Poll => ControlFlow::Wait,
        other => other,
    }
}

struct SleepsWhenIdle<'a> {
    window: EframeWinitApplication<'a>,
}

// A trait is the only way winit lets code sit between it and eframe. Everything
// is passed straight on except the moment before going to sleep.
impl ApplicationHandler<UserEvent> for SleepsWhenIdle<'_> {
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.window.about_to_wait(event_loop);
        event_loop.set_control_flow(sleep_instead_of_polling(event_loop.control_flow()));
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.window.resumed(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.window.window_event(event_loop, id, event);
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.window.new_events(event_loop, cause);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        self.window.user_event(event_loop, event);
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.window.device_event(event_loop, id, event);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.window.suspended(event_loop);
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.window.exiting(event_loop);
    }

    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.window.memory_warning(event_loop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_polling_is_turned_into_sleeping() {
        assert_eq!(sleep_instead_of_polling(ControlFlow::Poll), ControlFlow::Wait);
        assert_eq!(sleep_instead_of_polling(ControlFlow::Wait), ControlFlow::Wait);
        let later = ControlFlow::wait_duration(std::time::Duration::from_secs(1));
        assert_eq!(sleep_instead_of_polling(later), later);
    }
}
