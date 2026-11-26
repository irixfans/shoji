//! Bit-banged i2c on the graphics engine's two line registers: the monitor's DDC bus (EDID read) and
//! the flat panel's bus (panel identification, brightness, power). Every line change waits 10 microseconds.

use crate::crime_i2c_regs::*;
use crate::rt::Global;

const SETTLE_US: u32 = 10;
/// Polls of SCL before a slow device is given up on.
const SCL_POLLS: u8 = 61;
/// Reads of SDA while waiting for an acknowledge after a byte.
const ACK_POLLS: u32 = 1001;
const EDID_LEN: i32 = 128;
const EDID_HEADER: [u8; 8] = [0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00];
/// Attempts of the byte writes: DDC stops after the fourth failure, the panel bus after the fifth.
const DDC_ATTEMPTS: u32 = 4;
const PANEL_ATTEMPTS: u32 = 5;
/// Re-reads of the idle lines before the DDC scan and the panel probe give up.
const IDLE_TRIES: u32 = 26;
/// The most the brightness counter reaches.
const BRIGHTNESS_MAX: i32 = 100;

const MSG_ENTERED: &[u8] = b"crime_i2cFpProbe: Entered.\n\0";
const MSG_CORONA: &[u8] = b"Flat panel found: Mitsubishi Corona.\n\0";
const MSG_ICHIBAN: &[u8] = b"Flat panel found: Mitsubishi ichiban.\n\0";
const MSG_7OF9: &[u8] = b"Flat panel found: Mitsubishi 7of9\n\0";
const MSG_UNKNOWN_PANEL: &[u8] = b"Unknown panel id %d\n\0";
const MSG_POLL_MARK: &[u8] = b" # \0";
const MSG_DDC_SLOW: &[u8] = b"i2c_sync_clk: Slow dev.\n\0";
const MSG_PANEL_SLOW: &[u8] = b"i2cfp_sync_clk: Slow dev.\n\0";
const MSG_UNKNOWN_COMMAND: &[u8] = b"crime_i2c: Unknown command %d\n\0";

/// The panel ids the expander reports, and the codes the display code gets back.
const PANEL_ID_CORONA: [u8; 2] = [2, 3];
const PANEL_ID_ICHIBAN: u8 = 4;
const PANEL_ID_7OF9: u8 = 5;
pub const PANEL_CORONA: u32 = 0x82;
pub const PANEL_ICHIBAN: u32 = 0x83;
pub const PANEL_7OF9: u32 = 0x84;

/// Expander values: all lines high, the idle pattern, the brightness pulse steps, the mode line.
const EXPANDER_ALL_HIGH: u32 = 0xff;
const EXPANDER_IDLE: u32 = 0xe7;
const EXPANDER_MODE_ON: u32 = 0xef;
const BRIGHTNESS_UP_STEPS: [u32; 4] = [0xe6, 0xe4, 0xe6, 0xe7];
const BRIGHTNESS_DOWN_STEPS: [u32; 4] = [0xe2, 0xe0, 0xe2, 0xe7];
/// Bit 3 is added to every step once the mode line is on.
const EXPANDER_MODE_BIT: u32 = 8;
const EXPANDER_BIT2: u32 = 4;
/// Registers of the panel's register chip that `panel_init` loads, and what it loads.
const PANEL_INIT_LEVEL: u32 = 0xf6;
const PANEL_INIT_CONTROL: u32 = 0xce;
const PANEL_CONTROL_FLAG: u32 = 0x20;

/// What the panel code remembers, in the order SGI keeps it in RAM.
#[repr(C)]
pub struct PanelState {
    /// The routine that puts the panel's expander in its off pattern.
    pub off_handler: u32,
    pub brightness: i32,
    pub regs: [u32; 4],
    pub control_flag: u32,
    pub mode: u32,
}

pub static PANEL: Global<PanelState> =
    Global::new(PanelState { off_handler: 0, brightness: 0, regs: [0; 4], control_flag: 0, mode: 0 });
/// Set to trace the bus; nothing in the image sets it.
pub static VERBOSE: Global<u32> = Global::new(0);

fn log(level: u32, msg: &'static [u8], arg: u32) {
    if *VERBOSE.get() != 0 {
        ext::log(level, msg, arg);
    }
}

fn scl_high(v: u32) -> bool {
    !v & SCL_LOW != 0
}

fn sda_low(v: u32) -> bool {
    v & SDA_LOW != 0
}

/// Start condition on the DDC bus; returns 0.
pub fn ddc_start(base: u32) -> u32 {
    for v in [0, SDA_LOW, SDA_LOW | SCL_LOW] {
        ext::w32(base + DDC_BUS, v);
        ext::delay_us(SETTLE_US);
    }
    0
}

/// Start condition on the panel bus; returns 1.
pub fn panel_start(base: u32) -> u32 {
    for v in [0, SDA_LOW, SDA_LOW | SCL_LOW] {
        ext::w32(base + PANEL_BUS, v);
        ext::delay_us(SETTLE_US);
    }
    1
}

/// Stop condition on the DDC bus, with the extra half-period waits; returns 0.
pub fn ddc_stop(base: u32) -> u32 {
    ext::w32(base + DDC_BUS, SDA_LOW | SCL_LOW);
    ext::delay_us(SETTLE_US);
    ext::delay_us(5);
    ext::w32(base + DDC_BUS, SDA_LOW);
    ext::delay_us(SETTLE_US);
    ext::delay_us(5);
    ext::w32(base + DDC_BUS, 0);
    ext::delay_us(SETTLE_US);
    0
}

/// Stop condition on the panel bus; returns 1.
pub fn panel_stop(base: u32) -> u32 {
    for v in [SDA_LOW | SCL_LOW, SDA_LOW, 0] {
        ext::w32(base + PANEL_BUS, v);
        ext::delay_us(SETTLE_US);
    }
    1
}

/// Waits for a slow device to let SCL go high: 60 more reads a microsecond apart.
fn wait_scl_high(reg: u32, mark: Option<&'static [u8]>, slow: &'static [u8]) -> bool {
    if scl_high(ext::r32(reg)) {
        return true;
    }
    let mut polls: u8 = 0;
    loop {
        if let Some(m) = mark {
            log(6, m, 0);
        }
        polls += 1;
        if polls >= SCL_POLLS {
            log(6, slow, 0);
            return false;
        }
        ext::delay_us(1);
        if scl_high(ext::r32(reg)) {
            return true;
        }
    }
}

pub fn ddc_wait_scl_high(base: u32) -> bool {
    wait_scl_high(base + DDC_BUS, Some(MSG_POLL_MARK), MSG_DDC_SLOW)
}

pub fn panel_wait_scl_high(base: u32) -> bool {
    wait_scl_high(base + PANEL_BUS, None, MSG_PANEL_SLOW)
}

/// One bit out: SCL low with the data line set, SCL released and waited for, SCL low again.
fn send_bit(reg: u32, one: bool, wait: &dyn Fn() -> bool) -> bool {
    let (low, high) = if one { (SCL_LOW, 0) } else { (SDA_LOW | SCL_LOW, SDA_LOW) };
    ext::w32(reg, low);
    ext::delay_us(SETTLE_US);
    ext::w32(reg, high);
    ext::delay_us(SETTLE_US);
    if !wait() {
        return false;
    }
    ext::w32(reg, low);
    ext::delay_us(SETTLE_US);
    true
}

fn send_bits(reg: u32, byte: u8, wait: &dyn Fn() -> bool) -> bool {
    (0..8).all(|i| send_bit(reg, byte & (0x80 >> i) != 0, wait))
}

/// Reads the acknowledge line for up to 1001 samples a microsecond apart.
fn ack_seen(reg: u32) -> bool {
    if sda_low(ext::r32(reg)) {
        return true;
    }
    (1..ACK_POLLS).any(|_| {
        ext::delay_us(1);
        sda_low(ext::r32(reg))
    })
}

/// Sends a byte on the DDC bus and waits for the acknowledge, restarting up to three times.
/// Returns 0 when acknowledged, 1 when not.
pub fn ddc_write_byte(base: u32, byte: u32) -> u32 {
    let reg = base + DDC_BUS;
    let byte = byte as u8;
    let mut failures = 0;
    loop {
        if send_bits(reg, byte, &|| ddc_wait_scl_high(base)) && {
            ext::w32(reg, 0);
            ext::delay_us(SETTLE_US);
            ddc_wait_scl_high(base) && {
                ext::delay_us(SETTLE_US);
                ack_seen(reg)
            }
        } {
            ext::w32(reg, SCL_LOW);
            ext::delay_us(SETTLE_US);
            return 0;
        }
        failures += 1;
        if failures >= DDC_ATTEMPTS {
            ddc_stop(base);
            return 1;
        }
        ddc_stop(base);
        ddc_start(base);
    }
}

/// Sends a byte on the panel bus; as `ddc_write_byte`, but with five attempts and 1 for success.
pub fn panel_write_byte(base: u32, byte: u32) -> bool {
    let reg = base + PANEL_BUS;
    let byte = byte as u8;
    let mut attempt = 0;
    loop {
        if send_bits(reg, byte, &|| panel_wait_scl_high(base)) && {
            ext::w32(reg, 0);
            ext::delay_us(SETTLE_US);
            panel_wait_scl_high(base) && ack_seen(reg)
        } {
            ext::w32(reg, SCL_LOW);
            ext::delay_us(SETTLE_US);
            return true;
        }
        attempt += 1;
        panel_stop(base);
        if attempt >= PANEL_ATTEMPTS {
            return false;
        }
        panel_start(base);
    }
}

/// Reads one byte, most significant bit first, and acknowledges it. Returns 0 for success, 1 after a
/// stop when the device held SCL too long.
pub fn ddc_read_byte(base: u32, out: *mut u8) -> u32 {
    let reg = base + DDC_BUS;
    unsafe { *out = 0 };
    ext::w32(reg, SCL_LOW);
    ext::delay_us(SETTLE_US);
    ext::w32(reg, 0);
    for i in 0..8 {
        ext::delay_us(SETTLE_US);
        if !ddc_wait_scl_high(base) {
            ddc_stop(base);
            return 1;
        }
        shift_in(out, ext::r32(reg));
        ext::w32(reg, SCL_LOW);
        ext::delay_us(SETTLE_US);
        if i < 7 {
            ext::w32(reg, 0);
        }
    }
    ext::w32(reg, SDA_LOW);
    ext::delay_us(SETTLE_US);
    if !ddc_wait_scl_high(base) {
        ddc_stop(base);
        return 1;
    }
    ext::w32(reg, SDA_LOW | SCL_LOW);
    ext::delay_us(SETTLE_US);
    0
}

/// Reads one byte on the panel bus and answers with a not-acknowledge. Returns 1 for success, 0
/// after a stop on a timeout.
pub fn panel_read_byte(base: u32, out: *mut u8) -> bool {
    let reg = base + PANEL_BUS;
    unsafe { *out = 0 };
    ext::w32(reg, SCL_LOW);
    ext::delay_us(SETTLE_US);
    ext::w32(reg, 0);
    for i in 0..8 {
        ext::delay_us(SETTLE_US);
        if !panel_wait_scl_high(base) {
            panel_stop(base);
            return false;
        }
        shift_in(out, ext::r32(reg));
        ext::w32(reg, SCL_LOW);
        ext::delay_us(SETTLE_US);
        if i < 7 {
            ext::w32(reg, 0);
        }
    }
    ext::w32(reg, 0);
    ext::delay_us(SETTLE_US);
    if !panel_wait_scl_high(base) {
        panel_stop(base);
        return false;
    }
    ext::w32(reg, SDA_LOW | SCL_LOW);
    ext::delay_us(SETTLE_US);
    true
}

/// Shifts the sampled data line in: the register reads 1 for a line that is low, a one bit is high.
fn shift_in(out: *mut u8, v: u32) {
    unsafe {
        let shifted = *out << 1;
        *out = shifted;
        *out = shifted | (!v & SDA_LOW) as u8;
    }
}

/// Start, then the device address on the panel bus. Stops again when the address is not acknowledged.
pub fn panel_start_send(base: u32, byte: u32) -> bool {
    if panel_start(base) == 0 {
        return false;
    }
    if !panel_write_byte(base, byte) {
        panel_stop(base);
        return false;
    }
    true
}

/// Reads register `addr` of a panel-bus device: address with the read bit, one byte, stop.
pub fn panel_read_reg(base: u32, addr: u32, out: *mut u8) -> bool {
    panel_start_send(base, (addr | 1) & 0xff) && panel_read_byte(base, out) && panel_stop(base) != 0
}

/// Writes a byte to a panel-bus device: address, byte, stop.
pub fn panel_write_reg(base: u32, addr: u32, value: u32) -> bool {
    panel_start_send(base, addr & 0xff) && panel_write_byte(base, value) && panel_stop(base) != 0
}

/// The panel id the expander reports, in the top three bits of its input.
pub fn expander_read_panel_id(base: u32, out: *mut u8) -> bool {
    let ok = panel_read_reg(base, PANEL_EXPANDER, out);
    if ok {
        unsafe { *out = (*out >> 5) & 7 };
    }
    ok
}

/// Reads the monitor's 128-byte EDID block into `buf`. Returns 0 when it arrives and starts with the
/// EDID header, 1 otherwise.
pub fn ddc_read_edid(base: u32, buf: *mut u8) -> u32 {
    ext::zero(buf, EDID_LEN);
    let mut tries = 0;
    ddc_stop(base);
    while !lines_idle(ext::r32(base + DDC_BUS)) {
        tries += 1;
        if tries >= IDLE_TRIES {
            return 1;
        }
        ddc_stop(base);
    }
    ext::delay_us(100);
    if ddc_start(base) != 0 {
        return 1;
    }
    let ok = ddc_write_byte(base, DDC_EEPROM_WRITE) == 0
        && ddc_write_byte(base, 0) == 0
        && ddc_start(base) == 0
        && ddc_write_byte(base, DDC_EEPROM_READ) == 0
        && (0..EDID_LEN as usize).all(|i| ddc_read_byte(base, unsafe { buf.add(i) }) == 0);
    if !ok {
        ddc_stop(base);
        return 1;
    }
    ddc_stop(base);
    u32::from(!edid_header_ok(buf))
}

fn lines_idle(v: u32) -> bool {
    !v & (SDA_LOW | SCL_LOW) == SDA_LOW | SCL_LOW
}

/// Whether the first eight bytes at `buf` are the EDID header.
pub fn edid_header_ok(buf: *const u8) -> bool {
    EDID_HEADER.iter().enumerate().all(|(i, &b)| unsafe { *buf.add(i) } == b)
}

/// Identifies the flat panel from the expander: 0x82 Corona, 0x83 ichiban, 0x84 7of9, 0 none.
pub fn crime_i2c_fp_probe(base: u32) -> u32 {
    log(6, MSG_ENTERED, 0);
    let mut tries = 0;
    panel_stop(base);
    while !lines_idle(ext::r32(base + PANEL_BUS)) {
        tries += 1;
        if tries >= IDLE_TRIES {
            return 0;
        }
        panel_stop(base);
    }
    let mut id = 0u8;
    if !expander_read_panel_id(base, &mut id) {
        return 0;
    }
    if PANEL_ID_CORONA.contains(&id) {
        log(6, MSG_CORONA, 0);
        PANEL_CORONA
    } else if id == PANEL_ID_ICHIBAN {
        log(6, MSG_ICHIBAN, 0);
        PANEL_ICHIBAN
    } else if id == PANEL_ID_7OF9 {
        log(6, MSG_7OF9, 0);
        PANEL_7OF9
    } else {
        log(4, MSG_UNKNOWN_PANEL, u32::from(id));
        0
    }
}

/// Probes the device at 0x7e with a one-byte read; 1 when it answers.
pub fn probe_device_7e(base: u32) -> u32 {
    let mut b = 0u8;
    u32::from(panel_read_reg(base, PANEL_PROBE, &mut b))
}

/// Loads the panel's register chip and the expander, and sets the starting state.
pub fn panel_init(base: u32) -> u32 {
    let s = PANEL.get();
    s.brightness = 0;
    s.control_flag = 1;
    s.regs = [0; 4];
    s.mode = 0;
    s.off_handler = expander_all_high as *const () as usize as u32;
    u32::from(
        panel_write_reg(base, PANEL_EXPANDER, EXPANDER_IDLE)
            && (0..4).all(|i| panel_set_reg(base, i, PANEL_INIT_LEVEL))
            && panel_set_control(base, PANEL_INIT_CONTROL)
            && panel_brightness_up(base, BRIGHTNESS_MAX as u32)
            && panel_set_mode(base, 0),
    )
}

/// Sets bit 2 of the expander, as read back.
pub fn expander_set_bit2(base: u32) -> u32 {
    let mut v = 0u8;
    panel_read_reg(base, PANEL_EXPANDER, &mut v);
    u32::from(panel_write_reg(base, PANEL_EXPANDER, u32::from(v | EXPANDER_BIT2 as u8)))
}

/// Drives all expander lines high.
pub fn expander_all_high(base: u32) -> u32 {
    u32::from(panel_write_reg(base, PANEL_EXPANDER, EXPANDER_ALL_HIGH))
}

/// Clears bit 2 of the expander, as read back.
pub fn expander_clear_bit2(base: u32) -> u32 {
    let mut v = 0u8;
    panel_read_reg(base, PANEL_EXPANDER, &mut v);
    u32::from(panel_write_reg(base, PANEL_EXPANDER, u32::from(v & !(EXPANDER_BIT2 as u8))))
}

/// Pulses the expander's brightness lines `count` times and raises the counter, up to 100.
pub fn panel_brightness_up(base: u32, count: u32) -> bool {
    pulse_brightness(base, count, &BRIGHTNESS_UP_STEPS, 1)
}

/// As `panel_brightness_up`, lowering the counter to 0.
pub fn panel_brightness_down(base: u32, count: u32) -> bool {
    pulse_brightness(base, count, &BRIGHTNESS_DOWN_STEPS, -1)
}

fn pulse_brightness(base: u32, count: u32, steps: &[u32; 4], dir: i32) -> bool {
    let mode = if PANEL.get().mode != 0 { EXPANDER_MODE_BIT } else { 0 };
    for _ in 0..count {
        if !steps.iter().all(|&s| panel_write_reg(base, PANEL_EXPANDER, mode | s)) {
            return false;
        }
        let s = PANEL.get();
        if dir > 0 && s.brightness < BRIGHTNESS_MAX || dir < 0 && s.brightness > 0 {
            s.brightness += dir;
        }
    }
    true
}

/// Writes `value` to register `reg` of the panel's register chip.
fn panel_reg_write(base: u32, reg: u32, value: u32) -> bool {
    panel_start_send(base, PANEL_REGS)
        && panel_write_byte(base, reg)
        && panel_write_byte(base, value)
        && panel_stop(base) != 0
}

/// Registers 0 to 3 of the chip, each remembered before it is sent.
pub fn panel_set_reg(base: u32, index: usize, value: u32) -> bool {
    PANEL.get().regs[index] = value;
    panel_reg_write(base, index as u32, value)
}

/// The chip's control register; bit 5 is remembered.
pub fn panel_set_control(base: u32, value: u32) -> bool {
    PANEL.get().control_flag = u32::from(value & PANEL_CONTROL_FLAG != 0);
    panel_reg_write(base, PANEL_REG_CONTROL, value)
}

/// Turns the expander's mode line on or off, remembering it.
pub fn panel_set_mode(base: u32, on: u32) -> bool {
    if on != 0 {
        PANEL.get().mode = 1;
        panel_write_reg(base, PANEL_EXPANDER, EXPANDER_MODE_ON)
    } else {
        PANEL.get().mode = 0;
        panel_write_reg(base, PANEL_EXPANDER, EXPANDER_IDLE)
    }
}

/// Command numbers of the panel interface.
const CMD_INIT: u32 = 0;
const CMD_ALL_HIGH: u32 = 1;
const CMD_BRIGHTNESS_UP: u32 = 2;
const CMD_BRIGHTNESS_DOWN: u32 = 3;
const CMD_SET_REG0: u32 = 4;
const CMD_SET_REG3: u32 = 7;
const CMD_SET_CONTROL: u32 = 8;
const CMD_GET_BRIGHTNESS: u32 = 9;
const CMD_GET_REG0: u32 = 10;
const CMD_GET_REG3: u32 = 13;
const CMD_GET_CONTROL_FLAG: u32 = 14;
const CMD_SET_MODE: u32 = 15;
const CMD_GET_MODE: u32 = 16;
const UNKNOWN_COMMAND: u32 = 7;

/// Runs one panel command; `arg` reads the command's argument only for those that take one.
pub fn run_command(base: u32, cmd: u32, arg: &dyn Fn() -> u32) -> Option<u32> {
    let s = PANEL.get();
    Some(match cmd {
        CMD_INIT => panel_init(base),
        CMD_ALL_HIGH => expander_all_high(base),
        CMD_BRIGHTNESS_UP => u32::from(panel_brightness_up(base, arg())),
        CMD_BRIGHTNESS_DOWN => u32::from(panel_brightness_down(base, arg())),
        CMD_SET_REG0..=CMD_SET_REG3 => u32::from(panel_set_reg(base, (cmd - CMD_SET_REG0) as usize, arg())),
        CMD_SET_CONTROL => u32::from(panel_set_control(base, arg())),
        CMD_GET_BRIGHTNESS => s.brightness as u32,
        CMD_GET_REG0..=CMD_GET_REG3 => s.regs[(cmd - CMD_GET_REG0) as usize],
        CMD_GET_CONTROL_FLAG => s.control_flag,
        CMD_SET_MODE => u32::from(panel_set_mode(base, arg())),
        CMD_GET_MODE => s.mode,
        _ => return None,
    })
}

/// The panel interface: `request` points at three words (command, pointer to the argument, result).
/// Returns 0, or 7 for a command it does not know.
pub fn crime_i2c(base: u32, request: u32) -> u32 {
    let req = request as *mut u32;
    let cmd = crate::be::Be::be(unsafe { *req });
    let arg = || crate::be::Be::be(unsafe { *(crate::be::Be::be(*req.add(1)) as *const u32) });
    match run_command(base, cmd, &arg) {
        Some(v) => {
            unsafe { *req.add(2) = crate::be::Be::be(v) };
            0
        }
        None => {
            ext::log(4, MSG_UNKNOWN_COMMAND, cmd);
            UNKNOWN_COMMAND
        }
    }
}

/// Monitor probe: reads the EDID block into `buf` (the caller's buffer, as an address).
pub fn crime_i2c_flatpanel_scan(base: u32, buf: u32) -> u32 {
    ddc_read_edid(base, buf as *mut u8)
}

/// Whether the buffer at `buf` starts with the EDID header.
pub fn crime_i2c_helper_a(buf: u32) -> u32 {
    u32::from(edid_header_ok(buf as *const u8))
}

pub use expander_all_high as crime_i2c_fn_01120c;
pub use expander_clear_bit2 as crime_i2c_fn_011230;
pub use expander_set_bit2 as crime_i2c_fn_0111c4;
pub use panel_init as crime_i2c_fn_0110b8;
pub use probe_device_7e as crime_i2c_start_wait;

#[cfg(target_arch = "mips")]
mod ext {
    pub use crate::hw::{r32, w32};
    pub use crate::hw_primitives::delay_us;

    pub fn log(level: u32, msg: &'static [u8], arg: u32) {
        crate::boot_start_system::boot_start_system_fn_045d80(level, msg.as_ptr(), arg);
    }

    pub fn zero(buf: *mut u8, n: i32) {
        crate::libc_string_mem::memset_zero(buf, n);
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Ev {
        Addr(u8),
        Wrote(u8),
        Read(u8),
        Stop,
    }

    /// A device on the simulated bus: a write address, the bytes it hands out on reads, and what it saw.
    pub struct Slave {
        pub addr: u8,
        pub data: Vec<u8>,
        pub ptr: usize,
        /// The first byte written after the address moves the read pointer, as an EEPROM's does.
        pub pointer_writes: bool,
        pub log: Vec<Ev>,
        wrote_since_addr: bool,
    }

    impl Slave {
        pub fn new(addr: u8, data: Vec<u8>, pointer_writes: bool) -> Self {
            Slave { addr, data, ptr: 0, pointer_writes, log: vec![], wrote_since_addr: false }
        }
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Phase {
        Idle,
        Rx,
        Tx,
        Deaf,
    }

    /// One i2c bus: the master's open-drain drive, the lines it makes, and the slaves.
    pub struct Bus {
        m_sda_low: bool,
        m_scl_low: bool,
        d_low: bool,
        phase: Phase,
        clk: u8,
        shift: u8,
        want_addr: bool,
        cur: Option<usize>,
        tx: u8,
        master_ack: bool,
        /// Slow device: SCL reads low for this many more reads after each rising edge.
        pub stretch: u32,
        pub stretching: u32,
        pub starts: u32,
        pub slaves: Vec<Slave>,
    }

    impl Bus {
        pub fn new(slaves: Vec<Slave>) -> Self {
            Bus {
                m_sda_low: false, m_scl_low: false, d_low: false, phase: Phase::Idle, clk: 0, shift: 0,
                want_addr: false, cur: None, tx: 0, master_ack: false, stretch: 0, stretching: 0, starts: 0, slaves,
            }
        }
        fn sda(&self) -> bool {
            !(self.m_sda_low || self.d_low)
        }
        fn scl(&self) -> bool {
            !self.m_scl_low
        }
        pub fn read(&mut self) -> u32 {
            let scl_low = self.m_scl_low || self.stretching > 0;
            self.stretching = self.stretching.saturating_sub(1);
            u32::from(!self.sda()) | u32::from(scl_low) << 1
        }
        pub fn write(&mut self, v: u32) {
            let (scl0, sda0) = (self.scl(), self.sda());
            let falling = scl0 && v & 2 != 0;
            // When both lines change at once, SCL going low acts first and SCL going high acts last.
            if falling {
                self.m_scl_low = true;
                self.fall();
            }
            self.m_sda_low = v & 1 != 0;
            let sda1 = self.sda();
            let scl_now = self.scl();
            if scl_now && sda0 && !sda1 {
                self.start();
            } else if scl_now && !sda0 && sda1 {
                self.stop();
            }
            if !falling {
                self.m_scl_low = v & 2 != 0;
                if !scl0 && self.scl() {
                    self.stretching = if self.cur.is_some() { self.stretch } else { 0 };
                    self.rise();
                }
            }
        }
        fn start(&mut self) {
            self.starts += 1;
            self.phase = Phase::Rx;
            self.want_addr = true;
            self.clk = 0;
            self.shift = 0;
            self.d_low = false;
        }
        fn stop(&mut self) {
            if let Some(i) = self.cur.take() {
                self.slaves[i].log.push(Ev::Stop);
            }
            self.phase = Phase::Idle;
            self.d_low = false;
        }
        fn rise(&mut self) {
            match self.phase {
                Phase::Rx | Phase::Deaf if self.clk < 8 => {
                    self.shift = self.shift << 1 | u8::from(self.sda());
                    self.clk += 1;
                }
                Phase::Rx | Phase::Deaf => self.clk = 9,
                Phase::Tx => {
                    self.clk += 1;
                    if self.clk == 9 {
                        self.master_ack = !self.sda();
                    }
                }
                Phase::Idle => {}
            }
        }
        fn fall(&mut self) {
            match self.phase {
                Phase::Rx if self.clk == 8 => self.byte_in(),
                Phase::Rx if self.clk == 9 => {
                    self.d_low = false;
                    self.clk = 0;
                    self.shift = 0;
                    if self.want_addr {
                        self.want_addr = false;
                        let i = self.cur.expect("addressed");
                        if self.slaves[i].log.last() == Some(&Ev::Addr(self.slaves[i].addr | 1)) {
                            self.phase = Phase::Tx;
                            self.load_tx();
                        }
                    }
                }
                Phase::Tx if self.clk < 8 => self.d_low = self.tx >> (7 - self.clk) & 1 == 0,
                Phase::Tx if self.clk == 8 => self.d_low = false,
                Phase::Tx => {
                    if self.master_ack {
                        self.clk = 0;
                        self.load_tx();
                    } else {
                        self.phase = Phase::Idle;
                    }
                }
                _ => {}
            }
        }
        fn byte_in(&mut self) {
            let b = self.shift;
            if self.want_addr {
                if let Some(i) = self.slaves.iter().position(|s| s.addr == b & 0xfe) {
                    self.cur = Some(i);
                    self.slaves[i].wrote_since_addr = false;
                    self.slaves[i].log.push(Ev::Addr(b));
                    self.d_low = true;
                } else {
                    self.phase = Phase::Deaf;
                }
            } else if let Some(i) = self.cur {
                let s = &mut self.slaves[i];
                if s.pointer_writes && !s.wrote_since_addr {
                    s.ptr = b as usize;
                }
                s.wrote_since_addr = true;
                s.log.push(Ev::Wrote(b));
                self.d_low = true;
            }
        }
        fn load_tx(&mut self) {
            let s = &mut self.slaves[self.cur.expect("addressed")];
            self.tx = s.data[s.ptr % s.data.len()];
            s.ptr += 1;
            s.log.push(Ev::Read(self.tx));
            self.d_low = self.tx & 0x80 == 0;
        }
    }

    /// The two buses (monitor DDC at offset 8, panel at 0x10) or a replay of recorded stock accesses.
    pub struct Sim {
        pub buses: [Bus; 2],
        pub us: u64,
        pub printed: Vec<(u32, String, u32)>,
        pub replay: Vec<(char, u32, u32, u32)>,
        pub replay_at: usize,
        pub replay_used: u32,
        pub use_replay: bool,
    }

    thread_local!(pub static SIM: RefCell<Sim> = RefCell::new(Sim::new(vec![], vec![])));

    impl Sim {
        pub fn new(ddc: Vec<Slave>, panel: Vec<Slave>) -> Self {
            Sim {
                buses: [Bus::new(ddc), Bus::new(panel)], us: 0, printed: vec![], replay: vec![], replay_at: 0,
                replay_used: 0, use_replay: false,
            }
        }
        /// The recorded value for the next access, which must be a `kind` at `off`.
        fn replay_next(&mut self, kind: char, off: u32) -> u32 {
            let at = self.replay_at;
            let e = self.replay.get(at).unwrap_or_else(|| panic!("extra {kind} {off:#x} after the recording"));
            assert_eq!((e.0, e.1), (kind, off), "access {at} of the recording");
            let v = e.2;
            self.replay_used += 1;
            if self.replay_used == e.3 {
                self.replay_at += 1;
                self.replay_used = 0;
            }
            v
        }
    }

    pub fn r32(a: u32) -> u32 {
        let off = a & 0x1f;
        SIM.with(|s| {
            let mut s = s.borrow_mut();
            if s.use_replay {
                return s.replay_next('r', off);
            }
            s.buses[usize::from(off == 0x10)].read()
        })
    }

    pub fn w32(a: u32, v: u32) {
        let off = a & 0x1f;
        SIM.with(|s| {
            let mut s = s.borrow_mut();
            if s.use_replay {
                let at = s.replay_at;
                assert_eq!(s.replay_next('w', off), v, "write value, access {at}");
                return;
            }
            s.buses[usize::from(off == 0x10)].write(v);
        })
    }

    pub fn delay_us(us: u32) {
        SIM.with(|s| s.borrow_mut().us += u64::from(us));
    }

    pub fn log(level: u32, msg: &'static [u8], arg: u32) {
        let text = String::from_utf8_lossy(&msg[..msg.len() - 1]).into_owned();
        SIM.with(|s| s.borrow_mut().printed.push((level, text, arg)));
    }

    pub fn zero(buf: *mut u8, n: i32) {
        unsafe { std::ptr::write_bytes(buf, 0, n as usize) };
    }
}

#[cfg(test)]
mod tests {
    use super::ext::{Ev, SIM, Sim, Slave};
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    const BASE: u32 = 0xb600_0000;
    static LOCK: Mutex<()> = Mutex::new(());

    /// Puts the simulated buses in place and clears the panel state; the statics are shared, so one test at a time.
    fn setup(ddc: Vec<Slave>, panel: Vec<Slave>) -> MutexGuard<'static, ()> {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SIM.with(|s| *s.borrow_mut() = Sim::new(ddc, panel));
        *PANEL.get() = PanelState { off_handler: 0, brightness: 0, regs: [0; 4], control_flag: 0, mode: 0 };
        *VERBOSE.get() = 0;
        g
    }

    fn sim<T>(f: impl FnOnce(&mut Sim) -> T) -> T {
        SIM.with(|s| f(&mut s.borrow_mut()))
    }

    fn panel_slaves(id_byte: u8) -> Vec<Slave> {
        vec![Slave::new(0x70, vec![id_byte], false), Slave::new(0x82, vec![0], false), Slave::new(0x7e, vec![0x55], false)]
    }

    fn wrote(s: &Slave) -> Vec<u8> {
        s.log.iter().filter_map(|e| if let Ev::Wrote(b) = e { Some(*b) } else { None }).collect()
    }

    fn edid() -> Vec<u8> {
        let mut e: Vec<u8> = (0..128).map(|i| (i * 7 + 3) as u8).collect();
        e[..8].copy_from_slice(&EDID_HEADER);
        e
    }

    #[test]
    fn matches_the_stock_accesses_when_nothing_answers() {
        let _g = setup(vec![], vec![]);
        let rec: Vec<(char, u32, u32, u32)> = include_str!("../tests/crime_i2c_stock.txt")
            .lines()
            .filter(|l| !l.starts_with('#'))
            .map(|l| {
                let w: Vec<&str> = l.split(' ').collect();
                let n = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
                (w[0].chars().next().unwrap(), n(w[1]), n(w[2]), w[3].parse().unwrap())
            })
            .collect();
        let len = rec.len();
        sim(|s| {
            s.replay = rec;
            s.use_replay = true;
        });
        let mut buf = [0xaau8; 128];
        assert_eq!(ddc_read_edid(BASE, buf.as_mut_ptr()), 1);
        assert_eq!(buf, [0u8; 128]);
        assert_eq!(crime_i2c_fp_probe(BASE), 0);
        assert_eq!(probe_device_7e(BASE), 0);
        sim(|s| assert_eq!((s.replay_at, s.replay_used), (len, 0)));
    }

    #[test]
    fn reads_a_monitors_edid_through_the_ddc_bus() {
        let _g = setup(vec![Slave::new(0xa0, edid(), true)], vec![]);
        let mut buf = [0u8; 128];
        assert_eq!(ddc_read_edid(BASE, buf.as_mut_ptr()), 0);
        assert_eq!(&buf[..], &edid()[..]);
        sim(|s| {
            let log = &s.buses[0].slaves[0].log;
            assert_eq!(log[..3], [Ev::Addr(0xa0), Ev::Wrote(0), Ev::Addr(0xa1)]);
        });
    }

    #[test]
    fn a_block_without_the_header_is_refused_after_it_is_read() {
        let mut bad = edid();
        bad[1] = 0;
        let _g = setup(vec![Slave::new(0xa0, bad.clone(), true)], vec![]);
        let mut buf = [0u8; 128];
        assert_eq!(ddc_read_edid(BASE, buf.as_mut_ptr()), 1);
        assert_eq!(&buf[..], &bad[..]);
        assert!(!edid_header_ok(buf.as_ptr()));
    }

    #[test]
    fn names_the_panel_from_the_top_bits_of_the_expander() {
        for (id, want) in [(2, PANEL_CORONA), (3, PANEL_CORONA), (4, PANEL_ICHIBAN), (5, PANEL_7OF9), (1, 0), (7, 0)] {
            let _g = setup(vec![], panel_slaves(id << 5 | 0x0f));
            *VERBOSE.get() = 1;
            assert_eq!(crime_i2c_fp_probe(BASE), want, "id {id}");
            sim(|s| {
                let first = &s.printed[0];
                assert_eq!((first.0, first.1.as_str()), (6, "crime_i2cFpProbe: Entered.\n"));
                if want == 0 {
                    assert_eq!(s.printed.last().unwrap(), &(4, "Unknown panel id %d\n".to_string(), id as u32));
                }
            });
        }
    }

    #[test]
    fn a_panel_probe_without_a_panel_is_silent_unless_verbose() {
        let _g = setup(vec![], vec![]);
        assert_eq!(crime_i2c_fp_probe(BASE), 0);
        sim(|s| assert!(s.printed.is_empty()));
    }

    #[test]
    fn init_loads_the_register_chip_and_runs_the_brightness_up_to_100() {
        let _g = setup(vec![], panel_slaves(0));
        assert_eq!(panel_init(BASE), 1);
        sim(|s| {
            let slaves = &s.buses[1].slaves;
            let mut expander = vec![0xe7];
            expander.extend(BRIGHTNESS_UP_STEPS.iter().map(|&x| x as u8).cycle().take(400));
            expander.push(0xe7);
            assert_eq!(wrote(&slaves[0]), expander);
            assert_eq!(wrote(&slaves[1]), [0, 0xf6, 1, 0xf6, 2, 0xf6, 3, 0xf6, 8, 0xce]);
        });
        let p = PANEL.get();
        assert_eq!((p.brightness, p.regs, p.control_flag, p.mode), (100, [0xf6; 4], 0, 0));
        assert_eq!(p.off_handler, expander_all_high as *const () as usize as u32);
    }

    #[test]
    fn brightness_stops_at_the_ends_and_the_mode_line_adds_bit_3() {
        let _g = setup(vec![], panel_slaves(0));
        assert!(panel_brightness_up(BASE, 3));
        assert_eq!(PANEL.get().brightness, 3);
        assert!(panel_brightness_down(BASE, 5));
        assert_eq!(PANEL.get().brightness, 0);
        PANEL.get().brightness = 99;
        assert!(panel_brightness_up(BASE, 4));
        assert_eq!(PANEL.get().brightness, 100);
        assert!(panel_set_mode(BASE, 1));
        sim(|s| s.buses[1].slaves[0].log.clear());
        assert!(panel_brightness_down(BASE, 1));
        sim(|s| assert_eq!(wrote(&s.buses[1].slaves[0]), [0xea, 0xe8, 0xea, 0xef]));
    }

    #[test]
    fn commands_set_and_read_back_the_panel_state() {
        let _g = setup(vec![], panel_slaves(0));
        assert_eq!(run_command(BASE, CMD_SET_REG0 + 2, &|| 0x31), Some(1));
        assert_eq!(run_command(BASE, CMD_GET_REG0 + 2, &|| unreachable!()), Some(0x31));
        assert_eq!(run_command(BASE, CMD_SET_CONTROL, &|| 0x20), Some(1));
        assert_eq!(run_command(BASE, CMD_GET_CONTROL_FLAG, &|| unreachable!()), Some(1));
        assert_eq!(run_command(BASE, CMD_SET_MODE, &|| 1), Some(1));
        assert_eq!(run_command(BASE, CMD_GET_MODE, &|| unreachable!()), Some(1));
        assert_eq!(run_command(BASE, CMD_BRIGHTNESS_UP, &|| 2), Some(1));
        assert_eq!(run_command(BASE, CMD_GET_BRIGHTNESS, &|| unreachable!()), Some(2));
        assert_eq!(run_command(BASE, 17, &|| unreachable!()), None);
        sim(|s| assert_eq!(wrote(&s.buses[1].slaves[1]), [2, 0x31, 8, 0x20]));
    }

    #[test]
    fn a_failed_bus_write_leaves_the_state_set_but_stops_the_command() {
        let _g = setup(vec![], vec![]);
        assert_eq!(run_command(BASE, CMD_SET_REG0, &|| 5), Some(0));
        assert_eq!(PANEL.get().regs[0], 5);
        assert_eq!(panel_init(BASE), 0);
    }

    #[test]
    fn the_expander_bit_2_helpers_read_modify_write() {
        let _g = setup(vec![], panel_slaves(0b0100_0001));
        assert_eq!(expander_set_bit2(BASE), 1);
        assert_eq!(expander_clear_bit2(BASE), 1);
        assert_eq!(expander_all_high(BASE), 1);
        sim(|s| assert_eq!(wrote(&s.buses[1].slaves[0]), [0x45, 0x41, 0xff]));
    }

    #[test]
    fn byte_writes_give_up_after_four_attempts_on_ddc_and_five_on_the_panel_bus() {
        let _g = setup(vec![], vec![]);
        ddc_start(BASE);
        panel_start(BASE);
        assert_eq!(ddc_write_byte(BASE, 0xa0), 1);
        assert!(!panel_write_byte(BASE, 0x70));
        sim(|s| assert_eq!((s.buses[0].starts, s.buses[1].starts), (4, 5)));
    }

    #[test]
    fn waits_up_to_sixty_reads_for_a_slow_device() {
        for (stretch, ok) in [(60, true), (61, false)] {
            let _g = setup(vec![], vec![]);
            *VERBOSE.get() = 1;
            sim(|s| s.buses[0].stretching = stretch);
            assert_eq!(ddc_wait_scl_high(BASE), ok);
            sim(|s| {
                let slow = s.printed.iter().filter(|p| p.1 == "i2c_sync_clk: Slow dev.\n").count();
                assert_eq!(slow, usize::from(!ok));
            });
        }
        let _g = setup(vec![], vec![]);
        *VERBOSE.get() = 1;
        sim(|s| s.buses[1].stretching = 99);
        assert!(!panel_wait_scl_high(BASE));
        sim(|s| assert_eq!(s.printed, [(6, "i2cfp_sync_clk: Slow dev.\n".to_string(), 0)]));
    }

    #[test]
    fn an_edid_read_works_with_a_slow_monitor() {
        let _g = setup(vec![Slave::new(0xa0, edid(), true)], vec![]);
        sim(|s| s.buses[0].stretch = 5);
        let mut buf = [0u8; 128];
        assert_eq!(ddc_read_edid(BASE, buf.as_mut_ptr()), 0);
        assert_eq!(&buf[..], &edid()[..]);
    }

    #[test]
    fn the_probe_of_device_7e_succeeds_when_it_answers() {
        let _g = setup(vec![], panel_slaves(0));
        assert_eq!(probe_device_7e(BASE), 1);
    }
}
