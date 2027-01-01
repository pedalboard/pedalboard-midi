// Host-side tests for src/cm5.rs

#[path = "../../src/cm5.rs"]
mod cm5;

use cm5::{Badge, Cm5};

fn status(mode: u8, health: u8) -> [u8; 6] {
    [0xF0, 0x7D, 0x02, mode, health, 0xF7]
}

#[test]
fn standalone_shows_nothing() {
    let cm5 = Cm5::new();
    for now in [0, 1_000, 60_000, u32::MAX / 2, u32::MAX] {
        assert_eq!(cm5.badge(now), Badge::None);
    }
}

#[test]
fn badge_for_each_status() {
    let cm5 = Cm5::default();
    for (mode, health, badge) in [
        (0, 0, Badge::Busy),
        (0, 1, Badge::None),
        (0, 2, Badge::None),
        (0, 3, Badge::Problem),
        (1, 0, Badge::Busy),
        (1, 1, Badge::Gig),
        (1, 2, Badge::GigSafe),
        (1, 3, Badge::Problem),
    ] {
        assert!(cm5.handle_sysex(&status(mode, health), 1_000));
        assert_eq!(cm5.badge(1_200), badge, "mode {mode} health {health}");
        assert_eq!(cm5.is_gig(), mode == 1);
    }
}

#[test]
fn missing_status_is_a_problem_until_it_returns() {
    let cm5 = Cm5::new();
    cm5.handle_sysex(&status(1, 2), 1_000);
    assert_eq!(cm5.badge(6_000), Badge::GigSafe);
    assert_eq!(cm5.badge(6_001), Badge::Problem);
    cm5.handle_sysex(&status(1, 2), 9_000);
    assert_eq!(cm5.badge(9_000), Badge::GigSafe);
}

#[test]
fn time_may_wrap_and_status_may_be_newer_than_now() {
    let cm5 = Cm5::new();
    cm5.handle_sysex(&status(1, 2), u32::MAX - 100);
    assert_eq!(cm5.badge(200), Badge::GigSafe);
    assert_eq!(cm5.badge(6_000), Badge::Problem);
    // The USB interrupt can store a status after the display task has read the time.
    cm5.handle_sysex(&status(1, 2), 7_001);
    assert_eq!(cm5.badge(7_000), Badge::GigSafe);
}

#[test]
fn console_text_shows_the_start() {
    let cm5 = Cm5::new();
    cm5.handle_console(b"CM5 bootloader", 500);
    assert_eq!(cm5.badge(500), Badge::None, "too short");
    cm5.handle_console(b"starting\r\n", 700);
    assert_eq!(cm5.badge(700), Badge::Busy);
    cm5.handle_console(b"more text that doesn't extend the time", 20_000);
    assert_eq!(cm5.badge(30_700), Badge::Busy);
    assert_eq!(cm5.badge(30_701), Badge::Problem);
    cm5.handle_sysex(&status(0, 1), 31_000);
    assert_eq!(cm5.badge(31_000), Badge::None);
}

#[test]
fn interference_on_the_console_is_ignored() {
    let cm5 = Cm5::new();
    cm5.handle_console(&[0x00; 200], 500);
    cm5.handle_console(&[0xFF; 200], 500);
    assert_eq!(cm5.badge(1_000), Badge::None);
}

#[test]
fn requests_the_other_mode() {
    let cm5 = Cm5::new();
    cm5.handle_sysex(&status(0, 1), 1_000);
    assert_eq!(cm5.request_other_mode(1_100), [0xF0, 0x7D, 0x01, 1, 0xF7]);
    assert!(!cm5.is_gig(), "only the CM5 changes the mode");
    cm5.handle_sysex(&status(1, 2), 2_000);
    assert_eq!(cm5.request_other_mode(2_100), [0xF0, 0x7D, 0x01, 0, 0xF7]);
    assert!(!cm5.take_failed_request());
}

#[test]
fn request_without_cm5_is_reported_once() {
    let cm5 = Cm5::new();
    assert_eq!(cm5.request_other_mode(1_000), [0xF0, 0x7D, 0x01, 1, 0xF7]);
    assert!(cm5.take_failed_request());
    assert!(!cm5.take_failed_request());
    cm5.handle_sysex(&status(0, 1), 2_000);
    cm5.request_other_mode(8_000);
    assert!(cm5.take_failed_request(), "status too old");
}

#[test]
fn ignores_other_messages() {
    let cm5 = Cm5::new();
    for other in [
        &[][..],
        &[0xF0, 0x7D, 0x01, 0x01, 0xF7],
        &[0xF0, 0x7D, 0x02, 0x02, 0x00, 0xF7],
        &[0xF0, 0x7D, 0x02, 0x00, 0x06, 0xF7],
        &[0xF0, 0x7D, 0x02, 0x00, 0x01, 0x00, 0xF7],
        &[0xF0, 0x7E, 0x7F, 0x0D, 0x20, 0xF7],
    ] {
        assert!(!cm5.handle_sysex(other, 1_000));
        assert_eq!(cm5.badge(1_000), Badge::None);
    }
}

#[test]
fn shutdown() {
    let cm5 = Cm5::new();
    cm5.handle_console(b"text from the first start", 500);
    cm5.handle_sysex(&status(0, 1), 1_000);
    cm5.handle_sysex(&status(0, 4), 2_000);
    assert_eq!(cm5.badge(2_000), Badge::Busy);
    cm5.handle_console(b"text from the shutdown itself", 3_000);
    assert_eq!(cm5.badge(12_000), Badge::Busy);
    assert_eq!(cm5.badge(12_001), Badge::Off);
    assert_eq!(cm5.badge(3_600_000), Badge::Off);
    cm5.request_other_mode(3_600_000);
    assert!(cm5.take_failed_request());

    cm5.handle_console(b"text from the next start", 3_700_000);
    assert_eq!(cm5.badge(3_700_000), Badge::Busy);
    assert_eq!(cm5.badge(3_730_001), Badge::Problem);
    cm5.handle_sysex(&status(0, 1), 3_731_000);
    assert_eq!(cm5.badge(3_731_000), Badge::None);
}

#[test]
fn restart() {
    let cm5 = Cm5::new();
    cm5.handle_sysex(&status(1, 5), 1_000);
    assert_eq!(cm5.badge(46_000), Badge::Busy);
    cm5.request_other_mode(1_500);
    assert!(cm5.take_failed_request());
    assert_eq!(cm5.badge(46_001), Badge::Problem);
    cm5.handle_sysex(&status(1, 2), 47_000);
    assert_eq!(cm5.badge(47_000), Badge::GigSafe);
}
