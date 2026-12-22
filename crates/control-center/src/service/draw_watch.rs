//! Whether the window is on screen, judged by whether it has drawn since the last look.

#[derive(Default)]
pub(crate) struct DrawWatch {
    seen: Option<u64>,
}

impl DrawWatch {
    /// The first look counts as drawn: there is nothing to judge by yet.
    pub(crate) fn drew_since_last_look(&mut self, frames: u64) -> bool {
        let drew = self.seen != Some(frames);
        self.seen = Some(frames);
        drew
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_stops_drawing_is_hidden() {
        let mut watch = DrawWatch::default();
        assert!(watch.drew_since_last_look(0), "first look");
        assert!(watch.drew_since_last_look(3), "drew again");
        assert!(!watch.drew_since_last_look(3), "nothing new: hidden");
        assert!(watch.drew_since_last_look(4), "shown again");
    }
}
