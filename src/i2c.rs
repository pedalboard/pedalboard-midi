//! I²C transfers that always end.
//!
//! The functions of `rp2040-hal` wait without a time limit, and they miss an error in the
//! last bytes of a transfer. Here every wait is limited, and every transfer is checked.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use embedded_hal::i2c::{self, ErrorKind, ErrorType, I2c, NoAcknowledgeSource, Operation};

/// A full FIFO of 16 bytes takes 0.4 ms at 400 kHz.
const TIMEOUT_US: u32 = 10_000;

/// Commands for the TX FIFO, in addition to the data in the lowest 8 bits.
pub const READ: u16 = 1 << 8;
pub const STOP: u16 = 1 << 9;

/// The registers of the I²C controller.
pub trait Controller {
    fn now_us(&self) -> u32;
    /// Set the address and forget the state of the previous transfer.
    fn start(&mut self, address: u8);
    fn tx_full(&self) -> bool;
    fn push(&mut self, command: u16);
    fn pop(&mut self) -> Option<u8>;
    /// Whether the transfer was aborted, e.g. without an acknowledge. Resets the flag.
    fn take_abort(&mut self) -> bool;
    /// Whether the transfer has ended. Resets the flag.
    fn take_stop(&mut self) -> bool;
    /// Reset the controller and free the bus.
    fn recover(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NoAcknowledge,
    Timeout,
}

impl i2c::Error for Error {
    fn kind(&self) -> ErrorKind {
        match self {
            Error::NoAcknowledge => ErrorKind::NoAcknowledge(NoAcknowledgeSource::Unknown),
            Error::Timeout => ErrorKind::Other,
        }
    }
}

/// Errors of the displays. Used by tasks of one priority only.
pub struct Errors {
    count: AtomicU32,
    new: AtomicBool,
}

impl Errors {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self {
            count: AtomicU32::new(0),
            new: AtomicBool::new(false),
        }
    }

    fn add(&self) {
        self.count
            .store(self.count.load(Relaxed).saturating_add(1), Relaxed);
        self.new.store(true, Relaxed);
    }

    pub fn count(&self) -> u32 {
        self.count.load(Relaxed)
    }

    /// Whether there was an error since the last call.
    pub fn take_new(&self) -> bool {
        let new = self.new.load(Relaxed);
        self.new.store(false, Relaxed);
        new
    }
}

pub struct Bus<C> {
    controller: C,
    errors: &'static Errors,
}

impl<C: Controller> Bus<C> {
    pub fn new(controller: C, errors: &'static Errors) -> Self {
        Self { controller, errors }
    }

    fn transfer(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        let mut left: usize = operations
            .iter()
            .map(|o| match o {
                Operation::Read(data) => data.len(),
                Operation::Write(data) => data.len(),
            })
            .sum();
        if left == 0 {
            return Ok(());
        }
        // The controller sends a repeated start when the direction changes.
        self.controller.start(address);
        let mut push = |bus: &mut Self, command: u16| {
            left -= 1;
            bus.wait(|c| (!c.tx_full()).then_some(()))?;
            let stop = if left == 0 { STOP } else { 0 };
            bus.controller.push(command | stop);
            Ok(())
        };
        for operation in operations {
            match operation {
                Operation::Write(data) => {
                    for byte in data.iter() {
                        push(self, u16::from(*byte))?;
                    }
                }
                Operation::Read(data) => {
                    for byte in data.iter_mut() {
                        push(self, READ)?;
                        *byte = self.wait(C::pop)?;
                    }
                }
            }
        }
        self.wait(|c| c.take_stop().then_some(()))?;
        // The abort may have come between the last check and the stop.
        if self.controller.take_abort() {
            return Err(Error::NoAcknowledge);
        }
        Ok(())
    }

    /// Wait for a result, an abort or the timeout.
    fn wait<T>(&mut self, mut poll: impl FnMut(&mut C) -> Option<T>) -> Result<T, Error> {
        let start = self.controller.now_us();
        loop {
            // Read the time first: another task may interrupt this one for a long time.
            let late = self.controller.now_us().wrapping_sub(start) > TIMEOUT_US;
            if self.controller.take_abort() {
                // The controller ends the transfer by itself.
                while !self.controller.take_stop() {
                    if self.controller.now_us().wrapping_sub(start) > 2 * TIMEOUT_US {
                        return Err(Error::Timeout);
                    }
                }
                return Err(Error::NoAcknowledge);
            }
            if let Some(result) = poll(&mut self.controller) {
                return Ok(result);
            }
            if late {
                return Err(Error::Timeout);
            }
        }
    }
}

impl<C> ErrorType for Bus<C> {
    type Error = Error;
}

impl<C: Controller> I2c for Bus<C> {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), Error> {
        let result = self.transfer(address, operations);
        if result == Err(Error::Timeout) {
            self.controller.recover();
        }
        // A missing EEPROM or its write cycle is not an error.
        if result.is_err() && address != crate::eeprom::ADDRESS {
            self.errors.add();
        }
        result
    }
}
