//! Joins waiting keyboard commands, so painting and dragging never fall behind.

use crate::messages::Cmd;
use crate::service::Job;

/// Neighbouring commands that would each rewrite the keyboard become one.
/// The order of everything else is kept, and so is anything someone waits for.
pub(crate) fn join(jobs: Vec<Job<Cmd>>) -> Vec<Job<Cmd>> {
    let mut joined: Vec<Job<Cmd>> = Vec::new();
    for job in jobs {
        let last = joined.last_mut().filter(|last| last.answer.is_none() && job.answer.is_none());
        match (last.map(|last| &mut last.request), job) {
            (Some(Cmd::KeyboardZones(zones)), Job { request: Cmd::KeyboardZones(more), .. }) => {
                zones.extend(more);
            }
            (Some(last @ Cmd::KeyboardFill(..)), Job { request: newer @ Cmd::KeyboardFill(..), .. }) => {
                *last = newer;
            }
            (Some(Cmd::KeyboardBrightness(level)), Job { request: Cmd::KeyboardBrightness(newer), .. }) => {
                *level = newer;
            }
            (
                Some(Cmd::KeyboardAnimation(Some(old))),
                Job { request: Cmd::KeyboardAnimation(Some(newer)), .. },
            ) => *old = newer,
            (_, other) => joined.push(other),
        }
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_paint_and_brightness_become_one_write_each() {
        let commands = vec![
            Cmd::KeyboardZones(vec![(1, 50, 0, 0)]),
            Cmd::KeyboardZones(vec![(2, 0, 50, 0)]),
            Cmd::KeyboardBrightness(10),
            Cmd::KeyboardBrightness(30),
            Cmd::KeyboardZones(vec![(3, 0, 0, 50)]),
        ];
        let jobs = commands.into_iter().map(Job::unanswered).collect();
        let joined: Vec<Cmd> = join(jobs).into_iter().map(|job| job.request).collect();
        assert!(matches!(&joined[..], [
            Cmd::KeyboardZones(first),
            Cmd::KeyboardBrightness(30),
            Cmd::KeyboardZones(last),
        ] if first.len() == 2 && last.len() == 1), "{} commands", joined.len());
    }
}
