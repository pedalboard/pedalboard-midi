// Host-side tests for src/screen.rs

#[path = "../../src/screen.rs"]
mod screen;

use screen::{Driver, Screen};
use std::cell::Cell;

#[derive(Default)]
struct Display {
    connected: Cell<bool>,
    /// Stop answering during the setup.
    fails_in_setup: Cell<bool>,
    setups: Cell<usize>,
}

impl Driver for &Display {
    fn answers(&mut self) -> bool {
        self.connected.get()
    }
    fn init(&mut self) {
        self.setups.set(self.setups.get() + 1);
        if self.fails_in_setup.get() {
            self.connected.set(false);
        }
    }
}

#[test]
fn working_display_is_set_up_once() {
    let display = Display::default();
    display.connected.set(true);
    let mut screen = Screen::new(&display);
    assert!(screen.ready().is_some());
    assert!(!screen.repair(false));
    assert_eq!(display.setups.get(), 1);
}

#[test]
fn display_that_answers_later_is_set_up_and_drawn() {
    let display = Display::default();
    let mut screen = Screen::new(&display);
    for _ in 0..3 {
        assert!(screen.ready().is_none());
        assert!(!screen.repair(false));
    }
    assert_eq!(display.setups.get(), 0);

    display.connected.set(true);
    assert!(screen.repair(false));
    assert!(screen.ready().is_some());
    assert!(!screen.repair(false));
    assert_eq!(display.setups.get(), 1);
}

#[test]
fn display_is_set_up_and_drawn_after_an_error() {
    let display = Display::default();
    display.connected.set(true);
    let mut screen = Screen::new(&display);
    assert!(screen.repair(true));
    assert_eq!(display.setups.get(), 2);
}

#[test]
fn lost_display_is_not_drawn_until_it_answers_again() {
    let display = Display::default();
    display.connected.set(true);
    let mut screen = Screen::new(&display);

    display.connected.set(false);
    assert!(!screen.repair(true));
    assert!(screen.ready().is_none());
    assert!(!screen.repair(false));

    display.connected.set(true);
    assert!(screen.repair(false));
}

#[test]
fn display_that_fails_during_the_setup_is_not_ready() {
    let display = Display::default();
    display.connected.set(true);
    display.fails_in_setup.set(true);
    let mut screen = Screen::new(&display);
    assert!(!screen.is_ready());

    display.connected.set(true);
    display.fails_in_setup.set(false);
    assert!(screen.repair(false));
}
