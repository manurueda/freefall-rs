//! Whether this app opens when the user logs in. macOS keeps that, and the
//! user can change it in System Settings too. Asking it takes a moment: not
//! for the engine's thread.

#[cfg(target_os = "macos")]
mod this_mac;

#[cfg(target_os = "macos")]
pub use this_mac::{is_on, set, state};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// Once the user approves it in System Settings > General > Login Items.
    NeedsApproval,
    /// Only an app in its bundle can.
    Unavailable,
}

/// What macOS keeps of an app.
trait Item {
    fn state(&self) -> State;
    fn register(&self) -> Result<(), String>;
    fn unregister(&self) -> Result<(), String>;
}

fn turned_on(item: &impl Item) -> bool {
    matches!(item.state(), State::On | State::NeedsApproval)
}

fn turn(item: &impl Item, on: bool) -> Result<(), String> {
    match (turned_on(item), on) {
        (false, true) => item.register(),
        (true, false) => item.unregister(),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    struct Fake {
        state: Cell<State>,
        /// Where a new one goes, or why it does not.
        next: Result<State, &'static str>,
        done: RefCell<Vec<&'static str>>,
    }

    impl Fake {
        fn new(state: State, next: Result<State, &'static str>) -> Fake {
            Fake {
                state: Cell::new(state),
                next,
                done: RefCell::default(),
            }
        }
    }

    impl Item for Fake {
        fn state(&self) -> State {
            self.state.get()
        }

        fn register(&self) -> Result<(), String> {
            self.done.borrow_mut().push("register");
            self.state.set(self.next?);
            Ok(())
        }

        fn unregister(&self) -> Result<(), String> {
            self.done.borrow_mut().push("unregister");
            self.next?;
            self.state.set(State::Off);
            Ok(())
        }
    }

    #[test]
    fn it_is_turned_on_and_off_once() {
        for next in [State::On, State::NeedsApproval] {
            let item = Fake::new(State::Off, Ok(next));
            assert_eq!(
                turn(&item, false),
                Ok(()),
                "nothing is asked of macOS until the user wants it"
            );
            assert!(item.done.borrow().is_empty() && !turned_on(&item));
            assert_eq!((turn(&item, true), turn(&item, true)), (Ok(()), Ok(())));
            assert!(turned_on(&item));
            assert_eq!((turn(&item, false), turn(&item, false)), (Ok(()), Ok(())));
            assert!(!turned_on(&item));
            assert_eq!(item.done.take(), ["register", "unregister"]);
        }
    }

    #[test]
    fn a_refusal_says_why() {
        let refused = Err("not permitted");
        for (state, on) in [(State::Unavailable, true), (State::On, false)] {
            assert_eq!(turn(&Fake::new(state, refused), on), Err("not permitted".into()));
        }
    }
}
