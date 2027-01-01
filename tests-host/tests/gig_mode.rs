#[path = "../../src/gig_mode.rs"]
mod gig_mode;

use gig_mode::{message, GigMode};

#[test]
fn starts_in_studio_mode() {
    assert!(!GigMode::new().is_active());
}

#[test]
fn follows_the_bridge() {
    let mode = GigMode::default();
    assert!(mode.handle_sysex(&message(true)));
    assert!(mode.is_active());
    assert!(mode.handle_sysex(&message(true)));
    assert!(mode.is_active());
    assert!(mode.handle_sysex(&message(false)));
    assert!(!mode.is_active());
}

#[test]
fn ignores_other_messages() {
    let mode = GigMode::new();
    mode.set(true);
    for other in [
        &[][..],
        &[0xF0, 0x7D, 0x01, 0xF7],
        &[0xF0, 0x7D, 0x01, 0x02, 0xF7],
        &[0xF0, 0x7D, 0x02, 0x00, 0xF7],
        &[0xF0, 0x7D, 0x01, 0x00, 0x00, 0xF7],
        &[0xF0, 0x7E, 0x7F, 0x0D, 0x20, 0xF7],
    ] {
        assert!(!mode.handle_sysex(other));
        assert!(mode.is_active());
    }
}
