//! Gig mode, as the controller knows it.
//!
//! The controller requests a mode with a SysEx message, and the bridge on the CM5 sends
//! the same message to tell the mode it is in. Without a CM5, no message arrives.

use core::sync::atomic::{AtomicBool, Ordering};

/// Whether gig mode is active. Starts in studio mode.
pub struct GigMode(AtomicBool);

impl GigMode {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub fn is_active(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, active: bool) {
        self.0.store(active, Ordering::Relaxed);
    }

    /// Take over the mode from the bridge. Returns false for any other message.
    pub fn handle_sysex(&self, sysex: &[u8]) -> bool {
        match sysex {
            [0xF0, 0x7D, 0x01, active @ (0 | 1), 0xF7] => {
                self.set(*active == 1);
                true
            }
            _ => false,
        }
    }
}

impl Default for GigMode {
    fn default() -> Self {
        Self::new()
    }
}

/// The message that requests a mode.
pub const fn message(active: bool) -> [u8; 5] {
    [0xF0, 0x7D, 0x01, active as u8, 0xF7]
}
