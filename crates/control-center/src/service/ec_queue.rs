//! Which of the requests waiting for the EC thread are still worth carrying out.

use ec_hal::Command;

use crate::messages::EcRequest;
use crate::service::Job;

#[derive(PartialEq, Eq)]
enum Kind {
    Mode,
    Fan,
    Battery,
    Tables,
    SlotName(usize),
    TurboOc,
    ReadMode,
    Claim,
    Stop,
}

/// `None` for what is never dropped: each press of the button counts.
fn kind(request: &EcRequest) -> Option<Kind> {
    Some(match request {
        EcRequest::Write(Command::Mode(_) | Command::Custom(_)) => Kind::Mode,
        EcRequest::Write(
            Command::Boost(_) | Command::FanFloor { .. } | Command::CustomFloor { .. },
        )
        | EcRequest::FanSpeed(_) => Kind::Fan,
        EcRequest::Write(Command::Battery(_)) => Kind::Battery,
        EcRequest::ReadFactoryTables => Kind::Tables,
        EcRequest::ApplyCustom { .. } | EcRequest::ApplySelected | EcRequest::ApplySlot(_) => {
            Kind::Mode
        }
        EcRequest::RenameCustomSlot { slot, .. } => Kind::SlotName(*slot),
        EcRequest::TurboOverclock(_) => Kind::TurboOc,
        EcRequest::ReadModeState => Kind::ReadMode,
        EcRequest::ModeButton => return None,
        EcRequest::ClaimModeButton => Kind::Claim,
        EcRequest::Stop => Kind::Stop,
    })
}

/// Drop what a later request replaces: clicking three modes quickly writes the
/// last one. A mode also replaces a waiting fan speed, which it would undo.
pub(crate) fn latest_only(waiting: Vec<Job<EcRequest>>) -> Vec<Job<EcRequest>> {
    let kinds: Vec<Option<Kind>> = waiting.iter().map(|job| kind(&job.request)).collect();
    let mut kept = Vec::new();
    for (index, job) in waiting.into_iter().enumerate() {
        let later = &kinds[index + 1..];
        let replaced = kinds[index].is_some()
            && (later.contains(&kinds[index])
                || (kinds[index] == Some(Kind::Fan) && later.contains(&Some(Kind::Mode))));
        if !replaced {
            kept.push(job);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_hal::{BatteryMode, ReadyMode};

    #[test]
    fn the_newest_request_of_a_kind_wins() {
        let office = EcRequest::Write(Command::Mode(ReadyMode::Office));
        let turbo = EcRequest::Write(Command::Mode(ReadyMode::Turbo));
        let battery = EcRequest::Write(Command::Battery(BatteryMode::Stationary));
        let waiting = vec![EcRequest::FanSpeed(30), office, battery, turbo, EcRequest::FanSpeed(50), EcRequest::FanSpeed(70)];
        let jobs = waiting.into_iter().map(Job::unanswered).collect();
        let kept: Vec<EcRequest> = latest_only(jobs).into_iter().map(|job| job.request).collect();
        assert_eq!(kept.len(), 3);
        assert!(matches!(kept[0], EcRequest::Write(Command::Battery(_))));
        assert!(matches!(kept[1], EcRequest::Write(Command::Mode(ReadyMode::Turbo))));
        assert!(matches!(kept[2], EcRequest::FanSpeed(70)));
    }
}
