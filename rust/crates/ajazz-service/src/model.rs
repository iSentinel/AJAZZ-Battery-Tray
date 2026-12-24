//! What is known about the mouse behind one dock, and when to ask it.

use ajazz_core::monitor::PollResult;

/// Largest number of doublings of the pause after unanswered questions:
/// at most 64 fresh values are read before the mouse is asked again.
const MAX_DOUBLINGS: u32 = 6;

/// The model of the mouse behind one dock.
///
/// The mouse is asked at its first fresh battery value, and again at the
/// first fresh value after the link to it was lost, because another
/// mouse may have taken its place. Until then the last name stays, next
/// to the last known charge of the same mouse.
///
/// A mouse that does not answer is asked less and less often: after 2,
/// 4, 8 and so on fresh values.
#[derive(Debug, Default)]
pub(crate) struct MouseModel {
    name: Option<String>,
    /// True while the name was told since the link was last lost.
    confirmed: bool,
    /// Questions without an answer in a row (up to [`MAX_DOUBLINGS`]).
    unanswered: u32,
    /// Fresh values to let pass before the next question.
    pause: u32,
}

impl MouseModel {
    /// The model name, if the mouse has told it.
    pub(crate) fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Take note of one battery reading, and call `ask` when this is
    /// the time to ask the mouse for its model.
    pub(crate) fn after_reading(
        &mut self,
        result: PollResult,
        ask: impl FnOnce() -> Option<String>,
    ) {
        if !matches!(result, PollResult::Fresh(_)) {
            self.confirmed = false;
        } else if self.pause > 0 {
            self.pause -= 1;
        } else if !self.confirmed {
            self.keep(ask());
        }
    }

    /// Remember an answer. No answer also drops an earlier name, since
    /// nothing shows that it is still the same mouse.
    fn keep(&mut self, answer: Option<String>) {
        self.confirmed = answer.is_some();
        self.unanswered = match answer {
            Some(_) => 0,
            None => (self.unanswered + 1).min(MAX_DOUBLINGS),
        };
        self.pause = if self.confirmed {
            0
        } else {
            1 << self.unanswered
        };
        self.name = answer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_silent_mouse_is_asked_less_and_less_often() {
        let mut model = MouseModel::default();
        let mut asked_at = Vec::new();
        for reading in 0..260 {
            model.after_reading(PollResult::Fresh(60), || {
                asked_at.push(reading);
                None
            });
        }
        assert_eq!(asked_at, [0, 3, 8, 17, 34, 67, 132, 197]);
    }

    #[test]
    fn sleeping_in_between_does_not_shorten_the_pause() {
        let mut model = MouseModel::default();
        model.after_reading(PollResult::Fresh(60), || None);
        model.after_reading(PollResult::NoValue, || panic!("asleep"));
        for _ in 0..2 {
            model.after_reading(PollResult::Fresh(60), || panic!("too early"));
        }
        model.after_reading(PollResult::Fresh(60), || Some("mouse".into()));
        assert_eq!(model.name(), Some("mouse"));
    }
}
