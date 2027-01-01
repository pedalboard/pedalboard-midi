// Host-side tests for src/preset_viewer.rs

#[path = "../../src/preset_viewer.rs"]
mod preset_viewer;

use heapless::{String, Vec};
use midi_controller::config::*;
use preset_viewer::{Screens, COLUMNS, LINES};

fn button(label: &str, on_press: &[Action], on_long_press: &[Action]) -> ButtonConfig {
    ButtonConfig {
        label: String::try_from(label).unwrap(),
        on_press: Vec::from_slice(on_press).unwrap(),
        on_release: Vec::new(),
        on_long_press: Vec::from_slice(on_long_press).unwrap(),
        color: Default::default(),
        mode: ButtonMode::Momentary,
        cycle_values: Vec::new(),
        listen_cc: None,
    }
}

fn midi(data: [u8; 3]) -> Action {
    Action::Midi { data, len: 3 }
}

fn ballad() -> Preset {
    let mut preset = Preset {
        name: String::try_from("Ballad").unwrap(),
        bpm: 72,
        ..Default::default()
    };
    for b in [
        button("Clean", &[midi([0xC0, 0, 0])], &[Action::PresetPrev]),
        button("Crunch", &[midi([0xC0, 1, 0])], &[]),
        button("Lead", &[midi([0xC0, 2, 0])], &[]),
        button("Reverb", &[midi([0xB0, 80, 127])], &[]),
        button("Delay", &[midi([0xB0, 81, 127])], &[Action::PresetPrev]),
        button("Boost", &[midi([0xB0, 82, 127])], &[Action::PresetNext]),
    ] {
        preset.buttons.push(b).unwrap();
    }
    for (label, cc) in [("Volume", 7), ("Gain", 20)] {
        let encoder = EncoderConfig {
            label: String::try_from(label).unwrap(),
            action: EncoderAction::Cc { cc, channel: 1, min: 0, max: 127 },
            ..Default::default()
        };
        preset.encoders.push(encoder).unwrap();
    }
    for (label, channel) in [("", 0), ("Wah", 1)] {
        let pedal = AnalogConfig {
            label: String::try_from(label).unwrap(),
            cc: 11,
            channel,
            min: 0,
            max: 127,
        };
        preset.analog.push(pedal).unwrap();
    }
    preset
}

fn config(presets: usize) -> Config {
    let mut config = Config::default();
    for i in 0..presets {
        let mut preset = Preset::default();
        preset.name = String::try_from(format!("Song {}", i + 1).as_str()).unwrap();
        config.presets.push(preset).ok().unwrap();
    }
    config
}

fn trimmed(text: &str) -> std::vec::Vec<&str> {
    text.lines().map(|line| line.trim_end()).collect()
}

fn assert_fits(text: &str) {
    assert!(text.lines().count() <= LINES, "{text}");
    for line in text.lines() {
        assert!(line.chars().count() <= COLUMNS, "{line:?}");
    }
}

#[test]
fn shows_list_and_details() {
    let mut config = config(3);
    config.presets[0] = ballad();
    let screens = Screens::new(&config, 0, 1);
    assert_eq!(
        trimmed(&screens.list),
        ["Presets          1/3", "", "> 1 Ballad", "  2 Song 2         *", "  3 Song 3"]
    );
    assert_eq!(
        trimmed(&screens.details),
        [
            "Ballad        72 BPM",
            "",
            "A Clean      PC 0  +",
            "B Crunch     PC 1",
            "C Lead       PC 2",
            "D Reverb     CC 80",
            "E Delay      CC 81 +",
            "F Boost      CC 82 +",
            "",
            "Vol  Volume  CC 7",
            "Gain Gain    CC 20",
            "Exp1 Wah     CC 11",
            "Exp2 -",
        ]
    );
}

#[test]
fn list_scrolls_with_the_viewed_preset() {
    let config = config(32);
    for viewed in 0..32u8 {
        let list = Screens::new(&config, viewed, 0).list;
        assert_fits(&list);
        assert_eq!(list.lines().count(), LINES);
        let marked = format!(">{:>2} Song {} ", viewed + 1, viewed + 1);
        assert!(list.contains(&marked), "{list}");
    }
    assert!(Screens::new(&config, 0, 0).list.contains("\n> 1 Song 1 "));
    assert!(Screens::new(&config, 31, 31).list.contains("\n>32 Song 32        *"));
}

#[test]
fn everything_fits_with_the_longest_texts() {
    for long in ["WWWWWWWWWWWWWWWW", "éééééééé", "🎸🎸🎸🎸"] {
        let mut preset = ballad();
        preset.name = String::try_from(long).unwrap();
        preset.bpm = 300;
        for b in &mut preset.buttons {
            b.label = preset.name.clone();
            b.on_press = Vec::from_slice(&[midi([0x90, 127, 127])]).unwrap();
            b.on_long_press.push(Action::PresetNext).unwrap();
        }
        for e in &mut preset.encoders {
            e.label = preset.name.clone();
            e.action = EncoderAction::Cc { cc: 127, channel: 16, min: 0, max: 127 };
        }
        for a in &mut preset.analog {
            a.label = preset.name.clone();
            a.cc = 127;
            a.channel = 16;
        }
        let mut config = Config::default();
        while config.presets.push(preset.clone()).is_ok() {}
        let screens = Screens::new(&config, 31, 31);
        assert_fits(&screens.list);
        assert_fits(&screens.details);
        assert_eq!(screens.list.lines().count(), LINES);
        assert_eq!(screens.details.lines().count(), LINES);
        assert!(screens.details.ends_with("CC 127"), "{}", screens.details);
    }
}

#[test]
fn empty_configurations_are_shown() {
    let screens = Screens::new(&Config::default(), 0, 0);
    assert_eq!(screens.list.as_str(), "No presets");
    assert_eq!(screens.details.as_str(), "");

    let mut config = Config::default();
    config.presets.push(Preset::default()).ok().unwrap();
    let screens = Screens::new(&config, 0, 0);
    assert_eq!(trimmed(&screens.list)[2], "> 1 -              *");
    assert_eq!(
        trimmed(&screens.details),
        ["-", "", "A -", "B -", "C -", "D -", "E -", "F -", "", "Vol  -", "Gain -", "Exp1 -", "Exp2 -"]
    );
}

#[test]
fn button_values() {
    let led = Action::SetLed {
        color: Default::default(),
        animation: Default::default(),
    };
    for (actions, expected) in [
        (&[led, Action::Delay(5), midi([0xB3, 9, 0])][..], "CC 9"),
        (&[Action::PresetSelect(0)], "P 1"),
        (&[Action::PresetNext], "Next"),
        (&[Action::TapTempo], "Tap"),
        (&[Action::CcCycle { cc: 5, channel: 1, reverse: false }], "CC 5"),
        (&[midi([0xE0, 0, 0])], "MIDI"),
        (&[], ""),
    ] {
        let mut config = config(1);
        config.presets[0].buttons.push(button("X", actions, &[])).unwrap();
        let details = Screens::new(&config, 0, 0).details;
        let line = format!("A X          {expected}");
        assert_eq!(trimmed(&details)[2], line.trim_end());
    }
}
