//! What goes with a mode change outside the EC: the popup and system profile when
//! it starts, the GPU offsets when it is written.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use app_core::EcDesk;
use ec_hal::{ActiveMode, Command, ReadyMode};

use crate::news::News;
use crate::notice::InForce;
use crate::service::gpu_worker::GpuRequest;

/// The EC reports a new mode's limits up to about a second after the write.
/// Until then a second press must go by what was written, or it is lost.
const LIMITS_FOLLOW_WITHIN: Duration = Duration::from_secs(2);

pub(crate) struct ModeChange {
    news: Sender<News>,
    gpu: Sender<GpuRequest>,
    written: Option<(ActiveMode, Instant)>,
}

impl ModeChange {
    pub(crate) fn new(news: Sender<News>, gpu: Sender<GpuRequest>) -> Self {
        Self { news, gpu, written: None }
    }

    /// Call just before the EC write.
    pub(crate) fn starts(&mut self, mode: InForce) {
        self.written = None;
        self.tell(News::Chosen(mode));
    }

    /// Only after `starts`: it takes back the choice announced last.
    pub(crate) fn failed(&mut self) {
        self.tell(News::ChoiceFailed);
    }

    /// The GPU follows on its own thread: LACT needs seconds to confirm offsets.
    pub(crate) fn worked(&mut self, command: &Command) {
        let Some(mode) = mode_of(command) else { return };
        self.written = Some((mode, Instant::now()));
        self.ask_gpu(GpuRequest::Follow(command.clone()));
    }

    /// The mode written a moment ago, while the EC may still report the old one.
    pub(crate) fn just_written(&self) -> Option<ActiveMode> {
        still_new(self.written)
    }

    pub(crate) fn written(&self) -> Option<(ActiveMode, Instant)> {
        self.written
    }

    pub(crate) fn ask_gpu(&self, request: GpuRequest) {
        if self.gpu.send(request).is_err() {
            log::error!("the GPU thread has stopped: the offsets do not follow the mode");
        }
    }

    fn tell(&self, news: News) {
        // Without a readable EC window there is no power thread to tell.
        if self.news.send(news).is_err() {
            log::debug!("no power thread to tell about the mode change");
        }
    }
}

pub(crate) fn still_new(written: Option<(ActiveMode, Instant)>) -> Option<ActiveMode> {
    written.filter(|(_, at)| at.elapsed() < LIMITS_FOLLOW_WITHIN).map(|(mode, _)| mode)
}

/// `None` for a command that leaves the mode alone.
fn mode_of(command: &Command) -> Option<ActiveMode> {
    match command {
        Command::Mode(mode) => Some(ActiveMode::Ready(*mode)),
        Command::Custom(_) => Some(ActiveMode::Custom),
        _ => None,
    }
}

pub(crate) fn ready_in_force(mode: ReadyMode) -> InForce {
    match mode {
        ReadyMode::Office => InForce::Office,
        ReadyMode::Gaming => InForce::Gaming,
        ReadyMode::Turbo => InForce::Turbo,
    }
}

pub(crate) fn slot_in_force(desk: &EcDesk, slot: usize) -> InForce {
    InForce::Custom(desk.custom_slots().names.get(slot).cloned().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_change_is_told_before_it_is_written_and_remembered_after() {
        let (news, heard) = mpsc::channel();
        let (gpu, asked) = mpsc::channel();
        let mut change = ModeChange::new(news, gpu);
        change.starts(InForce::Turbo);
        assert!(matches!(heard.try_recv(), Ok(News::Chosen(InForce::Turbo))));
        assert!(asked.try_recv().is_err(), "the GPU waits for the write");
        assert_eq!(change.just_written(), None);
        change.worked(&Command::Mode(ReadyMode::Turbo));
        assert_eq!(change.just_written(), Some(ActiveMode::Ready(ReadyMode::Turbo)));
        assert!(matches!(asked.try_recv(), Ok(GpuRequest::Follow(Command::Mode(ReadyMode::Turbo)))));
    }

    #[test]
    fn a_failed_change_is_told_and_not_remembered() {
        let (news, heard) = mpsc::channel();
        let (gpu, asked) = mpsc::channel();
        let mut change = ModeChange::new(news, gpu);
        change.worked(&Command::Mode(ReadyMode::Office));
        change.starts(InForce::Gaming);
        change.failed();
        assert_eq!(change.just_written(), None);
        assert!(matches!(heard.try_iter().last(), Some(News::ChoiceFailed)));
        assert_eq!(asked.try_iter().count(), 1);
    }

    #[test]
    fn a_fan_change_is_not_a_mode_change() {
        let (news, _heard) = mpsc::channel();
        let (gpu, asked) = mpsc::channel();
        let mut change = ModeChange::new(news, gpu);
        change.worked(&Command::Boost(true));
        assert_eq!(change.just_written(), None);
        assert!(asked.try_recv().is_err());
    }
}
