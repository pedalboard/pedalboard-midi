//! EEPROM for the runtime state, at I²C address 0x50.
//!
//! Two sizes are supported and detected at boot:
//! - AT24CS01: 128 bytes, 1-byte word address, 8-byte pages
//! - AT24CS32: 4 KB, 2-byte word address, 32-byte pages

use embedded_hal::i2c::I2c;
use midi_controller::state::{EEPROM_MAGIC_FULL, EEPROM_MAGIC_PARTIAL, EEPROM_SIZE_FULL};

pub const ADDRESS: u8 = 0x50;
const MAX_PAGE_SIZE: usize = 32;
/// Written to an EEPROM without valid state, to find out how it is addressed.
const PROBE: u8 = 0xA5;

/// Longest write cycle of both types.
pub const WRITE_CYCLE_MS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eeprom {
    /// No answer, the runtime state is not stored.
    Missing,
    /// AT24CS01, keeps the state of the first presets.
    Small,
    /// AT24CS32, keeps the state of all presets.
    Large,
}

impl Eeprom {
    /// Find out which EEPROM is fitted.
    ///
    /// Valid state is recognized by its magic and only read. Without valid state there is nothing
    /// to lose, so the first bytes are overwritten. The bytes `0x00 0x00 PROBE` are
    /// - address 0 and the data `0x00 PROBE` for the small type
    /// - address 0x0000 and the data `PROBE` for the large type
    ///
    /// `wait_write_cycle` has to wait at least [`WRITE_CYCLE_MS`].
    pub fn detect<I: I2c>(i2c: &mut I, mut wait_write_cycle: impl FnMut()) -> Self {
        let mut first = [0u8; 1];
        if i2c.write_read(ADDRESS, &[0], &mut first).is_err() {
            return Eeprom::Missing;
        }
        if first[0] == EEPROM_MAGIC_PARTIAL {
            return Eeprom::Small;
        }
        if i2c.write_read(ADDRESS, &[0, 0], &mut first).is_ok() && first[0] == EEPROM_MAGIC_FULL {
            return Eeprom::Large;
        }

        if i2c.write(ADDRESS, &[0, 0, PROBE]).is_err() {
            return Eeprom::Missing;
        }
        wait_write_cycle();
        let mut two = [0u8; 2];
        if i2c.write_read(ADDRESS, &[0], &mut two).is_ok() && two == [0, PROBE] {
            return Eeprom::Small;
        }
        if i2c.write_read(ADDRESS, &[0, 0], &mut first).is_ok() && first[0] == PROBE {
            return Eeprom::Large;
        }
        Eeprom::Missing
    }

    /// Number of bytes used for the runtime state.
    pub const fn size(self) -> usize {
        match self {
            Eeprom::Missing => 0,
            Eeprom::Small => 128,
            Eeprom::Large => EEPROM_SIZE_FULL,
        }
    }

    pub const fn page_size(self) -> usize {
        match self {
            Eeprom::Missing | Eeprom::Small => 8,
            Eeprom::Large => MAX_PAGE_SIZE,
        }
    }

    /// Read from the start of the EEPROM.
    pub fn read<I: I2c>(self, i2c: &mut I, buf: &mut [u8]) -> Result<(), I::Error> {
        match self {
            Eeprom::Missing => Ok(()),
            Eeprom::Small => i2c.write_read(ADDRESS, &[0], buf),
            Eeprom::Large => i2c.write_read(ADDRESS, &[0, 0], buf),
        }
    }

    /// Write one page. Wait for [`WRITE_CYCLE_MS`] before the next access.
    pub fn write_page<I: I2c>(self, i2c: &mut I, page: usize, data: &[u8]) -> Result<(), I::Error> {
        let offset = page * self.page_size();
        let mut buf = [0u8; 2 + MAX_PAGE_SIZE];
        let address_size = match self {
            Eeprom::Missing => return Ok(()),
            Eeprom::Small => {
                buf[0] = offset as u8;
                1
            }
            Eeprom::Large => {
                buf[..2].copy_from_slice(&(offset as u16).to_be_bytes());
                2
            }
        };
        let end = address_size + data.len();
        buf[address_size..end].copy_from_slice(data);
        i2c.write(ADDRESS, &buf[..end])
    }
}
