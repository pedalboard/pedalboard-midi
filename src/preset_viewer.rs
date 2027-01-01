//! Text of the preset viewer in config mode: all presets on the left display, the details of
//! one preset on the right display. Both fit on one screen with the 6x9 font.

use core::fmt::Write;
use heapless::String;
use midi_controller::config::{Action, AnalogConfig, ButtonConfig, Config, EncoderAction, Preset};

/// Characters per line.
pub const COLUMNS: usize = 20;
/// Lines per display.
pub const LINES: usize = 13;
/// Presets that are visible at the same time, below the title and an empty line.
const LIST_ROWS: usize = LINES - 2;

/// Labels can contain characters with more than one byte.
type Text = String<{ (COLUMNS + 1) * LINES + 128 }>;
type Value = String<8>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screens {
    pub list: Text,
    pub details: Text,
}

impl Screens {
    pub fn new(config: &Config, viewed: u8, active: u8) -> Self {
        let mut screens = Self {
            list: Text::new(),
            details: Text::new(),
        };
        // Writing only fails when the text is full.
        write_list(&mut screens.list, config, viewed as usize, active as usize).ok();
        if let Some(preset) = config.presets.get(viewed as usize) {
            write_details(&mut screens.details, preset).ok();
        }
        screens
    }
}

fn write_list(
    out: &mut Text,
    config: &Config,
    viewed: usize,
    active: usize,
) -> Result<(), core::fmt::Error> {
    let count = config.presets.len();
    if count == 0 {
        return out.write_str("No presets");
    }
    let mut position: Value = Value::new();
    write!(position, "{}/{}", viewed + 1, count)?;
    writeln!(out, "{:<12}{:>8}", "Presets", position)?;

    let first = viewed
        .saturating_sub(LIST_ROWS / 2)
        .min(count.saturating_sub(LIST_ROWS));
    let rows = config.presets.iter().enumerate();
    for (i, preset) in rows.skip(first).take(LIST_ROWS) {
        write!(
            out,
            "\n{}{:>2} {:<14.14} {}",
            if i == viewed { '>' } else { ' ' },
            i + 1,
            or_dash(&preset.name),
            if i == active { '*' } else { ' ' },
        )?;
    }
    Ok(())
}

fn write_details(out: &mut Text, preset: &Preset) -> Result<(), core::fmt::Error> {
    let name = or_dash(&preset.name);
    if preset.bpm == 0 {
        writeln!(out, "{name}")?;
    } else {
        writeln!(out, "{:<12.12} {:>3} BPM", name, preset.bpm)?;
    }

    for (i, letter) in ('A'..='F').enumerate() {
        match preset.buttons.get(i).filter(|b| is_used(b)) {
            Some(b) => {
                let more = if b.on_long_press.is_empty() { ' ' } else { '+' };
                let (label, value) = (or_dash(&b.label), button_value(b));
                write!(out, "\n{letter} {label:<10.10} {value:<6}{more}")?;
            }
            None => write!(out, "\n{letter} -")?,
        }
    }
    out.write_str("\n")?;

    for (i, name) in ["Vol", "Gain"].iter().enumerate() {
        let encoder = preset.encoders.get(i).filter(|e| e.is_set());
        let value = encoder.map(|e| encoder_value(&e.action));
        write_control(out, name, encoder.map(|e| e.label.as_str()), value)?;
    }
    // Pedal 1 is the second analog input.
    for (i, name) in [(1, "Exp1"), (0, "Exp2")] {
        let pedal: Option<&AnalogConfig> = preset.analog.get(i).filter(|a| a.is_set());
        let value = pedal.map(|a| numbered("CC", a.cc.into()));
        write_control(out, name, pedal.map(|a| a.label.as_str()), value)?;
    }
    Ok(())
}

fn write_control(
    out: &mut Text,
    name: &str,
    label: Option<&str>,
    value: Option<Value>,
) -> Result<(), core::fmt::Error> {
    match (label, value) {
        (Some(label), Some(value)) => {
            write!(out, "\n{name:<4} {:<7.7} {value}", or_dash(label))
        }
        _ => write!(out, "\n{name:<4} -"),
    }
}

fn or_dash(label: &str) -> &str {
    if label.is_empty() {
        "-"
    } else {
        label
    }
}

fn is_used(button: &ButtonConfig) -> bool {
    !(button.label.is_empty()
        && button.on_press.is_empty()
        && button.on_release.is_empty()
        && button.on_long_press.is_empty()
        && button.cycle_values.is_empty())
}

fn numbered(kind: &str, number: u16) -> Value {
    let mut value = Value::new();
    write!(value, "{kind} {number}").ok();
    value
}

/// The first thing the button does when it is pressed.
fn button_value(button: &ButtonConfig) -> Value {
    let action = button
        .on_press
        .iter()
        .find(|a| !matches!(a, Action::SetLed { .. } | Action::Delay(_)));
    let text = match action {
        Some(Action::Midi { data, .. }) => {
            return match data[0] & 0xF0 {
                0x80 | 0x90 => numbered("Nt", data[1].into()),
                0xB0 => numbered("CC", data[1].into()),
                0xC0 => numbered("PC", data[1].into()),
                _ => Value::try_from("MIDI").unwrap_or_default(),
            }
        }
        Some(Action::CcCycle { cc, .. }) => return numbered("CC", (*cc).into()),
        // Counts from 1 like the list.
        Some(Action::PresetSelect(index)) => return numbered("P", u16::from(*index) + 1),
        Some(Action::PresetNext) => "Next",
        Some(Action::PresetPrev) => "Prev",
        Some(Action::BankUp) => "Bank+",
        Some(Action::BankDown) => "Bank-",
        Some(Action::TapTempo) => "Tap",
        Some(Action::ClockStart) => "Start",
        Some(Action::ClockStop) => "Stop",
        Some(Action::ClockToggle) => "Clock",
        Some(Action::SetLed { .. } | Action::Delay(_)) | None => "",
    };
    Value::try_from(text).unwrap_or_default()
}

fn encoder_value(action: &EncoderAction) -> Value {
    match action {
        EncoderAction::Cc { cc, .. } => numbered("CC", *cc),
        EncoderAction::CcRelative { cc, .. } => numbered("CC", (*cc).into()),
        EncoderAction::PresetScroll => Value::try_from("Preset").unwrap_or_default(),
    }
}
