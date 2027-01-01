//! WS2812 output for the LED rings through PIO and DMA.
//!
//! One frame takes about 3 ms, and a gap in the data makes the LEDs show wrong colors. The
//! DMA feeds the PIO, so that no interrupt can cause a gap.

use pedalboard_midi::leds::LED_OUTPUTS;
use rp2040_hal::{
    dma::{single_buffer, Channel, CH0},
    gpio::{bank0::Gpio11, FunctionPio0, Pin, PullDown},
    pac::PIO0,
    pio::{Buffers, PIOBuilder, PinDir, ShiftDirection, Tx, UninitStateMachine, PIO, PIO0SM0},
};
use smart_leds::RGB8;

pub type Frame = [u32; LED_OUTPUTS];
type Transfer = single_buffer::Transfer<Channel<CH0>, &'static mut Frame, Tx<PIO0SM0>>;

pub struct LedStrip {
    /// The frame that is being sent. Only `None` while `write` prepares the next one.
    transfer: Option<Transfer>,
    _pin: Pin<Gpio11, FunctionPio0, PullDown>,
}

impl LedStrip {
    pub fn new(
        pin: Pin<Gpio11, FunctionPio0, PullDown>,
        pio: &mut PIO<PIO0>,
        sm: UninitStateMachine<PIO0SM0>,
        channel: Channel<CH0>,
        frame: &'static mut Frame,
        clock_hz: u32,
    ) -> Self {
        // Each bit takes 10 cycles: 2 high, 5 high or low, 3 low.
        const BIT_RATE: u32 = 800_000;
        const CYCLES_PER_BIT: u32 = 10;
        let program = pio::pio_asm!(
            ".side_set 1",
            ".wrap_target",
            "bitloop:",
            "  out x, 1       side 0 [2]",
            "  jmp !x do_zero side 1 [1]",
            "  jmp bitloop    side 1 [4]",
            "do_zero:",
            "  nop            side 0 [4]",
            ".wrap",
        );
        let installed = pio.install(&program.program).unwrap();

        // Clock divisor with 8 fractional bits.
        let divisor = (u64::from(clock_hz) * 256 / u64::from(BIT_RATE * CYCLES_PER_BIT)) as u32;
        let (mut sm, _, tx) = PIOBuilder::from_installed_program(installed)
            .buffers(Buffers::OnlyTx)
            .side_set_pin_base(pin.id().num)
            .out_shift_direction(ShiftDirection::Left)
            .autopull(true)
            .pull_threshold(24)
            .clock_divisor_fixed_point((divisor >> 8) as u16, divisor as u8)
            .build(sm);
        sm.set_pindirs([(pin.id().num, PinDir::Output)]);
        sm.start();

        // Starts with all LEDs off.
        frame.fill(0);
        Self {
            transfer: Some(single_buffer::Config::new(channel, frame, tx).start()),
            _pin: pin,
        }
    }

    /// Start sending a frame. Call at most every 4 ms, or it waits for the previous frame,
    /// and the LEDs may miss the pause between the frames.
    pub fn write(&mut self, colors: impl Iterator<Item = RGB8>) {
        let Some(transfer) = self.transfer.take() else {
            return;
        };
        let (channel, frame, tx) = transfer.wait();
        for (word, color) in frame.iter_mut().zip(colors) {
            *word = u32::from_be_bytes([color.g, color.r, color.b, 0]);
        }
        self.transfer = Some(single_buffer::Config::new(channel, frame, tx).start());
    }
}
