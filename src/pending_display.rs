//! Values waiting to be drawn. Only the newest one per display is kept, because drawing
//! takes longer than the next encoder step.

use midi_controller::engine::{DisplayEvent, DisplaySide};

#[derive(Debug, Default)]
pub struct PendingDisplay {
    left: Option<DisplayEvent>,
    right: Option<DisplayEvent>,
    /// Shown on both displays.
    bpm: Option<DisplayEvent>,
}

impl PendingDisplay {
    pub const fn new() -> Self {
        Self {
            left: None,
            right: None,
            bpm: None,
        }
    }

    pub fn put(&mut self, event: DisplayEvent) {
        match &event {
            DisplayEvent::EncoderOverlay { side, .. }
            | DisplayEvent::AnalogOverlay { side, .. } => {
                self.bpm = None;
                match side {
                    DisplaySide::L => self.left = Some(event),
                    DisplaySide::R => self.right = Some(event),
                }
            }
            DisplayEvent::BpmOverlay { .. } => {
                *self = Self::new();
                self.bpm = Some(event);
            }
            // Shown all the time in the performance view.
            DisplayEvent::LongPressHint { .. } | DisplayEvent::LongPressCancel => {}
        }
    }

    /// Take everything that has to be drawn now.
    pub fn take(&mut self) -> impl Iterator<Item = DisplayEvent> {
        [self.left.take(), self.right.take(), self.bpm.take()]
            .into_iter()
            .flatten()
    }
}
