//! The window's state and how it talks to the hardware threads.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui;
use ec_hal::{ActiveMode, Command, FAN_SPEED_AUTO};

use crate::messages::{Cmd, EcRequest, Message, Telemetry};
use crate::pages::{Page, custom::CustomForm, devices::DevicesForm, keyboard::KeyboardForm};
use crate::link::Link;
use crate::protocol::Request;
use crate::theme;

/// How often the service is told that the window is still being drawn.
const DRAWN_EVERY: Duration = Duration::from_millis(500);

/// The state on show and the way to redraw the window.
#[derive(Clone)]
pub(crate) struct Board {
    telemetry: Arc<Mutex<Telemetry>>,
    window: egui::Context,
}

impl Board {
    pub(crate) fn new(telemetry: Arc<Mutex<Telemetry>>, window: egui::Context) -> Self {
        Self { telemetry, window }
    }

    /// A poisoned lock only means a panic was caught; the data is still usable.
    pub(crate) fn lock(&self) -> MutexGuard<'_, Telemetry> {
        self.telemetry.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn redraw(&self) {
        self.window.request_repaint();
    }

    pub(crate) fn say(&self, text: impl Into<String>, is_error: bool) {
        let text = text.into();
        if is_error {
            log::warn!("{text}");
        }
        self.lock().messages.push(Message { text, is_error });
    }
}

pub struct App {
    /// `None` in a preview.
    link: Option<Link>,
    told_drawn_at: Option<Instant>,
    pub(crate) board: Board,
    /// This frame's copy of what the hardware threads published.
    pub(crate) view: Telemetry,
    pub(crate) page: Page,
    pub(crate) toast: Option<(Message, Instant)>,
    pub(crate) keyboard: KeyboardForm,
    pub(crate) custom: CustomForm,
    pub(crate) devices: DevicesForm,
    /// Where the fan slider is being dragged to, before it is let go.
    pub(crate) fan_drag: Option<u8>,
    /// Asked for and not yet confirmed; shown at once so controls do not lag.
    pub(crate) wanted_fan: Option<u8>,
    pub(crate) wanted_mode: Option<ActiveMode>,
    pub(crate) battery_config: battery_hal::Config,
    pub(crate) battery_allowed: battery_hal::Allowed,
}

impl App {
    fn without_hardware(context: &egui::Context, telemetry: Telemetry) -> Self {
        theme::apply(context);
        let board = Board::new(Arc::new(Mutex::new(telemetry)), context.clone());
        Self {
            link: None,
            told_drawn_at: None,
            board,
            view: Telemetry::default(),
            page: Page::Performance,
            toast: None,
            keyboard: KeyboardForm::default(),
            custom: CustomForm::default(),
            devices: DevicesForm::default(),
            fan_drag: None,
            wanted_fan: None,
            wanted_mode: None,
            battery_config: battery_hal::Config::default(),
            battery_allowed: battery_hal::Allowed::everything(),
        }
    }

    pub fn start(context: &egui::Context) -> std::io::Result<Self> {
        let mut app = Self::without_hardware(context, Telemetry::default());
        app.battery_allowed = battery_hal::Allowed::detect();
        app.link = Some(Link::start(app.board.clone())?);
        Ok(app)
    }

    /// Shows made-up readings and never touches hardware; for screenshots.
    pub fn preview(context: &egui::Context, telemetry: Telemetry, page: &str) -> Self {
        let mut app = Self::without_hardware(context, telemetry);
        app.page = Page::from_name(page);
        app
    }

    pub(crate) fn send(&self, command: Cmd) {
        if let Some(link) = &self.link {
            link.send(Request::Command(command));
        }
    }

    /// The BIOS menu is changed from here: its password prompt belongs to this
    /// desktop session, which the background service is not part of.
    pub(crate) fn set_oc_menu(&self, shown: bool) {
        if self.link.is_none() {
            return;
        }
        let board = self.board.clone();
        std::thread::spawn(move || {
            match app_core::set_oc_menu(shown) {
                Ok(()) => board.say("Done. Restart to see it in BIOS setup.", false),
                Err(error) => board.say(format!("BIOS menu: {error}"), true),
            }
            board.lock().bios_changed = true;
            board.redraw();
        });
    }

    /// Never refused while busy: the EC thread keeps only the newest request.
    pub(crate) fn send_ec(&mut self, request: EcRequest) {
        match &request {
            EcRequest::Write(Command::Mode(mode)) => {
                self.wanted_mode = Some(ActiveMode::Ready(*mode));
                self.wanted_fan = Some(FAN_SPEED_AUTO);
            }
            EcRequest::Write(Command::Custom(_))
            | EcRequest::ApplyCustom { .. }
            | EcRequest::ApplySelected => {
                self.wanted_mode = Some(ActiveMode::Custom);
                self.wanted_fan = Some(FAN_SPEED_AUTO);
            }
            EcRequest::FanSpeed(percent) => self.wanted_fan = Some(*percent),
            _ => {}
        }
        let Some(link) = &self.link else { return };
        self.board.lock().queued += 1;
        link.send(Request::Ec(request));
        self.board.redraw();
    }

    pub(crate) fn sync_from_service(&mut self) {
        if let Some(link) = &self.link
            && self.told_drawn_at.is_none_or(|at| at.elapsed() >= DRAWN_EVERY)
        {
            self.told_drawn_at = Some(Instant::now());
            link.send(Request::Drawn);
        }
        let mut messages = {
            let mut telemetry = self.board.lock();
            telemetry.frames_drawn += 1;
            let messages = std::mem::take(&mut telemetry.messages);
            self.view = telemetry.clone();
            // Still on the way to the service: keep showing what was asked for.
            if let Some(link) = &self.link {
                self.view.queued += link.not_yet_seen(self.view.ec_seen) as usize;
            }
            messages
        };
        // One at a time: an error matters more than a later success.
        let newest_error = messages.iter().rposition(|message| message.is_error);
        let chosen = match newest_error {
            Some(index) => Some(messages.swap_remove(index)),
            None => messages.pop(),
        };
        if let Some(message) = chosen {
            self.toast = Some((message, Instant::now()));
        }
        if std::mem::take(&mut self.board.lock().bios_changed) {
            self.send(Cmd::RefreshBios);
        }
        if self.view.queued == 0 {
            self.wanted_fan = None;
            self.wanted_mode = None;
        }
        self.custom.follow(&self.view);
        self.keyboard.follow(&self.view);
    }
}
