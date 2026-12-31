// Host-side tests for src/eeprom.rs with simulated EEPROMs

#[path = "../../src/eeprom.rs"]
mod eeprom;

use eeprom::Eeprom;
use embedded_hal::i2c::{ErrorKind, ErrorType, I2c, Operation};
use midi_controller::state::{DefaultPresetState, DefaultPresetStateStore, EEPROM_SIZE_FULL};

/// Simulates the address counter, the page rollover and the write cycle.
struct Chip {
    memory: Vec<u8>,
    address_size: usize,
    page_size: usize,
    counter: usize,
    busy: bool,
    writes: usize,
}

impl Chip {
    fn at24cs01() -> Self {
        Self::new(128, 1, 8)
    }

    fn at24cs32() -> Self {
        Self::new(4096, 2, 32)
    }

    fn new(size: usize, address_size: usize, page_size: usize) -> Self {
        Chip {
            memory: vec![0xFF; size],
            address_size,
            page_size,
            counter: 0,
            busy: false,
            writes: 0,
        }
    }

    fn power_cycle(&mut self, counter: usize) {
        self.busy = false;
        self.counter = counter;
    }
}

impl ErrorType for Chip {
    type Error = ErrorKind;
}

impl I2c for Chip {
    fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        assert_eq!(address, 0x50);
        if self.busy {
            return Err(ErrorKind::Other);
        }
        let size = self.memory.len();
        let last = operations.len() - 1;
        for (i, operation) in operations.iter_mut().enumerate() {
            match operation {
                Operation::Write(bytes) => {
                    // An incomplete address leaves the counter unchanged
                    if bytes.len() < self.address_size {
                        continue;
                    }
                    let (address, data) = bytes.split_at(self.address_size);
                    self.counter = address.iter().fold(0, |a, b| a << 8 | *b as usize) % size;
                    // Data is only stored if a stop condition follows, not a repeated start
                    if i != last || data.is_empty() {
                        continue;
                    }
                    assert!(data.len() <= self.page_size);
                    let page = self.counter - self.counter % self.page_size;
                    for byte in data {
                        self.memory[self.counter] = *byte;
                        self.counter = page + (self.counter + 1) % self.page_size;
                    }
                    self.writes += 1;
                    self.busy = true;
                }
                Operation::Read(buf) => {
                    for byte in buf.iter_mut() {
                        *byte = self.memory[self.counter];
                        self.counter = (self.counter + 1) % size;
                    }
                }
            }
        }
        Ok(())
    }
}

/// The closure of `detect` can't reach the chip, so this wrapper ends the write cycle.
struct Bus<'a> {
    chip: &'a mut Chip,
    waited: &'a std::cell::Cell<bool>,
}

impl ErrorType for Bus<'_> {
    type Error = ErrorKind;
}

impl I2c for Bus<'_> {
    fn transaction(
        &mut self,
        address: u8,
        operations: &mut [Operation<'_>],
    ) -> Result<(), ErrorKind> {
        if self.waited.take() {
            self.chip.busy = false;
        }
        self.chip.transaction(address, operations)
    }
}

fn detect(chip: &mut Chip) -> Eeprom {
    let waited = std::cell::Cell::new(false);
    let result = Eeprom::detect(
        &mut Bus {
            chip,
            waited: &waited,
        },
        || waited.set(true),
    );
    chip.busy = false;
    result
}

fn store_with_state() -> DefaultPresetStateStore {
    let mut store = DefaultPresetStateStore::new();
    for i in 0..32 {
        let mut state = DefaultPresetState::default();
        state.button_active[i % 6] = true;
        state.encoder_values[0] = i as u8;
        store.set_state(i, state);
    }
    store
}

fn save(eeprom: Eeprom, chip: &mut Chip, store: &DefaultPresetStateStore) {
    let mut buf = [0u8; EEPROM_SIZE_FULL];
    let buf = &mut buf[..eeprom.size()];
    store.to_eeprom(buf);
    for (page, data) in buf.chunks(eeprom.page_size()).enumerate() {
        eeprom.write_page(chip, page, data).unwrap();
        chip.busy = false;
    }
}

fn load(eeprom: Eeprom, chip: &mut Chip) -> Option<Vec<u8>> {
    let mut buf = [0u8; EEPROM_SIZE_FULL];
    let buf = &mut buf[..eeprom.size()];
    eeprom.read(chip, buf).unwrap();
    let store = DefaultPresetStateStore::from_eeprom(buf)?;
    let mut all = vec![0u8; EEPROM_SIZE_FULL];
    store.to_eeprom(&mut all);
    Some(all)
}

fn saved_presets(all: &[u8]) -> usize {
    all[2..]
        .chunks(14)
        .filter(|s| s[..6].iter().any(|b| *b == 1))
        .count()
}

#[test]
fn blank_chips_are_detected() {
    for counter in [0, 1, 31, 127] {
        let mut chip = Chip::at24cs01();
        chip.power_cycle(counter);
        assert_eq!(detect(&mut chip), Eeprom::Small);
    }
    for counter in [0, 1, 31, 255, 4095] {
        let mut chip = Chip::at24cs32();
        chip.power_cycle(counter);
        assert_eq!(detect(&mut chip), Eeprom::Large);
    }
}

#[test]
fn small_chip_keeps_nine_presets_over_a_power_cycle() {
    let mut chip = Chip::at24cs01();
    let eeprom = detect(&mut chip);
    save(eeprom, &mut chip, &store_with_state());
    chip.power_cycle(77);
    let writes = chip.writes;
    assert_eq!(detect(&mut chip), Eeprom::Small);
    assert_eq!(chip.writes, writes, "valid state must not be overwritten");
    assert_eq!(saved_presets(&load(Eeprom::Small, &mut chip).unwrap()), 9);
}

#[test]
fn large_chip_keeps_all_presets_over_a_power_cycle() {
    for counter in [0, 1, 100, 4095] {
        let mut chip = Chip::at24cs32();
        let eeprom = detect(&mut chip);
        save(eeprom, &mut chip, &store_with_state());
        chip.power_cycle(counter);
        let writes = chip.writes;
        assert_eq!(detect(&mut chip), Eeprom::Large);
        assert_eq!(chip.writes, writes, "valid state must not be overwritten");
        assert_eq!(saved_presets(&load(Eeprom::Large, &mut chip).unwrap()), 32);
    }
}

#[test]
fn large_chip_written_by_old_firmware_is_detected() {
    // Old firmware: 1-byte word address and 8 data bytes
    let mut buf = [0u8; 128];
    store_with_state().to_eeprom(&mut buf);
    let mut chip = Chip::at24cs32();
    for (page, data) in buf.chunks(8).enumerate() {
        let mut bytes = vec![(page * 8) as u8];
        bytes.extend_from_slice(data);
        chip.write(0x50, &bytes).unwrap();
        chip.busy = false;
    }
    for counter in 0..4096 {
        let mut copy = Chip::at24cs32();
        copy.memory = chip.memory.clone();
        copy.power_cycle(counter);
        assert_eq!(detect(&mut copy), Eeprom::Large, "counter {counter}");
    }
}

#[test]
fn state_of_the_previous_firmware_is_restored() {
    let mut chip = Chip::at24cs01();
    store_with_state().to_eeprom(&mut chip.memory);
    assert_eq!(chip.memory[0], 0xE2);
    assert_eq!(detect(&mut chip), Eeprom::Small);
    assert_eq!(saved_presets(&load(Eeprom::Small, &mut chip).unwrap()), 9);
}

#[test]
fn missing_chip() {
    let mut chip = Chip::at24cs32();
    chip.busy = true; // does not answer
    assert_eq!(Eeprom::detect(&mut chip, || {}), Eeprom::Missing);
    assert_eq!(Eeprom::Missing.size(), 0);
}
