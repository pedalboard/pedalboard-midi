// Host-side tests for src/config_mode.rs

#[path = "../../src/events.rs"]
mod events;

#[path = "../../src/config_mode.rs"]
mod config_mode;

use config_mode::{ButtonAction, ConfigContext, ConfigDisplayEvent, ConfigMode, InputGate};
use events::{Edge, InputEvent, Pulse};

fn test_context() -> ConfigContext<'static> {
    static ACTIONS: [ButtonAction; 6] = [
        ButtonAction {
            summary: heapless::String::new(),
        },
        ButtonAction {
            summary: heapless::String::new(),
        },
        ButtonAction {
            summary: heapless::String::new(),
        },
        ButtonAction {
            summary: heapless::String::new(),
        },
        ButtonAction {
            summary: heapless::String::new(),
        },
        ButtonAction {
            summary: heapless::String::new(),
        },
    ];
    ConfigContext {
        firmware_version: "0.2.0",
        git_hash: "abc1234",
        preset_count: 5,
        active_preset: 2,
        din_enabled: true,
        midi_clock: false,
        bpm: 120,
        display_errors: 0,
        din_to_usb_thru: true,
        usb_to_din_thru: false,
        usb_to_usb_thru: false,
        button_actions: &ACTIONS,
        encoder_configs: [config_mode::EncoderInfo::default(), config_mode::EncoderInfo::default()],
        analog_configs: [config_mode::AnalogInfo::default(), config_mode::AnalogInfo::default()],
    }
}

#[test]
fn entry_requires_both_encoder_buttons_held() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Only Vol held — not enough.
    let events = [InputEvent::VolButton(Edge::Activate)];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1500, &ctx);
    assert!(!cm.is_active());
}

#[test]
fn entry_after_hold_duration() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    assert!(!cm.is_active());

    // At 999ms — not yet.
    cm.process_events(&[], 999, &ctx);
    assert!(!cm.is_active());

    // At 1000ms — enters.
    let result = cm.process_events(&[], 1000, &ctx);
    assert!(cm.is_active());
    assert!(result
        .iter()
        .any(|e| matches!(e, ConfigDisplayEvent::Entered)));
}

#[test]
fn exit_after_release_and_re_hold() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Enter.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1000, &ctx);
    assert!(cm.is_active());

    // Release both.
    let events = [
        InputEvent::VolButton(Edge::Deactivate),
        InputEvent::GainButton(Edge::Deactivate),
    ];
    cm.process_events(&events, 1100, &ctx);

    // Hold both again.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 1200, &ctx);

    // Wait for hold duration.
    let result = cm.process_events(&[], 2200, &ctx);
    assert!(!cm.is_active());
    assert!(result
        .iter()
        .any(|e| matches!(e, ConfigDisplayEvent::Exited)));
}

#[test]
fn button_press_shows_feedback_when_active() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Enter config mode.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1000, &ctx);

    // Press button C.
    let events = [InputEvent::ButtonC(Edge::Activate)];
    let result = cm.process_events(&events, 1100, &ctx);
    assert!(result
        .iter()
        .any(|e| matches!(e, ConfigDisplayEvent::ButtonPress { button: "C", .. })));
}

#[test]
fn encoder_turn_shows_feedback_when_active() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Enter config mode.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1000, &ctx);

    // Turn encoder.
    let events = [InputEvent::Vol(Pulse::Clockwise)];
    let result = cm.process_events(&events, 1100, &ctx);
    assert!(result.iter().any(|e| matches!(
        e,
        ConfigDisplayEvent::EncoderTurn {
            encoder: "Vol",
            direction: _,
            ..
        }
    )));
}

#[test]
fn expression_pedal_shows_raw_adc_when_active() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Enter config mode.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1000, &ctx);

    // Move pedal.
    let events = [InputEvent::ExpressionPedal1(3500)];
    let result = cm.process_events(&events, 1100, &ctx);
    assert!(result.iter().any(
        |e| matches!(e, ConfigDisplayEvent::ExpressionPedal { pedal: "Exp1", raw_adc: 3500, .. })
    ));
}

#[test]
fn expression_pedal2_shows_raw_adc() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Enter config mode.
    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    cm.process_events(&[], 1000, &ctx);

    // Move pedal 2.
    let events = [InputEvent::ExpressionPedal2(1024)];
    let result = cm.process_events(&events, 1100, &ctx);
    assert!(result.iter().any(
        |e| matches!(e, ConfigDisplayEvent::ExpressionPedal { pedal: "Exp2", raw_adc: 1024, .. })
    ));
}

#[test]
fn no_events_when_inactive() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    // Button press when NOT in config mode.
    let events = [InputEvent::ButtonA(Edge::Activate)];
    let result = cm.process_events(&events, 0, &ctx);
    assert!(result.is_empty());
}

#[test]
fn info_screen_on_entry() {
    let mut cm = ConfigMode::new();
    let ctx = test_context();

    let events = [
        InputEvent::VolButton(Edge::Activate),
        InputEvent::GainButton(Edge::Activate),
    ];
    cm.process_events(&events, 0, &ctx);
    let result = cm.process_events(&[], 1000, &ctx);

    assert!(result.iter().any(|e| matches!(e, ConfigDisplayEvent::Info(info) if info.preset_count == 5)));
}

const VOL_DOWN: InputEvent = InputEvent::VolButton(Edge::Activate);
const VOL_UP: InputEvent = InputEvent::VolButton(Edge::Deactivate);
const GAIN_DOWN: InputEvent = InputEvent::GainButton(Edge::Activate);
const GAIN_UP: InputEvent = InputEvent::GainButton(Edge::Deactivate);

/// Config mode at 1100 ms, with all buttons released.
fn in_config_mode() -> ConfigMode {
    let mut cm = ConfigMode::new();
    let ctx = test_context();
    cm.process_events(&[VOL_DOWN, GAIN_DOWN], 0, &ctx);
    cm.process_events(&[], 1000, &ctx);
    cm.process_events(&[GAIN_UP], 1050, &ctx);
    cm.process_events(&[VOL_UP], 1100, &ctx);
    assert!(cm.is_active());
    cm
}

fn in_viewer() -> ConfigMode {
    let mut cm = in_config_mode();
    cm.process_events(&[VOL_DOWN], 2000, &test_context());
    cm.process_events(&[VOL_UP], 2100, &test_context());
    cm
}

#[test]
fn entering_config_mode_does_not_open_the_viewer() {
    assert_eq!(in_config_mode().viewed_preset(), None);
}

#[test]
fn short_press_opens_the_viewer_at_the_active_preset_and_closes_it() {
    let mut cm = in_viewer();
    assert_eq!(cm.viewed_preset(), Some(2));
    cm.process_events(&[VOL_DOWN], 3000, &test_context());
    cm.process_events(&[VOL_UP], 3100, &test_context());
    assert_eq!(cm.viewed_preset(), None);
    assert!(cm.is_active());
}

#[test]
fn viewer_opens_only_in_config_mode() {
    let mut cm = ConfigMode::new();
    cm.process_events(&[VOL_DOWN], 0, &test_context());
    cm.process_events(&[VOL_UP], 100, &test_context());
    assert_eq!(cm.viewed_preset(), None);
}

#[test]
fn long_press_and_press_with_gain_do_not_open_the_viewer() {
    let mut cm = in_config_mode();
    cm.process_events(&[VOL_DOWN], 2000, &test_context());
    cm.process_events(&[VOL_UP], 3000, &test_context());
    assert_eq!(cm.viewed_preset(), None);

    cm.process_events(&[VOL_DOWN], 4000, &test_context());
    cm.process_events(&[GAIN_DOWN], 4050, &test_context());
    cm.process_events(&[GAIN_UP], 4100, &test_context());
    cm.process_events(&[VOL_UP], 4150, &test_context());
    assert_eq!(cm.viewed_preset(), None);

    cm.process_events(&[GAIN_DOWN], 5000, &test_context());
    cm.process_events(&[VOL_DOWN], 5050, &test_context());
    cm.process_events(&[VOL_UP], 5100, &test_context());
    assert_eq!(cm.viewed_preset(), None);
}

#[test]
fn vol_scrolls_and_stops_at_both_ends() {
    let mut cm = in_viewer();
    let ctx = test_context();
    for expected in [3, 4, 4, 4] {
        let shown = cm.process_events(&[InputEvent::Vol(Pulse::Clockwise)], 2200, &ctx);
        assert!(shown.is_empty());
        assert_eq!(cm.viewed_preset(), Some(expected));
    }
    for expected in [3, 2, 1, 0, 0, 0] {
        cm.process_events(&[InputEvent::Vol(Pulse::CounterClockwise)], 2300, &ctx);
        assert_eq!(cm.viewed_preset(), Some(expected));
    }
    cm.process_events(&[InputEvent::Gain(Pulse::Clockwise)], 2400, &ctx);
    assert_eq!(cm.viewed_preset(), Some(0));
}

#[test]
fn viewer_works_without_presets() {
    let ctx = ConfigContext {
        preset_count: 0,
        active_preset: 0,
        ..test_context()
    };
    let mut cm = in_viewer();
    cm.process_events(&[InputEvent::Vol(Pulse::Clockwise)], 2200, &ctx);
    assert_eq!(cm.viewed_preset(), Some(0));
}

#[test]
fn controls_show_no_diagnostics_in_the_viewer() {
    let mut cm = in_viewer();
    let events = [
        InputEvent::ButtonA(Edge::Activate),
        InputEvent::ExpressionPedal1(2048),
    ];
    assert!(cm.process_events(&events, 2200, &test_context()).is_empty());
}

#[test]
fn leaving_config_mode_closes_the_viewer() {
    let mut cm = in_viewer();
    let ctx = test_context();
    cm.process_events(&[VOL_DOWN, GAIN_DOWN], 3000, &ctx);
    assert_eq!(cm.viewed_preset(), Some(2));
    cm.process_events(&[], 4000, &ctx);
    assert!(!cm.is_active());
    assert_eq!(cm.viewed_preset(), None);
    cm.process_events(&[VOL_UP, GAIN_UP], 4100, &ctx);
    assert_eq!(cm.viewed_preset(), None);
}

fn filter(gate: &mut InputGate, blocked: bool, events: &[InputEvent]) -> Vec<InputEvent> {
    let events = heapless::Vec::<InputEvent, 14>::from_slice(events).unwrap();
    gate.filter(blocked, &events).to_vec()
}

#[test]
fn gate_blocks_all_controls_in_the_viewer() {
    let events = [
        InputEvent::ButtonA(Edge::Activate),
        InputEvent::ButtonA(Edge::Deactivate),
        InputEvent::ButtonF(Edge::Activate),
        InputEvent::Vol(Pulse::Clockwise),
        InputEvent::Gain(Pulse::CounterClockwise),
        InputEvent::ExpressionPedal1(1),
        InputEvent::ExpressionPedal2(2),
    ];
    assert_eq!(filter(&mut InputGate::default(), true, &events), []);
    assert_eq!(filter(&mut InputGate::default(), false, &events), events);
}

#[test]
fn gate_keeps_press_and_release_together() {
    let down = [InputEvent::ButtonB(Edge::Activate)];
    let up = [InputEvent::ButtonB(Edge::Deactivate)];
    // Held while the viewer opens: the release still ends what the press started.
    let mut gate = InputGate::default();
    assert_eq!(filter(&mut gate, false, &down), down);
    assert_eq!(filter(&mut gate, true, &up), up);
    // Held while the viewer closes: there was no press, so no release either.
    assert_eq!(filter(&mut gate, true, &down), []);
    assert_eq!(filter(&mut gate, false, &up), []);
    assert_eq!(filter(&mut gate, false, &down), down);
    assert_eq!(filter(&mut gate, false, &up), up);
}
