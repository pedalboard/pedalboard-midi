// Host-side tests for src/pending_display.rs

#[path = "../../src/pending_display.rs"]
mod pending_display;

use midi_controller::engine::{DisplayEvent, DisplaySide};
use pending_display::PendingDisplay;

fn encoder(side: DisplaySide, value: u8) -> DisplayEvent {
    DisplayEvent::EncoderOverlay {
        side,
        label: Default::default(),
        value,
    }
}

fn take(pending: &mut PendingDisplay) -> Vec<DisplayEvent> {
    pending.take().collect()
}

#[test]
fn keeps_the_newest_value_per_display() {
    let mut pending = PendingDisplay::new();
    for value in 0..100 {
        pending.put(encoder(DisplaySide::L, value));
    }
    pending.put(encoder(DisplaySide::R, 5));
    assert_eq!(
        take(&mut pending),
        [encoder(DisplaySide::L, 99), encoder(DisplaySide::R, 5)]
    );
    assert!(take(&mut pending).is_empty());
}

#[test]
fn the_tempo_uses_both_displays() {
    let bpm = || DisplayEvent::BpmOverlay { bpm: 120 };
    let mut pending = PendingDisplay::new();
    pending.put(encoder(DisplaySide::L, 1));
    pending.put(bpm());
    assert_eq!(take(&mut pending), [bpm()]);
    pending.put(bpm());
    pending.put(encoder(DisplaySide::R, 2));
    assert_eq!(take(&mut pending), [encoder(DisplaySide::R, 2)]);
}
