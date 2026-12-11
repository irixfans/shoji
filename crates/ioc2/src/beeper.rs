//! The Indigo2's console bell: counter 2 of a PC-AT-style 8254 and the speaker-control byte, in EISA I/O space (physical
//! `0x80000 + port`). Indy has none. The register roles are inferred from the AT port numbers IRIX uses; its tone code is
//! the model for the calls here (chips platforms/ip22/beeper.md).

use mmio::Io;

/// The EISA I/O space, 64 KiB (MC specification, section 3.1).
pub const EISA_IO: u32 = 0x0008_0000;
pub const PORT_COUNTER2: u32 = 0x42;
pub const PORT_CONTROL: u32 = 0x43;
pub const PORT_SPEAKER: u32 = 0x61;

/// Counter 2, low byte then high byte, mode 3, binary.
pub const CONTROL_COUNTER2_SQUARE: u8 = 0xb6;
/// Port 0x61 bit 0 gates counter 2; bit 1 connects it to the speaker.
pub const SPEAKER_GATE: u8 = 1 << 0;
pub const SPEAKER_ON: u8 = 1 << 1;
/// The timer's input clock in Hz as IRIX divides it: 0x123428.
pub const TIMER_HZ: u32 = 1_193_000;
/// IRIX limits the pitch to 12500 Hz.
pub const PITCH_MAX: u32 = 12_500;

/// The address a little-endian CPU uses for an I/O port: a byte lane flips as it does on the board's other 8-bit devices
/// (inferred; the EISA lanes under a little-endian CPU are unknown).
pub const fn port_addr(port: u32) -> u32 {
    EISA_IO + (port ^ 3)
}

/// The address the presence probe reads (a no-fault read, done by the caller).
pub const PROBE_ADDR: u32 = port_addr(PORT_CONTROL);

/// The counter's divisor for a pitch: `None` for silence (0 Hz) or a pitch the 16-bit counter cannot reach (below 19 Hz).
pub fn divisor(hz: u32) -> Option<u16> {
    if hz == 0 {
        return None;
    }
    u16::try_from(TIMER_HZ / hz.min(PITCH_MAX)).ok()
}

/// Once, after the probe answered: select counter 2's mode and open its gate, as IRIX's `kbdbell_init` does.
pub fn init<H: Io>(h: &mut H) {
    h.write8(port_addr(PORT_CONTROL), CONTROL_COUNTER2_SQUARE);
    let v = h.read8(port_addr(PORT_SPEAKER));
    h.write8(port_addr(PORT_SPEAKER), v | SPEAKER_GATE);
}

/// Sounds `hz`, or silences the speaker for 0. False for a pitch the counter cannot make; the speaker is left as it was.
pub fn tone<H: Io>(h: &mut H, hz: u32) -> bool {
    if hz == 0 {
        let v = h.read8(port_addr(PORT_SPEAKER));
        h.write8(port_addr(PORT_SPEAKER), v & !SPEAKER_ON);
        return true;
    }
    let Some(d) = divisor(hz) else { return false };
    h.write8(port_addr(PORT_COUNTER2), d as u8);
    h.write8(port_addr(PORT_COUNTER2), (d >> 8) as u8);
    let v = h.read8(port_addr(PORT_SPEAKER));
    h.write8(port_addr(PORT_SPEAKER), v | SPEAKER_ON);
    true
}
