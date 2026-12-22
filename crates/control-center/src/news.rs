//! What the EC thread and the profile watcher tell the power thread, so that it
//! acts at once instead of finding out on its next poll.

use crate::notice::InForce;

pub(crate) enum News {
    /// A mode was chosen here; its write to the EC starts now.
    Chosen(InForce),
    /// That write did not work.
    ChoiceFailed,
    /// Someone changed the system power profile.
    ProfileChanged,
}
