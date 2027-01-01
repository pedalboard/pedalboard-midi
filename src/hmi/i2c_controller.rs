//! Registers of I2C0 (SDA on GPIO 24, SCL on GPIO 25) for [`pedalboard_midi::i2c`].

use pedalboard_midi::i2c::Controller;
use rp2040_hal::{
    gpio::{
        bank0::{Gpio24, Gpio25},
        FunctionI2C, Pin, PullUp,
    },
    i2c::I2C,
    pac,
};

const SDA: u32 = 1 << 24;
const SCL: u32 = 1 << 25;

type HalI2c = I2C<
    pac::I2C0,
    (
        Pin<Gpio24, FunctionI2C, PullUp>,
        Pin<Gpio25, FunctionI2C, PullUp>,
    ),
>;

/// Takes over from `rp2040-hal`, which sets up the pins and the clock.
pub struct I2cController {
    _hal: HalI2c,
    half_period: u32,
}

impl I2cController {
    pub fn new(hal: HalI2c, system_clock_hz: u32) -> Self {
        Self {
            _hal: hal,
            half_period: system_clock_hz / 200_000, // 100 kHz while freeing the bus
        }
    }

    fn registers(&self) -> &'static pac::i2c0::RegisterBlock {
        // SAFETY: `_hal` owns I2C0, and nothing uses it there.
        unsafe { &*pac::I2C0::ptr() }
    }

    /// Let a display that still sends a byte finish it: clock until SDA is free, then STOP.
    fn free_bus(&self) {
        // SAFETY: both pins belong to `_hal`. The SIO registers change single bits.
        let (sio, io) = unsafe { (&*pac::SIO::ptr(), &*pac::IO_BANK0::ptr()) };
        let drive_low = |pin| sio.gpio_oe_set().write(|w| unsafe { w.bits(pin) });
        let release = |pin| sio.gpio_oe_clr().write(|w| unsafe { w.bits(pin) });
        let wait = || cortex_m::asm::delay(self.half_period);

        release(SDA | SCL);
        sio.gpio_out_clr().write(|w| unsafe { w.bits(SDA | SCL) });
        io.gpio(24).gpio_ctrl().modify(|_, w| w.funcsel().sio());
        io.gpio(25).gpio_ctrl().modify(|_, w| w.funcsel().sio());
        wait();
        for _ in 0..9 {
            if sio.gpio_in().read().bits() & SDA != 0 {
                break;
            }
            drive_low(SCL);
            wait();
            release(SCL);
            wait();
        }
        drive_low(SCL);
        wait();
        drive_low(SDA);
        wait();
        release(SCL);
        wait();
        release(SDA);
        wait();
        io.gpio(24).gpio_ctrl().modify(|_, w| w.funcsel().i2c());
        io.gpio(25).gpio_ctrl().modify(|_, w| w.funcsel().i2c());
    }
}

impl Controller for I2cController {
    fn now_us(&self) -> u32 {
        // SAFETY: only reads.
        unsafe { (*pac::TIMER::ptr()).timerawl().read().bits() }
    }

    fn start(&mut self, address: u8) {
        let i2c = self.registers();
        i2c.ic_enable().write(|w| w.enable().disabled());
        i2c.ic_tar()
            .write(|w| unsafe { w.ic_tar().bits(u16::from(address)) });
        i2c.ic_clr_intr().read();
        i2c.ic_clr_tx_abrt().read();
        i2c.ic_enable().write(|w| w.enable().enabled());
    }

    fn tx_full(&self) -> bool {
        self.registers().ic_status().read().tfnf().bit_is_clear()
    }

    fn push(&mut self, command: u16) {
        self.registers()
            .ic_data_cmd()
            .write(|w| unsafe { w.bits(u32::from(command)) });
    }

    fn pop(&mut self) -> Option<u8> {
        let i2c = self.registers();
        (i2c.ic_rxflr().read().bits() != 0).then(|| i2c.ic_data_cmd().read().dat().bits())
    }

    fn take_abort(&mut self) -> bool {
        let i2c = self.registers();
        let aborted = i2c.ic_raw_intr_stat().read().tx_abrt().bit_is_set();
        if aborted {
            i2c.ic_clr_tx_abrt().read();
        }
        aborted
    }

    fn take_stop(&mut self) -> bool {
        let i2c = self.registers();
        let stopped = i2c.ic_raw_intr_stat().read().stop_det().bit_is_set();
        if stopped {
            i2c.ic_clr_stop_det().read();
        }
        stopped
    }

    fn recover(&mut self) {
        let i2c = self.registers();
        let con = i2c.ic_con().read().bits();
        let high = i2c.ic_fs_scl_hcnt().read().bits();
        let low = i2c.ic_fs_scl_lcnt().read().bits();
        let spike = i2c.ic_fs_spklen().read().bits();
        let hold = i2c.ic_sda_hold().read().bits();

        cortex_m::interrupt::free(|_| {
            // SAFETY: nothing else changes the register during the critical section.
            let resets = unsafe { &*pac::RESETS::ptr() };
            resets.reset().modify(|_, w| w.i2c0().set_bit());
            resets.reset().modify(|_, w| w.i2c0().clear_bit());
            while resets.reset_done().read().i2c0().bit_is_clear() {}
        });
        self.free_bus();

        // SAFETY: the values that `rp2040-hal` had set.
        unsafe {
            i2c.ic_enable().write(|w| w.enable().disabled());
            i2c.ic_con().write(|w| w.bits(con));
            i2c.ic_fs_scl_hcnt().write(|w| w.bits(high));
            i2c.ic_fs_scl_lcnt().write(|w| w.bits(low));
            i2c.ic_fs_spklen().write(|w| w.bits(spike));
            i2c.ic_sda_hold().write(|w| w.bits(hold));
        }
    }
}
