//! What the user's own hands did last, in any app. The tap writes it, and the hands read it from another thread.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use dardo_lines::Button;

/// What they did with a key or the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Did {
    /// They pressed a key.
    Key,
    /// They still hold it, and it comes once more.
    HeldKey,
    /// `Middle` is any button that is neither of the other two.
    Press(Button),
    Drag(Button),
    LetGo(Button),
    /// The pointer went somewhere, and no button was down.
    Move,
}

/// All its clones are the same one.
#[derive(Clone, Default)]
pub struct Touched(Arc<Mutex<Hand>>);

#[derive(Default)]
struct Hand {
    presses: u32,
    last: Option<Instant>,
    last_key: Option<Instant>,
    /// The buttons that are down, a bit for each.
    down: u8,
    /// So many listen: the tap of a new session can be there before that of the last one has gone.
    ears: u32,
}

/// Somebody hears them for as long as this is there.
pub(crate) struct Listening(Touched);

impl Touched {
    /// How often they pressed a key or a button of the mouse. It wraps. A key that is held counts once. The wheel,
    /// modifiers alone and what they press for Dardo itself do not count.
    pub fn presses(&self) -> u32 {
        self.hand(|hand| hand.presses)
    }

    /// When they did that last, or let go of a button or dragged with one. Of a key that is held: when it last came.
    pub fn last(&self) -> Option<Instant> {
        self.hand(|hand| hand.last)
    }

    /// When they pressed a key last, or it came once more because they hold it. The mouse does not count.
    pub fn last_key(&self) -> Option<Instant> {
        self.hand(|hand| hand.last_key)
    }

    pub fn holds_a_button(&self) -> bool {
        self.hand(|hand| hand.down != 0)
    }

    /// Somebody listens to their keys and buttons. Without permission nobody does.
    pub fn is_heard(&self) -> bool {
        self.hand(|hand| hand.ears > 0)
    }

    pub(crate) fn listening(&self) -> Listening {
        self.hand(|hand| hand.ears += 1);
        Listening(self.clone())
    }

    /// `at`: when they did it.
    pub(crate) fn note(&self, did: Did, at: Instant) {
        let bit = |button: Button| 1 << button as u8;
        self.hand(|hand| {
            match did {
                Did::Key | Did::HeldKey => hand.last_key = Some(at),
                Did::Press(button) | Did::Drag(button) => hand.down |= bit(button),
                Did::LetGo(button) => hand.down &= !bit(button),
                // Nobody may have heard that one went up.
                Did::Move => hand.down = 0,
            }
            if matches!(did, Did::Key | Did::Press(_)) {
                hand.presses = hand.presses.wrapping_add(1);
            }
            if did != Did::Move {
                hand.last = Some(at);
            }
        });
    }

    fn hand<T>(&self, look: impl FnOnce(&mut Hand) -> T) -> T {
        look(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.0.hand(|hand| hand.ears -= 1);
    }
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;

    /// They do these, a second apart. After each: how often they had pressed something, in which second they did
    /// something last, and whether they hold a button.
    fn after_each(all: &[(Did, u32, u64, bool)]) {
        let (touched, start) = (Touched::default(), Instant::now());
        let second = |nth| start + Duration::from_secs(nth);
        for (now, (did, presses, last, holds)) in (1..).zip(all) {
            touched.note(*did, second(now));
            let is = (touched.presses(), touched.last(), touched.holds_a_button());
            assert_eq!(is, (*presses, Some(second(*last)), *holds), "{did:?} in second {now}");
        }
    }

    #[test]
    fn a_key_that_is_held_is_one_press_and_the_pointer_alone_is_none() {
        let touched = Touched::default();
        assert_eq!((touched.presses(), touched.last()), (0, None));
        touched.note(Did::Move, Instant::now());
        assert_eq!((touched.presses(), touched.last()), (0, None));
        after_each(&[
            (Did::Key, 1, 1, false),
            (Did::HeldKey, 1, 2, false),
            (Did::HeldKey, 1, 3, false),
            (Did::Move, 1, 3, false),
            (Did::Key, 2, 5, false),
        ]);
    }

    #[test]
    fn a_button_is_held_from_when_it_goes_down_until_it_goes_up() {
        let (left, right) = (Button::Left, Button::Right);
        after_each(&[
            (Did::Press(left), 1, 1, true),
            (Did::Drag(left), 1, 2, true),
            (Did::LetGo(left), 1, 3, false),
            (Did::Press(left), 2, 4, true),
            (Did::Press(right), 3, 5, true),
            (Did::Key, 4, 6, true),
            // The other one is still down.
            (Did::LetGo(right), 4, 7, true),
            (Did::LetGo(left), 4, 8, false),
            (Did::Press(Button::Middle), 5, 9, true),
            (Did::LetGo(Button::Middle), 5, 10, false),
        ]);
    }

    #[test]
    fn the_last_key_stays_the_last_one_whatever_the_mouse_does() {
        let (touched, start, left) = (Touched::default(), Instant::now(), Button::Left);
        let second = |nth| start + Duration::from_secs(nth);
        for (now, (did, last_key)) in (1..).zip([
            (Did::Press(left), None),
            (Did::Drag(left), None),
            (Did::LetGo(left), None),
            (Did::Key, Some(4)),
            (Did::Press(left), Some(4)),
            (Did::LetGo(left), Some(4)),
            (Did::Move, Some(4)),
            (Did::Key, Some(8)),
            (Did::HeldKey, Some(9)),
        ]) {
            touched.note(did, second(now));
            assert_eq!(touched.last_key(), last_key.map(second), "{did:?} in second {now}");
        }
    }

    /// The Mac gives up on a tap that was slow once, until that begins again.
    #[test]
    fn a_pointer_that_moves_alone_says_that_no_button_is_held() {
        after_each(&[
            (Did::Press(Button::Left), 1, 1, true),
            (Did::Move, 1, 1, false),
            // And nobody may have heard that it went down.
            (Did::Drag(Button::Right), 1, 3, true),
            (Did::Move, 1, 3, false),
        ]);
    }

    #[test]
    fn the_presses_begin_again_when_there_is_no_higher_number() {
        let touched = Touched::default();
        touched.hand(|hand| hand.presses = u32::MAX);
        touched.note(Did::Key, Instant::now());
        assert_eq!(touched.presses(), 0);
    }

    #[test]
    fn a_clone_on_another_thread_is_the_same_one() {
        let (touched, at) = (Touched::default(), Instant::now());
        let written = touched.clone();
        let writing = thread::spawn(move || written.note(Did::Press(Button::Left), at));
        writing.join().unwrap();
        assert_eq!((touched.presses(), touched.last()), (1, Some(at)));
        assert!(touched.holds_a_button());
    }

    #[test]
    fn they_are_heard_until_the_last_one_who_listens_has_gone() {
        let touched = Touched::default();
        assert!(!touched.is_heard());
        let before = touched.listening();
        assert!(touched.clone().is_heard());
        let after = touched.listening();
        drop(before);
        assert!(touched.is_heard(), "another session has begun");
        drop(after);
        assert!(!touched.is_heard());
    }
}
