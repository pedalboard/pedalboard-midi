# Firmware Architecture

## RTIC Task Structure

The firmware uses RTIC v2 with async tasks on the RP2040. Dispatcher: `SW0_IRQ`.

| Task | Priority | Type | Purpose |
|------|----------|------|---------|
| `usb_rx` | 3 | ISR (`USBCTRL_IRQ`) | USB MIDI packet receive, SysEx reassembly, PE dispatch and replies |
| `poll_input` | 2 | async | Button/encoder/expression polling (1ms), MIDI out, preset switching |
| `send_to_usb_midi` | 2 | async | USB MIDI TX queue drain |
| `led_out` | 2 | async | LED ring/single rendering via PIO and DMA |
| `midi_clock` | 2 | async | BPM-driven MIDI Clock (0xF8) to DIN + USB |
| `midi_in` | 1 | ISR (`UART0_IRQ`) | DIN MIDI input, DIN→USB thru |
| `display_out` | 0 | async | OLED rendering (performance view, overlays, badge) |
| `persist` | 0 | async | Flash config store + EEPROM state, load-on-boot, save-on-change |
| `blink` | 0 | async | Debug heartbeat LED (500ms) |

Drawing blocks the other tasks of priority 0 for up to 0.2 s per display, so nothing that handles MIDI may run there. `PendingDisplay` keeps only the newest value per display, because encoder steps arrive faster than they can be drawn.

Inter-task communication uses `rtic_sync::channel` (bounded, lock-free).

## Task Dependency Graph

```mermaid
graph LR
    subgraph "ISR"
        USB_RX[usb_rx, priority 3<br/>SysEx · PE Set/Get]
        MIDI_IN[midi_in, priority 1<br/>DIN MIDI input]
    end

    subgraph "Priority 2 (Async Tasks)"
        POLL[poll_input<br/>1ms loop · events]
        SEND[send_to_usb_midi<br/>USB out queue]
        LED[led_out<br/>PIO + DMA]
        CLOCK[midi_clock<br/>BPM sync]
    end

    subgraph "Priority 0 (Async Tasks)"
        DISPLAY[display_out<br/>200ms loop · labels]
        PERSIST[persist<br/>Flash read/write]
        BLINK[blink<br/>heartbeat LED]
    end

    USB_RX -->|PersistCommand| PERSIST
    USB_RX -->|USB packets| SEND
    MIDI_IN -->|MIDI| POLL
    POLL -->|USB packets| SEND
    POLL -->|LED data| LED
    POLL -->|PendingDisplay| DISPLAY
    PERSIST -->|pe_config| POLL
    CLOCK -->|clock| SEND
```

## PeHandler State Machine

```mermaid
stateDiagram-v2
    [*] --> Idle

    Idle --> ButtonPressed : Activate
    ButtonPressed --> Idle : Deactivate (Momentary)
    ButtonPressed --> Active : Toggle/RadioGroup
    Active --> Idle : Toggle again

    Idle --> LongPressWait : Activate (has on_long_press)
    LongPressWait --> ShortPress : Release before 500ms
    LongPressWait --> LongPress : Hold past 500ms
    ShortPress --> Idle : fire on_press
    LongPress --> Idle : fire on_long_press
```

## PE Config Pipeline

```
CLI/Bridge upload (USB MIDI SysEx)
  → usb_rx: reassemble PE Set message
  → persist: deserialize preset (postcard), store in pe_config
  → persist: save_preset() to flash (sequential-storage)
  → display_out: reload preset metadata, redraw performance view
```

On boot:
```
persist task init
  → load_all(): load PE presets from flash
  → load_all_presets(): deserialize into pe_config.presets[]
  → poll_input/display_out: use live config immediately
```

## Storage Design

**Backend:** `sequential-storage` crate (map mode) over 64KB flash region.

- **Region:** last 64KB of 2MB flash (`0x001F_0000..0x0020_0000`)
- **Geometry:** 16 × 4KB sectors, wear-leveled by sequential-storage
- **Integrity:** CRC per entry (provided by sequential-storage)

**Key namespace (u16):**

| Range | Encoding | Use |
|-------|----------|-----|
| `0x0000..0x7FFF` | `block[15:13] \| section[12:8] \| index[7:0]` | Legacy config values (unused, reserved key range) |
| `0x8000..0x80FF` | `0x8000 \| preset_index` | Preset blobs (postcard-serialized, variable length) |

**Runtime state** (active preset, per-preset toggle/cycle state) persists to an EEPROM at I²C address 0x50, not flash—avoids wear from frequent updates.

Two types are supported (`src/eeprom.rs`). Each preset state takes 14 bytes (6 toggles, 6 cycle positions, 2 encoder values), plus a 2-byte header.

| EEPROM | Word address | Page | State restored after a power cycle |
|--------|--------------|------|------------------------------------|
| AT24CS32 (4 KB) | 2 bytes | 32 bytes | all 32 presets |
| AT24CS01 (128 bytes) | 1 byte | 8 bytes | first 9 presets |

- **Detection:** the first byte of the stored state is different for the two types. Without valid state the firmware writes 3 bytes and reads them back to find out how the EEPROM is addressed.
- The serial number of the EEPROM is not used; the USB serial number comes from the flash chip.

## Flash Key Ranges

- **PE (Property Exchange):** primary config path. Presets uploaded via MIDI-CI PE Set, stored as structured blobs. Drives button actions, encoders, labels, LED colors.
- Global config (MIDI routing, clock, calibration) stored as key-value pairs.

PE presets and global config share the `persist` task and `ConfigStore` with separate key ranges.

## Memory Constraints

| Item | RAM | Flash/serialized |
|------|-----|-----------------|
| `Config` (full PE config with 32 presets) | ~45KB | — |
| Single `Preset` (in-memory struct) | ~1.4KB | ~130 bytes (postcard) |
| `ConfigStore` sector buffer | 4KB | — |
| Total RP2040 RAM | 264KB | — |

The `Config` struct lives in a shared RTIC resource protected by a critical-section lock. Presets are deserialized at boot and kept in RAM for zero-latency access during performance.

## Display errors

`src/i2c.rs` limits every wait to 10 ms and reports every missing acknowledge. After a timeout it resets the I²C controller and frees the bus. After any display error, `display_out` sets the displays up again and redraws them, at most once a second. A display that doesn't answer, at the start or later, is tried again every second (`src/screen.rs`) and drawn as soon as it answers. Config mode shows the number of errors since the start. It keeps rising while a display is missing.

## Config mode

Hold both encoders for a second to open or close config mode. It starts with the diagnostics: the controls show what they send and still send it.

A short press of the Vol encoder switches to the preset viewer and back. The left display lists all presets, the right one shows the details of one preset. Turn Vol to scroll.

- `>` is the viewed preset, `*` the active one, `+` a button with a long press action.
- The viewer changes nothing: `InputGate` blocks buttons, encoders and pedals, also A+F. Only the release of a button that was pressed before still passes. MIDI clock and thru keep running.
- `viewed_preset` is a shared value and not a queue, so fast scrolling only draws the last position.

## CM5 status

The bridge on the CM5 sends its status every second and on every change. The controller only shows it and never changes the mode by itself: A+F sends a request, and the display follows the answer.

| Message | Direction | Meaning |
|---|---|---|
| `F0 7D 01 <mode> F7` | to the CM5 | Request a mode: 0 studio, 1 gig |
| `F0 7D 02 <mode> <health> F7` | from the CM5 | Status. Health: 0 busy, 1 ready, 2 ready and safe to cut the power, 3 rig not loaded, 4 shutting down, 5 restarting |

| Badge next to button D | Meaning |
|---|---|
| none | Studio mode, all OK, or no CM5 |
| `GIG` filled | Gig mode, the power can be cut |
| `GIG` outlined | Gig mode, but the disk is still writable |
| `...` | The CM5 is starting, stopping or changing the mode |
| `OFF` | The CM5 was shut down normally, at least 10 seconds ago |
| `!` | Rig not loaded, or no status for 5 seconds (45 seconds for a restart) |

Before the first status, text on the CM5's serial console (UART1, GPIO 9, 115200 baud) shows that a CM5 is starting. If no status follows within 30 seconds, the badge changes to `!`. GPIO 8 stays an input, because an adapter on J16 may drive that line.

When the CM5 is switched on again after `OFF`, text on the console changes the badge to `...` in the same way.

Without a CM5, no message and no text arrive, so no badge is shown. A+F then shows `NO CM5`.
