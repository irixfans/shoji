//! A/V timing: reads the videotiming, videoinput, videooutput and videogenlock variables, programs the two video
//! chips through MACE's i2c controller and the video blocks from the register tables, and records the outcome in
//! videostatus.

use crate::rt::Global;
use crate::video_i2c_config_regs::*;

const NAME_STATUS: &[u8] = b"videostatus\0";
const NAME_TIMING: &[u8] = b"videotiming\0";
const NAME_INPUT: &[u8] = b"videoinput\0";
const NAME_OUTPUT: &[u8] = b"videooutput\0";
const NAME_GENLOCK: &[u8] = b"videogenlock\0";
const NAME_VHW_CFG: &[u8] = b"videovhw_cfg\0";
const STATUS_ILLEGAL: &[u8] = b"illegal_env_var\0";
const STATUS_AV_ERROR: &[u8] = b"av_error\0";
const STATUS_INITED: &[u8] = b"inited\0";

/// The result of a failed i2c step: a timeout or error (8), or a wait that could not finish (-1).
const I2C_TIMEOUT: i32 = 8;
const I2C_FAILED: i32 = -1;
/// The code the retry loops try again on; nothing in the routines they call returns it.
const I2C_RETRY: i32 = 3;
const RETRIES: u32 = 5;
const POLLS: u32 = 200;
/// Spin counts between status reads (iterations of a counted loop, no device access).
const SPIN_STATUS: u32 = 20;
const SPIN_BUS: u32 = 50;

/// Which video chip register set a value is for.
const NTSC: u32 = 0;

/// A video chip on the i2c bus: its address, registers `first` to `last`, the register read to see it is there
/// (-2: none) and flags (bit 0 writes in one transfer, bit 1 reads send a register number first).
pub struct Chip {
    pub address: u8,
    pub first: u8,
    pub last: u8,
    pub probe_reg: i16,
    pub flags: u16,
    /// Where its entries start in `REGS`.
    start: usize,
}

const FLAG_SEQUENTIAL: u16 = 1;
const FLAG_REG_READ: u16 = 2;

/// The two chips' register tables one after the other; the timing code changes entries in place.
static REGS: Global<[[u8; 4]; 100]> = Global::new(joined_regs());

const fn joined_regs() -> [[u8; 4]; 100] {
    let mut out = [[0; 4]; 100];
    let mut i = 0;
    while i < 32 {
        out[i] = CHIP_48_REGS[i];
        i += 1;
    }
    while i < 100 {
        out[i] = CHIP_88_REGS[i - 32];
        i += 1;
    }
    out
}

pub static CHIP_48: Chip = Chip { address: 0x48, first: 0x00, last: 0x1f, probe_reg: 0x1f, flags: 0x000f, start: 0 };
pub static CHIP_88: Chip = Chip { address: 0x88, first: 0x3a, last: 0x7d, probe_reg: -2, flags: 0x000d, start: 32 };

impl Chip {
    fn regs(&self) -> &'static mut [[u8; 4]] {
        &mut REGS.get()[self.start..self.start + usize::from(self.last - self.first) + 1]
    }
}

/// The video block tables, modified in place by `apply_av_timing`.
static INPUT_NTSC_TABLE: Global<[[u32; 2]; 7]> = Global::new(INPUT_NTSC);
static INPUT_PAL_TABLE: Global<[[u32; 2]; 7]> = Global::new(INPUT_PAL);
static OUTPUT_NTSC_TABLE: Global<[[u32; 2]; 8]> = Global::new(OUTPUT_NTSC);
static OUTPUT_PAL_TABLE: Global<[[u32; 2]; 8]> = Global::new(OUTPUT_PAL);

/// Stores of the video input block, as (register offset, table doubleword) in write order; both blocks first
/// get zero at offsets 0 and 0x10.
const INPUT_LAYOUT: [(u32, usize); 9] =
    [(0x30, 0), (0x48, 0), (0x38, 1), (0x50, 2), (0x28, 3), (0x40, 4), (0x58, 4), (0x20, 5), (0x10, 6)];
const OUTPUT_LAYOUT: [(u32, usize); 9] =
    [(0x30, 0), (0x40, 0), (0x38, 1), (0x48, 2), (0x28, 3), (0x20, 4), (0x10, 5), (0x50, 6), (0x58, 7)];
const BLOCK_ZEROED: [u32; 2] = [0x00, 0x10];
/// Table doublewords the variables are or-ed into: the input block's seventh, the output block's sixth; the
/// output block's eighth takes videovhw_cfg.
const INPUT_MODE_DW: usize = 6;
const OUTPUT_MODE_DW: usize = 5;
const OUTPUT_CFG_DW: usize = 7;

/// Compares the variable's value with each name in turn: the first match's code, or -1 for none or unset.
fn lookup(var: &'static [u8], names: &[(&'static [u8], i32)], prefix: bool) -> i32 {
    let v = ext::getenv(var);
    if v.is_null() {
        return -1;
    }
    for &(name, code) in names {
        let same =
            if prefix { ext::strncasecmp(v, name.as_ptr(), name.len() as i32 - 1) } else { ext::strcasecmp(v, name.as_ptr()) };
        if same == 0 {
            return code;
        }
    }
    -1
}

/// videotiming: ntsc is 0 and pal 1; only the first four or three letters have to match.
pub fn video_timing_name_lookup() -> i32 {
    lookup(NAME_TIMING, &[(b"ntsc\0", 0), (b"pal\0", 1)], true)
}

/// videoinput: composite 0, svideo 1, digital 4, loopback 8.
pub fn video_input_lookup() -> i32 {
    lookup(NAME_INPUT, &[(b"composite\0", 0), (b"svideo\0", 1), (b"digital\0", 4), (b"loopback\0", 8)], false)
}

/// videooutput: image 10, black 20, colorbars 0x814.
pub fn video_output_lookup() -> i32 {
    lookup(NAME_OUTPUT, &[(b"image\0", 10), (b"black\0", 20), (b"colorbars\0", 0x814)], false)
}

/// videogenlock: internal 0, external 0x40, analog 0x80, digital 0xc0.
pub fn video_genlock_lookup() -> i32 {
    lookup(NAME_GENLOCK, &[(b"internal\0", 0), (b"external\0", 0x40), (b"analog\0", 0x80), (b"digital\0", 0xc0)], false)
}

fn put(addr: u32, lo: u32) {
    ext::w64(addr, lo as i32 as i64 as u64);
}

fn status_lo() -> u32 {
    ext::r64(MACE_I2C_CONTROL) as u32
}

fn spin(n: u32) {
    for _ in 0..n {
        ext::spin();
    }
}

/// Waits for the byte in progress to finish: up to 200 reads of the status. 0, or 8 on timeout.
pub fn wait_not_busy() -> i32 {
    for _ in 0..POLLS {
        if status_lo() & STATUS_BUSY == 0 {
            return 0;
        }
        spin(SPIN_STATUS);
    }
    I2C_TIMEOUT
}

/// After a data byte: with `check_busy`, first waits out a byte in progress (-1 if it does not finish); then waits
/// for the not-acknowledge flag to clear. 0, 8 on timeout, -1.
pub fn wait_byte_done(check_busy: bool) -> i32 {
    let mut st = status_lo();
    if check_busy && st & STATUS_BUSY != 0 {
        if wait_not_busy() != 0 {
            return I2C_FAILED;
        }
        st = status_lo();
    }
    if st & STATUS_NACK == 0 {
        return 0;
    }
    for _ in 0..POLLS {
        spin(SPIN_STATUS);
        if status_lo() & STATUS_NACK == 0 {
            return 0;
        }
    }
    I2C_TIMEOUT
}

/// Writes the control word to take the bus. A bus that is already owned is forced idle first (bit 0 clear) and
/// waited for. 0, or 8 on timeout or error.
pub fn take_bus(command: u32) -> i32 {
    if status_lo() & STATUS_OWNED == 0 {
        put(MACE_I2C_CONTROL, command);
        return 0;
    }
    put(MACE_I2C_CONTROL, command & !CONTROL_KEEP);
    spin(SPIN_BUS);
    let mut left = POLLS;
    loop {
        spin(SPIN_BUS);
        if status_lo() & STATUS_OWNED == 0 {
            break;
        }
        left -= 1;
        if left == 0 {
            return I2C_TIMEOUT;
        }
    }
    if status_lo() & STATUS_ERROR != 0 { I2C_TIMEOUT } else { 0 }
}

/// What a register read asks for.
pub enum ReadAt {
    /// The chip's current register.
    Current,
    /// Register number.
    Reg(u8),
}

/// One register read: the chip's word on success, -1 if a step fails, 8 if the final wait times out.
pub fn read_register(chip: &Chip, at: ReadAt) -> i32 {
    let at = if chip.flags & FLAG_REG_READ == 0 { ReadAt::Current } else { at };
    if take_bus(CONTROL_HOLD | CONTROL_KEEP) != 0 {
        return I2C_FAILED;
    }
    if let ReadAt::Reg(reg) = at {
        put(MACE_I2C_DATA, u32::from(chip.address));
        if wait_byte_done(true) != 0 {
            return I2C_FAILED;
        }
        put(MACE_I2C_CONTROL, CONTROL_KEEP);
        put(MACE_I2C_DATA, u32::from(reg));
        if wait_byte_done(true) != 0 || take_bus(CONTROL_HOLD | CONTROL_KEEP) != 0 {
            return I2C_FAILED;
        }
    }
    put(MACE_I2C_DATA, u32::from(chip.address | 1));
    if wait_byte_done(true) != 0 {
        return I2C_FAILED;
    }
    put(MACE_I2C_CONTROL, CONTROL_RECEIVE | CONTROL_KEEP);
    let r = wait_not_busy();
    if r != 0 {
        return r;
    }
    let data = ext::r64(MACE_I2C_DATA) as u32;
    put(MACE_I2C_CONTROL, 0);
    data as i32
}

/// Retries a transfer step up to five more times while it answers 3.
fn retrying(mut step: impl FnMut() -> i32) -> i32 {
    let mut left = RETRIES;
    loop {
        let r = step();
        if r != I2C_RETRY || left == 0 {
            return r;
        }
        left -= 1;
    }
}

/// Starts a write: the chip's address, then register number `reg`. The bus stays held.
pub fn send_address_and_register(chip: &Chip, reg: u32) -> i32 {
    retrying(|| {
        let mut r = take_bus(CONTROL_HOLD);
        if r == 0 {
            put(MACE_I2C_DATA, u32::from(chip.address));
            r = wait_byte_done(true);
            if r == 0 {
                put(MACE_I2C_DATA, reg);
                r = wait_byte_done(true);
            }
        }
        r
    })
}

/// Writes one register: address, register number, then the value as the last byte, which releases the bus.
pub fn write_register(chip: &Chip, reg: u8, value: u8) -> i32 {
    retrying(|| {
        let mut r = send_address_and_register(chip, u32::from(reg));
        if r == 0 {
            put(MACE_I2C_CONTROL, CONTROL_KEEP);
            put(MACE_I2C_DATA, u32::from(value));
            r = wait_byte_done(true);
        }
        r
    })
}

fn is_skipped(entry: &[u8; 4]) -> bool {
    entry[3] & ENTRY_SKIP_FLAGS != 0
}

/// Writes every register of the chip that is not marked skipped, with the value for `timing` (0 NTSC, 1 PAL):
/// one register at a time, or in one auto-incrementing transfer that restarts after each skipped register.
pub fn write_all_registers(chip: &Chip, timing: u32) -> i32 {
    let regs = chip.regs();
    let sequential = chip.flags & FLAG_SEQUENTIAL != 0;
    let mut need_address = true;
    let mut idle = true;
    for (i, reg) in (chip.first..=chip.last).enumerate() {
        let entry = &regs[i];
        if is_skipped(entry) {
            idle_after_skip(&mut need_address, &mut idle);
            continue;
        }
        let value = entry[1 + timing as usize];
        if !sequential {
            let r = write_register(chip, entry[0], value);
            if r != 0 {
                return r;
            }
            continue;
        }
        if need_address {
            let r = send_address_and_register(chip, u32::from(reg));
            need_address = false;
            if r != 0 {
                return r;
            }
            idle = false;
        }
        if reg == chip.last || regs.get(i + 1).is_some_and(is_skipped) {
            put(MACE_I2C_CONTROL, CONTROL_KEEP);
            idle = true;
        }
        put(MACE_I2C_DATA, u32::from(value));
        let r = wait_byte_done(true);
        if r != 0 {
            return r;
        }
    }
    if !idle {
        put(MACE_I2C_CONTROL, CONTROL_KEEP);
    }
    0
}

/// A skipped register ends a sequential transfer: the next one has to send the address again.
fn idle_after_skip(need_address: &mut bool, idle: &mut bool) {
    let was_idle = *idle;
    *need_address = true;
    if !was_idle {
        *idle = true;
        put(MACE_I2C_CONTROL, CONTROL_KEEP);
    }
}

/// The table entry for register `reg`, by a walk from the first.
pub fn find_entry(chip: &Chip, reg: u8) -> Option<&'static mut [u8; 4]> {
    chip.regs().iter_mut().find(|e| e[0] == reg)
}

/// Whether the chip answers a read of its probe register.
pub fn chip_present(chip: &Chip) -> bool {
    let r = if chip.probe_reg == -2 {
        read_register(chip, ReadAt::Current)
    } else {
        match find_entry(chip, chip.probe_reg as u8) {
            Some(e) => read_register(chip, ReadAt::Reg(e[0])),
            None => return false,
        }
    };
    r != I2C_FAILED
}

/// Routes the genlock: with `external`, sets bit 3 of the 0x88 chip's register 0x61 and pulses bit 7 of the 0x48
/// chip's register 0x0e; without, clears that bit 3.
pub fn set_genlock_routing(external: bool, timing: u32) {
    let (Some(a), Some(b)) = (find_entry(&CHIP_88, REG_88_GENLOCK), find_entry(&CHIP_48, REG_48_GENLOCK)) else {
        return;
    };
    let va = a[1 + timing as usize];
    let vb = b[1 + timing as usize];
    if !external {
        write_register(&CHIP_88, a[0], va & 0xf7);
    } else {
        write_register(&CHIP_88, a[0], va | 0x08);
        write_register(&CHIP_48, b[0], vb | 0x80);
        write_register(&CHIP_48, b[0], vb & 0x7f);
    }
}

/// Loads one MACE video block: zero at offsets 0 and 0x10, then each table doubleword at the offsets of its layout.
pub fn load_video_block(input: bool, base: u32, table: &[[u32; 2]]) {
    for off in BLOCK_ZEROED {
        ext::w64(base + off, 0);
    }
    let layout: &[(u32, usize)] = if input { &INPUT_LAYOUT } else { &OUTPUT_LAYOUT };
    for &(off, dw) in layout {
        ext::w64(base + off, u64::from(table[dw][0]) << 32 | u64::from(table[dw][1]));
    }
}

/// Sets videostatus to `text` unless the word stock compares, `stale`, already equals it; which word that is on
/// each path is in the commit message.
fn report(status: ext::Str, stale: ext::Str, text: &'static [u8]) {
    if status.is_null() || stale.is_null() || ext::strcmp(stale, text.as_ptr()) != 0 {
        ext::env_set(NAME_STATUS, text);
    }
}

fn or_into(dw: &mut [u32; 2], v: u32) {
    dw[0] |= ((v as i32) >> 31) as u32;
    dw[1] |= v;
}

/// Programs the video chips and blocks from the four variables and says so in videostatus: `inited`, `av_error`
/// when a chip does not answer, `illegal_env_var` when a variable is missing or wrong.
pub fn apply_av_timing() {
    let status = ext::getenv(NAME_STATUS);
    let timing = video_timing_name_lookup();
    let mut input = if timing == -1 { -1 } else { video_input_lookup() };
    let mut output = if input == -1 { -1 } else { video_output_lookup() };
    let genlock = if output == -1 { -1 } else { video_genlock_lookup() };
    if genlock == -1 {
        report(status, status, STATUS_ILLEGAL);
        return;
    }
    if !chip_present(&CHIP_88) || !chip_present(&CHIP_48) {
        report(status, status, STATUS_AV_ERROR);
        return;
    }
    let timing = timing as u32;
    let (input_table, output_table) = if timing == NTSC {
        (INPUT_NTSC_TABLE.get(), OUTPUT_NTSC_TABLE.get())
    } else {
        (INPUT_PAL_TABLE.get(), OUTPUT_PAL_TABLE.get())
    };
    let slot = 1 + timing as usize;
    if input & 1 != 0 {
        if let (Some(a), Some(b)) = (find_entry(&CHIP_48, REG_48_INPUT_A), find_entry(&CHIP_48, REG_48_INPUT_B)) {
            a[slot] |= 0x07;
            b[slot] |= 0x80;
        }
        input -= 1;
    }
    if output & 0x800 != 0 {
        if let Some(e) = find_entry(&CHIP_88, REG_88_OUTPUT) {
            e[slot] = 0x80;
        }
        output -= 0x800;
    }
    or_into(&mut input_table[INPUT_MODE_DW], input as u32);
    or_into(&mut output_table[OUTPUT_MODE_DW], (output | genlock) as u32);
    let cfg = ext::getenv(NAME_VHW_CFG);
    if !cfg.is_null() {
        output_table[OUTPUT_CFG_DW] = ext::strtoull(cfg);
    }
    load_video_block(true, VIDEO_IN1, input_table);
    load_video_block(true, VIDEO_IN2, input_table);
    load_video_block(false, VIDEO_OUT, output_table);
    write_all_registers(&CHIP_88, timing);
    write_all_registers(&CHIP_48, timing);
    set_genlock_routing(genlock == 0x80, timing);
    report(status, cfg, STATUS_INITED);
}

#[cfg(target_arch = "mips")]
mod ext {
    pub use crate::hw::{r64, w64};

    pub type Str = *const u8;

    pub fn getenv(name: &'static [u8]) -> Str {
        crate::env_core::getenv(name.as_ptr())
    }

    pub fn env_set(name: &'static [u8], value: &'static [u8]) {
        crate::env_core::env_set(name.as_ptr(), value.as_ptr(), 0);
    }

    pub fn strncasecmp(s: Str, lit: *const u8, n: i32) -> i32 {
        crate::libc_string_mem::strncasecmp(s, lit, n)
    }

    pub fn strcasecmp(s: Str, lit: *const u8) -> i32 {
        crate::libc_string_mem::strcasecmp(s, lit)
    }

    pub fn strcmp(a: Str, b: *const u8) -> i32 {
        crate::libc_string_mem::strcmp(a, b)
    }

    /// The number in `s` as a pair of words, high first.
    pub fn strtoull(s: Str) -> [u32; 2] {
        let mut out = [0u32; 2];
        crate::libc_strtol::strtoull_base(s, out.as_mut_ptr());
        out
    }

    /// One turn of a counted wait loop.
    pub fn spin() {
        core::hint::black_box(());
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashMap};
    use std::ffi::CStr;

    pub type Str = *const u8;

    /// A device on the simulated i2c bus: registers behind an auto-incrementing pointer.
    pub struct Dev {
        pub address: u8,
        pub regs: [u8; 256],
        pub ptr: u8,
        pub writes: Vec<(u8, u8)>,
    }

    impl Dev {
        pub fn new(address: u8) -> Self {
            Dev { address, regs: [0; 256], ptr: 0, writes: vec![] }
        }
    }

    /// MACE's i2c controller as QEMU's model has it (control bit 0 clear forces idle, bit 2 holds the bus), the video
    /// blocks and the environment.
    #[derive(Default)]
    pub struct World {
        pub devs: Vec<Dev>,
        pub log: Vec<(char, u32, u64)>,
        pub video: BTreeMap<u32, u64>,
        pub starts: u32,
        pub busy_reads: u32,
        pub spins: u32,
        control: u32,
        owned: bool,
        recv: bool,
        cur: Option<usize>,
        pointer_set: bool,
        nack: bool,
        pub env: HashMap<Vec<u8>, usize>,
        pub env_sets: Vec<(String, String)>,
    }

    thread_local!(pub static WORLD: RefCell<World> = RefCell::new(World::default()));

    impl World {
        pub fn owned_for_test(&self) -> bool {
            self.owned
        }

        fn stop(&mut self) {
            self.owned = false;
            self.cur = None;
        }
    }

    pub fn leak(s: &str) -> usize {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        Box::leak(v.into_boxed_slice()).as_ptr() as usize
    }

    pub fn r64(addr: u32) -> u64 {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            let v = match addr {
                super::MACE_I2C_CONTROL => {
                    let busy = w.busy_reads > 0;
                    w.busy_reads = w.busy_reads.saturating_sub(1);
                    u64::from(
                        w.control
                            | u32::from(w.owned)
                            | if busy { super::STATUS_BUSY } else { 0 }
                            | if w.nack { super::STATUS_NACK } else { 0 },
                    )
                }
                super::MACE_I2C_DATA => {
                    assert!(w.control & 2 != 0 && w.owned && w.recv, "data read outside a receive");
                    let at = w.cur.expect("addressed");
                    let d = &mut w.devs[at];
                    let b = d.regs[d.ptr as usize];
                    d.ptr = d.ptr.wrapping_add(1);
                    if w.control & 4 == 0 {
                        w.stop();
                    }
                    u64::from(b)
                }
                _ => panic!("read of {addr:#x}"),
            };
            w.log.push(('r', addr, v));
            v
        })
    }

    pub fn w64(addr: u32, v: u64) {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            match addr {
                super::MACE_I2C_CONTROL => {
                    w.log.push(('w', addr, v));
                    w.control = v as u32 & 6;
                    if v & 1 == 0 {
                        w.stop();
                    }
                }
                super::MACE_I2C_DATA => {
                    w.log.push(('w', addr, v));
                    let b = v as u8;
                    if !w.owned {
                        w.starts += 1;
                        w.owned = true;
                        w.recv = b & 1 != 0;
                        w.pointer_set = false;
                        w.cur = w.devs.iter().position(|d| d.address == b & 0xfe);
                        w.nack = w.cur.is_none();
                    } else if let Some(i) = w.cur {
                        let set = w.pointer_set;
                        let d = &mut w.devs[i];
                        if !set {
                            d.ptr = b;
                        } else {
                            let at = d.ptr;
                            d.regs[at as usize] = b;
                            d.writes.push((at, b));
                            d.ptr = at.wrapping_add(1);
                        }
                        w.pointer_set = true;
                        w.nack = false;
                    }
                    if w.control & 4 == 0 {
                        w.stop();
                    }
                }
                _ => {
                    w.video.insert(addr, v);
                }
            }
        })
    }

    pub fn getenv(name: &'static [u8]) -> Str {
        let key = name[..name.len() - 1].to_vec();
        WORLD.with(|w| w.borrow().env.get(&key).map_or(std::ptr::null(), |&p| p as Str))
    }

    pub fn env_set(name: &'static [u8], value: &'static [u8]) {
        let text = |b: &[u8]| String::from_utf8(b[..b.len() - 1].to_vec()).unwrap();
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.env_sets.push((text(name), text(value)));
            w.env.insert(name[..name.len() - 1].to_vec(), leak(&text(value)));
        })
    }

    fn cstr<'a>(p: *const u8) -> &'a [u8] {
        unsafe { CStr::from_ptr(p.cast()) }.to_bytes()
    }

    fn cmp(a: &[u8], b: &[u8]) -> i32 {
        (a.cmp(b) as i32).signum()
    }

    pub fn strncasecmp(s: Str, lit: *const u8, n: i32) -> i32 {
        let (a, b) = (cstr(s).to_ascii_lowercase(), cstr(lit).to_ascii_lowercase());
        let n = n as usize;
        cmp(&a[..a.len().min(n)], &b[..b.len().min(n)])
    }

    pub fn strcasecmp(s: Str, lit: *const u8) -> i32 {
        cmp(&cstr(s).to_ascii_lowercase(), &cstr(lit).to_ascii_lowercase())
    }

    pub fn strcmp(a: Str, b: *const u8) -> i32 {
        cmp(cstr(a), cstr(b))
    }

    pub fn strtoull(s: Str) -> [u32; 2] {
        let t = std::str::from_utf8(cstr(s)).unwrap();
        let v = match t.strip_prefix("0x") {
            Some(h) => u64::from_str_radix(h, 16).unwrap(),
            None => t.parse().unwrap_or(0),
        };
        [(v >> 32) as u32, v as u32]
    }

    pub fn spin() {
        WORLD.with(|w| w.borrow_mut().spins += 1);
    }
}

#[cfg(test)]
mod tests {
    use super::ext::{Dev, WORLD, leak};
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    static LOCK: Mutex<()> = Mutex::new(());

    /// A fresh world with both chips on the bus and the chip and video tables as they start.
    fn setup(chips: bool) -> MutexGuard<'static, ()> {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        *REGS.get() = joined_regs();
        *INPUT_NTSC_TABLE.get() = INPUT_NTSC;
        *INPUT_PAL_TABLE.get() = INPUT_PAL;
        *OUTPUT_NTSC_TABLE.get() = OUTPUT_NTSC;
        *OUTPUT_PAL_TABLE.get() = OUTPUT_PAL;
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            *w = Default::default();
            if chips {
                w.devs = vec![Dev::new(0x48), Dev::new(0x88)];
            }
        });
        g
    }

    fn world<T>(f: impl FnOnce(&mut ext::World) -> T) -> T {
        WORLD.with(|w| f(&mut w.borrow_mut()))
    }

    fn setenv(name: &str, value: &str) {
        world(|w| w.env.insert(name.as_bytes().to_vec(), leak(value)));
    }

    fn set_video_env(timing: &str, input: &str, output: &str, genlock: &str) {
        setenv("videotiming", timing);
        setenv("videoinput", input);
        setenv("videooutput", output);
        setenv("videogenlock", genlock);
    }

    #[test]
    fn variables_map_to_codes_and_anything_else_to_minus_one() {
        let _g = setup(false);
        assert_eq!(video_timing_name_lookup(), -1);
        for (v, want) in [("ntsc", 0), ("NTSC-M", 0), ("Pal", 1), ("pal-n", 1), ("ntsx", -1), ("secam", -1)] {
            setenv("videotiming", v);
            assert_eq!(video_timing_name_lookup(), want, "{v}");
        }
        for (v, want) in [("Composite", 0), ("svideo", 1), ("DIGITAL", 4), ("loopback", 8), ("svideo2", -1)] {
            setenv("videoinput", v);
            assert_eq!(video_input_lookup(), want, "{v}");
        }
        for (v, want) in [("image", 10), ("Black", 20), ("colorbars", 0x814), ("color", -1)] {
            setenv("videooutput", v);
            assert_eq!(video_output_lookup(), want, "{v}");
        }
        for (v, want) in [("internal", 0), ("external", 0x40), ("Analog", 0x80), ("digital", 0xc0), ("", -1)] {
            setenv("videogenlock", v);
            assert_eq!(video_genlock_lookup(), want, "{v}");
        }
    }

    #[test]
    fn the_stock_boot_has_no_video_variables_and_only_records_illegal_env_var() {
        let _g = setup(true);
        apply_av_timing();
        world(|w| {
            assert_eq!(w.env_sets, [("videostatus".to_string(), "illegal_env_var".to_string())]);
            assert!(w.log.is_empty() && w.video.is_empty());
        });
        apply_av_timing();
        world(|w| assert_eq!(w.env_sets.len(), 1));
    }

    #[test]
    fn a_register_write_is_address_register_then_value_with_the_hold_dropped_before_the_last_byte() {
        let _g = setup(true);
        assert_eq!(write_register(&CHIP_48, 0x0a, 0x55), 0);
        world(|w| {
            let c = MACE_I2C_CONTROL;
            let d = MACE_I2C_DATA;
            let log: Vec<_> = w.log.iter().map(|&(k, a, v)| (k, a, v as u32)).collect();
            assert_eq!(
                log,
                [('r', c, 0), ('w', c, 4), ('w', d, 0x48), ('r', c, 5), ('w', d, 0x0a), ('r', c, 5), ('w', c, 1),
                 ('w', d, 0x55), ('r', c, 0)]
            );
            assert_eq!(w.devs[0].regs[0x0a], 0x55);
            assert!(!w.owned_for_test());
        });
    }

    #[test]
    fn a_chip_that_does_not_answer_is_absent_after_the_not_acknowledge_wait_runs_out() {
        let _g = setup(true);
        world(|w| w.devs.remove(1));
        assert!(chip_present(&CHIP_48));
        assert!(!chip_present(&CHIP_88));
        world(|w| assert!(w.spins >= 200 * SPIN_STATUS));
    }

    #[test]
    fn registers_are_read_back_by_a_probe_with_or_without_a_register_number() {
        let _g = setup(true);
        world(|w| {
            w.devs[0].regs[0x1f] = 0x5a;
            w.devs[1].ptr = 0x3a;
            w.devs[1].regs[0x3a] = 0x77;
        });
        assert_eq!(read_register(&CHIP_48, ReadAt::Reg(0x1f)), 0x5a);
        assert_eq!(read_register(&CHIP_88, ReadAt::Current), 0x77);
        world(|w| w.devs[1].ptr = 0x3a);
        assert_eq!(read_register(&CHIP_88, ReadAt::Reg(0x1f)), 0x77, "no register number without the flag");
    }

    #[test]
    fn a_busy_controller_is_waited_for_and_gives_up_after_200_reads() {
        let _g = setup(true);
        world(|w| w.busy_reads = 5);
        assert_eq!(wait_not_busy(), 0);
        world(|w| w.busy_reads = 1000);
        assert_eq!(wait_not_busy(), 8);
        world(|w| assert_eq!(w.busy_reads, 800));
    }

    #[test]
    fn a_held_bus_is_forced_idle_before_the_next_transfer() {
        let _g = setup(true);
        assert_eq!(take_bus(CONTROL_HOLD), 0);
        world(|w| w.devs.iter_mut().for_each(|d| d.ptr = 0));
        put(MACE_I2C_DATA, 0x48);
        assert_eq!(take_bus(CONTROL_HOLD | CONTROL_KEEP), 0);
        world(|w| assert!(!w.owned_for_test()));
    }

    #[test]
    fn sequential_chips_get_every_unskipped_register_in_one_transfer_per_run() {
        for (chip, regs, table_col) in [(&CHIP_88, 1usize, 0usize), (&CHIP_88, 2, 1), (&CHIP_48, 1, 2)] {
            let _g = setup(true);
            let idx = usize::from(chip.address != 0x48);
            let timing = (regs - 1) as u32;
            assert_eq!(write_all_registers(chip, timing), 0, "{table_col}");
            let table = chip.regs();
            let runs = {
                let mut n = 0;
                let mut inside = false;
                for e in table.iter() {
                    let skip = e[3] & ENTRY_SKIP_FLAGS != 0;
                    if !skip && !inside {
                        n += 1;
                    }
                    inside = !skip;
                }
                n
            };
            world(|w| {
                assert_eq!(w.starts, runs, "one transfer per run of registers");
                assert!(!w.owned_for_test(), "the bus is released");
                for e in table.iter() {
                    let want = if e[3] & ENTRY_SKIP_FLAGS != 0 { 0 } else { e[1 + timing as usize] };
                    assert_eq!(w.devs[idx].regs[e[0] as usize], want, "register {:#x}", e[0]);
                }
            });
        }
    }

    #[test]
    fn a_chip_that_is_not_sequential_is_written_one_register_at_a_time() {
        let one = Chip { address: 0x48, first: 0x10, last: 0x12, probe_reg: -2, flags: 0, start: 0 };
        let _g = setup(true);
        REGS.get()[..3].copy_from_slice(&[[0x10, 1, 2, 0], [0x11, 3, 4, 4], [0x12, 5, 6, 0]]);
        assert_eq!(write_all_registers(&one, 1), 0);
        world(|w| {
            assert_eq!(w.starts, 2);
            assert_eq!(w.devs[0].writes, [(0x10, 2), (0x12, 6)]);
        });
    }

    #[test]
    fn the_whole_set_up_programs_both_chips_and_the_three_blocks_and_says_inited() {
        let _g = setup(true);
        set_video_env("NTSC", "svideo", "colorbars", "analog");
        setenv("videovhw_cfg", "0x1234");
        apply_av_timing();
        world(|w| {
            assert_eq!(w.env_sets, [("videostatus".to_string(), "inited".to_string())]);
            let out = |off: u32| w.video[&(VIDEO_OUT + off)];
            assert_eq!(out(0x58), 0x1234);
            assert_eq!(out(0x10), u64::from(OUTPUT_NTSC[5][1] | 0x14 | 0x80) | u64::from(OUTPUT_NTSC[5][0]) << 32);
            assert_eq!(out(0x00), 0);
            let inp = |base: u32, off: u32| w.video[&(base + off)];
            for base in [VIDEO_IN1, VIDEO_IN2] {
                assert_eq!(inp(base, 0x30), u64::from(INPUT_NTSC[0][1]));
                assert_eq!(inp(base, 0x10), u64::from(INPUT_NTSC[6][1]));
            }
            let d48 = &w.devs[0];
            assert_eq!(d48.regs[0x02], 0xd8 | 0x07);
            assert_eq!(d48.regs[0x09], 0x02 | 0x80);
            let r0e: Vec<u8> = d48.writes.iter().filter(|x| x.0 == 0x0e).map(|x| x.1).collect();
            assert_eq!(r0e, [0x01, 0x81, 0x01]);
            let d88 = &w.devs[1];
            assert_eq!(d88.regs[0x3a], 0x80);
            assert_eq!(d88.regs[0x61], 0x15 | 0x08);
        });
    }

    #[test]
    fn pal_and_internal_sync_use_the_pal_tables_and_clear_the_genlock_bit() {
        let _g = setup(true);
        set_video_env("pal", "composite", "image", "internal");
        apply_av_timing();
        world(|w| {
            assert_eq!(w.devs[1].regs[0x61], 0x06 & 0xf7);
            assert_eq!(w.video[&(VIDEO_OUT + 0x58)], u64::from(OUTPUT_PAL[7][1]) | u64::from(OUTPUT_PAL[7][0]) << 32);
            assert_eq!(w.video[&(VIDEO_OUT + 0x10)], u64::from(OUTPUT_PAL[5][1] | 10) | u64::from(OUTPUT_PAL[5][0]) << 32);
            assert_eq!(w.env_sets.last().unwrap().1, "inited");
        });
    }

    #[test]
    fn a_missing_chip_says_av_error_and_a_bad_variable_says_illegal_env_var() {
        let _g = setup(false);
        set_video_env("ntsc", "svideo", "image", "internal");
        apply_av_timing();
        world(|w| {
            assert_eq!(w.env_sets, [("videostatus".to_string(), "av_error".to_string())]);
            assert!(w.video.is_empty());
        });
        setenv("videogenlock", "sideways");
        world(|w| w.env.remove(&b"videostatus".to_vec()));
        apply_av_timing();
        world(|w| assert_eq!(w.env_sets.last().unwrap().1, "illegal_env_var"));
    }

    #[test]
    fn the_success_path_compares_the_vhw_cfg_value_with_inited_not_the_status() {
        let _g = setup(true);
        set_video_env("ntsc", "digital", "black", "external");
        setenv("videovhw_cfg", "7");
        setenv("videostatus", "inited");
        apply_av_timing();
        world(|w| assert_eq!(w.env_sets.len(), 1));
        setenv("videovhw_cfg", "inited");
        world(|w| w.env_sets.clear());
        apply_av_timing();
        world(|w| assert!(w.env_sets.is_empty()));
    }
}
