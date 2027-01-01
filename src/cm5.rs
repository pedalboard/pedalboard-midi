//! Status of the CM5, as far as the controller knows it.
//!
//! The bridge on the CM5 sends its status every second and on every change. Before that,
//! text on the serial console shows that a CM5 is starting. Without a CM5 neither arrives,
//! and the controller shows nothing.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering::Relaxed};

/// Time without a status until the CM5 counts as lost.
const STATUS_TIMEOUT_MS: u32 = 5_000;
/// Time from the first console text until the status has to arrive.
const START_TIMEOUT_MS: u32 = 30_000;
/// Characters on the console that count as text. Interference causes only a few.
const MIN_CONSOLE_TEXT: u8 = 16;

const BUSY: u8 = 0;
const SAFE_TO_POWER_OFF: u8 = 2;
const PROBLEM: u8 = 3;
const GIG: u8 = 0x10;

/// The status badge on the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// Studio mode and everything is fine, or there is no CM5.
    None,
    /// Gig mode, but the power must not be cut.
    Gig,
    /// Gig mode, and the power can be cut.
    GigSafe,
    /// Starting or changing the mode.
    Busy,
    /// The rig isn't loaded, or the CM5 doesn't answer.
    Problem,
}

/// Written when messages arrive, read by the display and input tasks.
pub struct Cm5 {
    /// Mode and health in one value, so that they always belong together.
    status: AtomicU8,
    /// When the last status arrived, 0 for never.
    status_at: AtomicU32,
    console_text: AtomicU8,
    console_at: AtomicU32,
    request_failed: AtomicBool,
}

impl Cm5 {
    pub const fn new() -> Self {
        Self {
            status: AtomicU8::new(0),
            status_at: AtomicU32::new(0),
            console_text: AtomicU8::new(0),
            console_at: AtomicU32::new(0),
            request_failed: AtomicBool::new(false),
        }
    }

    /// Take over a status from the bridge: `F0 7D 02 <mode> <health> F7`.
    /// Returns false for any other message.
    pub fn handle_sysex(&self, sysex: &[u8], now_ms: u32) -> bool {
        match *sysex {
            [0xF0, 0x7D, 0x02, mode @ 0..=1, health @ 0..=PROBLEM, 0xF7] => {
                self.status.store(mode * GIG + health, Relaxed);
                self.status_at.store(now_ms.max(1), Relaxed);
                true
            }
            _ => false,
        }
    }

    /// Text from the serial console of the CM5.
    pub fn handle_console(&self, data: &[u8], now_ms: u32) {
        let text = data.iter().filter(|b| matches!(b, b' '..=b'~')).count();
        let before = self.console_text.load(Relaxed);
        if before >= MIN_CONSOLE_TEXT {
            return;
        }
        let total = before.saturating_add(text.min(u8::MAX as usize) as u8);
        if total >= MIN_CONSOLE_TEXT {
            self.console_at.store(now_ms.max(1), Relaxed);
        }
        self.console_text.store(total, Relaxed);
    }

    pub fn is_gig(&self) -> bool {
        self.status.load(Relaxed) & GIG != 0
    }

    pub fn badge(&self, now_ms: u32) -> Badge {
        let passed = |since: u32, limit| now_ms.wrapping_sub(since) as i32 > limit as i32;
        let (status_at, console_at) = (self.status_at.load(Relaxed), self.console_at.load(Relaxed));
        let status = self.status.load(Relaxed);
        if status_at == 0 {
            return match console_at {
                0 => Badge::None,
                at if passed(at, START_TIMEOUT_MS) => Badge::Problem,
                _ => Badge::Busy,
            };
        }
        if passed(status_at, STATUS_TIMEOUT_MS) {
            return Badge::Problem;
        }
        match (status & GIG != 0, status & !GIG) {
            (_, BUSY) => Badge::Busy,
            (_, PROBLEM) => Badge::Problem,
            (true, SAFE_TO_POWER_OFF) => Badge::GigSafe,
            (true, _) => Badge::Gig,
            (false, _) => Badge::None,
        }
    }

    /// The message that asks the CM5 to change to the other mode. The display follows
    /// when the CM5 answers.
    pub fn request_other_mode(&self, now_ms: u32) -> [u8; 5] {
        let status_at = self.status_at.load(Relaxed);
        let age = now_ms.wrapping_sub(status_at) as i32;
        if status_at == 0 || age > STATUS_TIMEOUT_MS as i32 {
            self.request_failed.store(true, Relaxed);
        }
        [0xF0, 0x7D, 0x01, !self.is_gig() as u8, 0xF7]
    }

    /// Whether a mode was requested without a CM5 that could answer. Reset by reading.
    pub fn take_failed_request(&self) -> bool {
        let failed = self.request_failed.load(Relaxed);
        if failed {
            self.request_failed.store(false, Relaxed);
        }
        failed
    }
}

impl Default for Cm5 {
    fn default() -> Self {
        Self::new()
    }
}
