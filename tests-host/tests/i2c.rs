// Host-side tests for src/i2c.rs with a simulated controller

#[path = "../../src/eeprom.rs"]
mod eeprom;
#[path = "../../src/i2c.rs"]
mod i2c;

use embedded_hal::i2c::I2c;
use i2c::{Bus, Controller, Error, Errors, READ, STOP};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

const DISPLAY: u8 = 0x3D;
const BYTE_US: u32 = 25;

/// Like the chip: after an abort, it discards commands until the flag is cleared.
#[derive(Default)]
struct Chip {
    now: Cell<u32>,
    step: Cell<u32>,
    fifo: VecDeque<u16>,
    next_byte_at: u32,
    sent: Vec<u16>,
    received: VecDeque<u8>,
    reads: u8,
    abort: bool,
    stop: bool,
    /// Don't acknowledge the byte with this number in the next transfer.
    fail_at: Option<usize>,
    stuck: bool,
    address: u8,
    recovered: usize,
}

impl Chip {
    fn run(&mut self) {
        while !self.stuck && self.now.get() >= self.next_byte_at {
            let Some(command) = self.fifo.pop_front() else { break };
            self.next_byte_at += BYTE_US;
            if self.fail_at == Some(self.sent.len()) {
                self.fail_at = None;
                self.fifo.clear();
                self.abort = true;
                self.stop = true;
                break;
            }
            self.sent.push(command);
            if command & READ != 0 {
                self.reads += 1;
                self.received.push_back(self.reads);
            }
            if command & STOP != 0 {
                self.stop = true;
            }
        }
    }
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<Chip>>);

impl Controller for Fake {
    fn now_us(&self) -> u32 {
        let mut chip = self.0.borrow_mut();
        chip.now.set(chip.now.get() + 1 + chip.step.take());
        chip.run();
        chip.now.get()
    }
    fn start(&mut self, address: u8) {
        let mut chip = self.0.borrow_mut();
        let now = chip.now.get();
        chip.address = address;
        chip.abort = false;
        chip.stop = false;
        chip.sent.clear();
        chip.fifo.clear();
        chip.next_byte_at = now + BYTE_US;
    }
    fn tx_full(&self) -> bool {
        self.0.borrow().fifo.len() >= 16
    }
    fn push(&mut self, command: u16) {
        let mut chip = self.0.borrow_mut();
        if !chip.abort {
            chip.fifo.push_back(command);
        }
    }
    fn pop(&mut self) -> Option<u8> {
        self.0.borrow_mut().received.pop_front()
    }
    fn take_abort(&mut self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().abort)
    }
    fn take_stop(&mut self) -> bool {
        std::mem::take(&mut self.0.borrow_mut().stop)
    }
    fn recover(&mut self) {
        let mut chip = self.0.borrow_mut();
        chip.stuck = false;
        chip.recovered += 1;
    }
}

fn setup() -> (Bus<Fake>, Rc<RefCell<Chip>>, &'static Errors) {
    let fake = Fake::default();
    let errors: &'static Errors = Box::leak(Box::new(Errors::new()));
    (Bus::new(fake.clone(), errors), fake.0, errors)
}

#[test]
fn write_sends_all_bytes_and_one_stop() {
    let (mut bus, chip, errors) = setup();
    for len in [1, 2, 16, 17, 65] {
        let data: Vec<u8> = (0..len).collect();
        assert_eq!(bus.write(DISPLAY, &data), Ok(()));
        let mut expected: Vec<u16> = data.iter().map(|b| u16::from(*b)).collect();
        *expected.last_mut().unwrap() |= STOP;
        assert_eq!(chip.borrow().sent, expected);
        assert_eq!(chip.borrow().address, DISPLAY);
    }
    assert_eq!(bus.write(DISPLAY, &[]), Ok(()));
    assert_eq!(errors.count(), 0);
}

#[test]
fn write_read() {
    let (mut bus, chip, _) = setup();
    let mut data = [0; 40];
    assert_eq!(bus.write_read(eeprom::ADDRESS, &[7, 8], &mut data), Ok(()));
    assert_eq!(data.to_vec(), (1..=40).collect::<Vec<u8>>());
    let sent = &chip.borrow().sent;
    assert_eq!(sent[..3], [7, 8, READ]);
    assert_eq!(sent.len(), 42);
    assert_eq!(sent.iter().filter(|c| **c & STOP != 0).count(), 1);
    assert_eq!(sent[41], READ | STOP);
}

#[test]
fn missing_acknowledge_is_reported_and_the_next_transfer_works() {
    for len in [4, 65] {
        for fail_at in 0..len {
            let (mut bus, chip, errors) = setup();
            chip.borrow_mut().fail_at = Some(fail_at);
            let data = vec![0x55; len];
            let byte = format!("byte {fail_at} of {len}");
            assert_eq!(bus.write(DISPLAY, &data), Err(Error::NoAcknowledge), "{byte}");
            assert!(errors.take_new());
            assert!(!errors.take_new());
            assert_eq!(bus.write(DISPLAY, &data), Ok(()), "after {byte}");
            assert_eq!(chip.borrow().sent.len(), len);
            assert_eq!(errors.count(), 1);
        }
    }
}

#[test]
fn stuck_transfer_ends_and_the_bus_recovers() {
    for len in [1, 65] {
        let (mut bus, chip, errors) = setup();
        chip.borrow_mut().stuck = true;
        let data = vec![0x55; len];
        assert_eq!(bus.write(DISPLAY, &data), Err(Error::Timeout));
        assert!(chip.borrow().now.get() < 25_000);
        assert_eq!(chip.borrow().recovered, 1);
        assert_eq!(errors.count(), 1);
        assert_eq!(bus.write(DISPLAY, &data), Ok(()));
    }
}

#[test]
fn a_long_interruption_is_not_a_timeout() {
    let (mut bus, chip, errors) = setup();
    chip.borrow().step.set(1_000_000);
    assert_eq!(bus.write(DISPLAY, &[1, 2, 3]), Ok(()));
    assert_eq!(errors.count(), 0);
}

#[test]
fn eeprom_errors_are_not_display_errors() {
    let (mut bus, chip, errors) = setup();
    chip.borrow_mut().fail_at = Some(0);
    assert!(bus.write(eeprom::ADDRESS, &[0]).is_err());
    assert_eq!(errors.count(), 0);
}
