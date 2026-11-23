//! Indy (IP24) on iris, little-endian, entered by the stock PROM's hand-off (see
//! `stub/`). Console is the Z85C30 channel B, polled. The code runs from RAM
//! at physical 0x20000: SGI's PROM stays in the chain, so there is no flash.
//!
//! Byte order follows the Indy chips, which follow the CPU: word registers keep
//! their value, 8-bit IOC devices are read and written as bytes at the lane the
//! model maps to the register.
use crate::cpu::{kseg1, Global};
use crate::tree::*;
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

// The stub and the PROM hook share these values with the layer.
#[path = "../../stub/src/common.rs"]
mod handoff;
use handoff::{HANDOFF_MAGIC, HANDOFF_PHYS as RESTART_PHYS, LAYER_ENTRY, LAYER_STACK, LAYER_STATUS, RAMDISK_PHYS as RAMDISK};

pub const NAME: &str = "Indy (IP24)";
/// Banks 0 and 1 of 128 MiB, base-0 bank first, as the stub's MEMCFG leaves them.
pub const RAM_BYTES: u32 = 256 << 20;
pub const RAMDISK_PHYS: u32 = RAMDISK;
/// CP0 Count at half of the 150 MHz R4400 model's clock.
pub const COUNT_HZ: u32 = 75_000_000;
pub const BOOT_DEV: &str = "scsi(0)disk(2)rdisk(0)";
/// The layer's image, stacks and the pages below stay out of NT's free memory:
/// a restart re-enters the layer, and the HAL reads them.
pub const PERMANENT_PAGES: (u32, u32) = (0x20, 0x64);
/// The display miniport's shadow frame (1280x1024, one byte a pixel), kept out of NT's free memory.
/// `MmMapVideoDisplay` maps in 1 MiB TLB pages and rounds the base down to one, so the shadow
/// starts on a 1 MiB boundary and the 2 MiB pair behind it is reserved.
#[cfg(feature = "newport")]
pub const SHADOW_BYTES: u32 = 1280 * 1024;
#[cfg(feature = "newport")]
pub const SHADOW_RESERVE: u32 = 2 << 20;
#[cfg(not(feature = "newport"))]
pub const SHADOW_RESERVE: u32 = 0;
pub const SHADOW_PHYS: u32 = RAM_BYTES - SHADOW_RESERVE;
/// The R4400SC's secondary cache, 1 MiB in the iris model; the line comes from Config.SB.
const SC_BYTES: u32 = 1 << 20;
/// Config.SC set means no secondary cache.
const SC: u32 = 1 << 17;
const BOOT_VARS_PHYS: u32 = RESTART_PHYS + 0x1000;
const BOOT_VARS_SIZE: u32 = 0x1000;

const SCC_B: u32 = 0xbfbd_9830; // KSEG1 of 0x1fbd9830: command at +0, data at +4
const KBD_DATA: u32 = 0x1fbd_9840;
const KBD_CMD: u32 = 0x1fbd_9844;

const RR0_RX_READY: u8 = 1;
const RR0_TX_EMPTY: u8 = 4;

unsafe extern "C" {
    fn fw_exception() -> !;
}

fn scc_cmd(reg: u8, v: u8) {
    unsafe {
        write_volatile(SCC_B as *mut u8, reg);
        write_volatile(SCC_B as *mut u8, v);
    }
}

fn rr0() -> u8 {
    unsafe { read_volatile(SCC_B as *const u8) }
}

/// The CPU restarted with BEV set; exceptions go to RAM from here, the way NT's
/// loaders expect them, since the PROM's vectors run big-endian code.
fn install_vectors() {
    let target = fw_exception as *const () as usize as u32;
    // lui k0, hi; ori k0, k0, lo; jr k0; lui sp, 0xa005 (the exception stack)
    let code = [
        0x3c1a_0000 | target >> 16,
        0x375a_0000 | target & 0xffff,
        0x0340_0008,
        0x3c1d_a005,
    ];
    for vec in [0xa000_0000u32, 0xa000_0080, 0xa000_0100, 0xa000_0180] {
        for (i, w) in code.iter().enumerate() {
            unsafe { write_volatile((vec + 4 * i as u32) as *mut u32, *w) };
        }
    }
}

/// The MC may decode the 512 KiB alias of the bank at 0x08000000 over a bank
/// moved to base 0; the loader also needs RAM at its link address, 0x600000.
fn probe_ram() {
    let at = |phys: u32| kseg1(phys) as *mut u32;
    let (a, b, c) = (at(0x7_f000), at(0x0807_f000), at(0x60_0000));
    let (separate, loader) = unsafe {
        let (sa, sb) = (read_volatile(a), read_volatile(b));
        write_volatile(a, 0x1111_1111);
        write_volatile(b, 0x2222_2222);
        let separate = read_volatile(a) == 0x1111_1111 && read_volatile(b) == 0x2222_2222;
        write_volatile(a, sa);
        write_volatile(b, sb);
        write_volatile(c, 0xa5a5_5a5a);
        (separate, read_volatile(c) == 0xa5a5_5a5a)
    };
    crate::p!("[ip22] RAM at 0 is its own bank, not the alias: {}; RAM at 0x600000: {}\n", separate, loader);
}

/// One cache index operation over `size` bytes from the start of KSEG0.
unsafe fn index_all<const OP: u32>(size: u32, line: u32) {
    unsafe {
        asm!(
            ".set push", ".set noreorder", ".set noat", ".set mips3",
            "1: cache {op}, 0({a})",
            "addu {a}, {a}, {l}",
            "bne {a}, {e}, 1b",
            "nop",
            ".set pop",
            op = const OP, a = inout(reg) 0x8000_0000u32 => _, l = in(reg) line,
            e = in(reg) 0x8000_0000u32 + size,
            options(nostack),
        );
    }
}

/// ARC FlushAllCaches: write back the primary D-cache and invalidate the I-cache
/// by index, so what the loaders stored through KSEG0 is what the kernel runs.
/// No memory setup of its own to check.
pub fn memory_ok() -> bool {
    true
}

pub fn flush_caches() {
    let cfg = config();
    unsafe {
        index_all::<0x01>(4096 << (cfg >> 6 & 7), 16 << (cfg >> 4 & 1));
        if cfg & SC == 0 {
            index_all::<0x03>(SC_BYTES, 16 << (cfg >> 22 & 3));
        }
        index_all::<0x00>(4096 << (cfg >> 9 & 7), 16 << (cfg >> 5 & 1));
    }
}

/// The entry state the HAL expects: Config.K0 = 3, both primary caches and the
/// TLB initialised, INT3 sources masked and the HPC3 SCSI DMA stopped.
fn entry_state(cfg: u32) {
    let (isz, dsz) = (4096u32 << (cfg >> 9 & 7), 4096u32 << (cfg >> 6 & 7));
    let (iline, dline) = (16u32 << (cfg >> 5 & 1), 16u32 << (cfg >> 4 & 1));
    unsafe {
        asm!(
            ".set push", ".set noat", ".set noreorder",
            "mfc0 {t}, $16",
            "ori {t}, {t}, 7",
            "xori {t}, {t}, 4", // K0 = 3, the rest as it was
            "mtc0 {t}, $16",
            "mtc0 $0, $6",      // Wired
            "mtc0 $0, $5",      // PageMask
            "mtc0 $0, $2",
            "mtc0 $0, $3",
            "li {i}, 0",
            "li {n}, 48",
            "1: sll {t}, {i}, 13",
            "lui {h}, 0x8000",
            "addu {h}, {h}, {t}",
            "mtc0 {h}, $10",    // distinct EntryHi in KSEG0, which never matches
            "mtc0 {i}, $0",
            "nop", "nop",
            "tlbwi",
            "addiu {i}, {i}, 1",
            "bne {i}, {n}, 1b",
            "nop",
            ".set pop",
            t = out(reg) _, i = out(reg) _, n = out(reg) _, h = out(reg) _,
            options(nostack),
        );
        // Index store tag with zero tags invalidates every line, I, D and secondary.
        asm!("mtc0 $0, $28", "mtc0 $0, $29", options(nomem, nostack));
        index_all::<0x08>(isz, iline);
        index_all::<0x09>(dsz, dline);
        if cfg & SC == 0 {
            index_all::<0x0b>(SC_BYTES, 16 << (cfg >> 22 & 3));
        }
        // Byte registers at the lane the CPU's endian bit selects: offset +0.
        for off in [0x84u32, 0x8c, 0x94, 0x98] {
            write_volatile((0xbfbd_9800 + off) as *mut u8, 0);
        }
        write_volatile(0xbfb9_1004 as *mut u32, 0); // SCSI channel 0 control: not active
    }
    crate::p!("[ip22] entry state: K0 3, I-cache {} KiB/{} B and D-cache {} KiB/{} B tagged clear, TLB cleared, INT3 masked, SCSI DMA stopped\n",
        isz >> 10, iline, dsz >> 10, dline);
}

const MC_EEROM: u32 = 0xbfa0_0030;

/// One word of the MC's CPU-config 93C56, read bit by bit (read only).
fn eeprom_word(n: u32) -> u16 {
    const CS: u32 = 1 << 1;
    const SK: u32 = 1 << 2;
    const SO: u32 = 1 << 3;
    let wr = |v: u32| unsafe { write_volatile(MC_EEROM as *mut u32, v) };
    let send = |bit: u32| {
        let so = if bit != 0 { SO } else { 0 };
        wr(CS | so);
        wr(CS | SK | so);
        wr(CS | so);
    };
    wr(0);
    wr(CS);
    for bit in [1, 1, 0] {
        send(bit); // start bit, then the READ opcode
    }
    for i in (0..8).rev() {
        send(n >> i & 1);
    }
    let mut v = 0u16;
    for _ in 0..16 {
        wr(CS | SK);
        wr(CS);
        v = v << 1 | (unsafe { read_volatile(MC_EEROM as *const u32) } >> 4 & 1) as u16;
    }
    wr(0);
    v
}

/// Count ticks per tick of 8254 counter 2 (1 MHz), over about 5 ms of Count.
fn count_per_pit_tick() -> u32 {
    let ctl = 0xbfbd_98bc as *mut u8;
    let c2 = 0xbfbd_98b8 as *mut u8;
    let read = || unsafe {
        write_volatile(ctl, 0x80); // latch counter 2
        let lo = read_volatile(c2 as *const u8) as u32;
        lo | (read_volatile(c2 as *const u8) as u32) << 8
    };
    unsafe {
        write_volatile(ctl, 0xb4); // counter 2, lsb then msb, mode 2
        write_volatile(c2, 0xff);
        write_volatile(c2, 0xff);
    }
    let (c0, p0) = (crate::cpu::count(), read());
    while crate::cpu::count().wrapping_sub(c0) < COUNT_HZ / 200 {}
    let (c1, p1) = (crate::cpu::count(), read());
    let ticks = u32::from(p0.wrapping_sub(p1));
    if ticks == 0 { 0 } else { c1.wrapping_sub(c0) / ticks }
}

/// Words the HAL reads from the system node: version, board (0 Indy), Config at
/// hand-off, CPU-config EEPROM word 17, scsihostid, boot-variable page and size,
/// restart marker address. Physical addresses.
static PLATFORM: Global<[u32; 8]> = Global::new([0; 8]);

pub fn init() {
    install_vectors();
    scc_cmd(5, 0x68); // 8 bits, transmitter on
    let cfg = config();
    // The MC's endian bit (17 or 18, unresolved) is only logged, never written.
    let mc = unsafe { read_volatile(0xbfa0_0000 as *const u32) }; // even word: a little-endian CPU's address
    crate::p!("\n[ip22] Config {:#x} (BE {}), MC CPUCTRL0 {:#x}\n", cfg, cfg >> 15 & 1, mc);
    probe_ram();
    entry_state(cfg);
    crate::cpu::park_compare();
    let w17 = u32::from(eeprom_word(17));
    crate::p!("[ip22] CPU-config EEPROM word 0 {:#06x}, word 17 {:#06x}\n", eeprom_word(0), w17);
    crate::p!("[ip22] Count ticks per 8254 counter 2 tick: {} (Count {} Hz)\n", count_per_pit_tick(), COUNT_HZ);
    let hid = unsafe { read_volatile(kseg1(RESTART_PHYS + 32) as *const u32) };
    *PLATFORM.m() = [1, 0, cfg, w17, hid, BOOT_VARS_PHYS, BOOT_VARS_SIZE, RESTART_PHYS];
}

/// After the tree and the environment exist: platform data for the HAL on the
/// system node, the environment in its boot-variable page, and the restart
/// marker the PROM hook looks for after a WR_ST.
pub fn ready() {
    let data = unsafe { core::slice::from_raw_parts(PLATFORM.get() as *const u8, 32) };
    crate::tree::set_config(0, data);
    let vars = unsafe { core::slice::from_raw_parts_mut(kseg1(BOOT_VARS_PHYS) as *mut u8, BOOT_VARS_SIZE as usize) };
    let n = crate::env::copy_to(vars);
    let m = kseg1(RESTART_PHYS) as *mut u32;
    let hid = PLATFORM.m()[4];
    for (i, w) in [HANDOFF_MAGIC, LAYER_ENTRY, 0, 0, 0, LAYER_STACK, LAYER_STATUS, 0, hid].iter().enumerate() {
        unsafe { write_volatile(m.add(i), *w) };
    }
    crate::p!("[ip22] platform data at node 0, {} bytes of variables at {:#x}, restart marker at {:#x}\n", n, BOOT_VARS_PHYS, RESTART_PHYS);
}

pub fn put(b: u8) {
    unsafe {
        while rr0() & RR0_TX_EMPTY == 0 {}
        write_volatile((SCC_B + 4) as *mut u8, b);
    }
}

pub fn rx_ready() -> bool {
    rr0() & RR0_RX_READY != 0
}

pub fn get_blocking() -> u8 {
    while !rx_ready() {}
    unsafe { read_volatile((SCC_B + 4) as *const u8) }
}

pub fn cpu_name() -> &'static str {
    match crate::cpu::prid() >> 8 & 0xff {
        0x04 => "R4400",
        0x23 => "R5000",
        _ => "unknown",
    }
}

fn config() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $16", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

// The R4400 model's primary caches: 16 KiB each, 16-byte lines.
const CACHE: u32 = cache_key(16 << 10, 16);
// ... and the secondary cache of the R4400SC model: 1 MiB, 128-byte lines (Config.SB 3).
const SECONDARY: u32 = cache_key(SC_BYTES, 128);
const IO: u32 = INPUT | OUTPUT;

static SCSI_CFG: [u8; 84] = resource_list(
    [
        memory(0x1fbc_4000, 0x400),  // WD33C93A registers
        memory(0x1fb9_0000, 0x2000), // HPC3 SCSI DMA channel 0
        interrupt(0, 1),
    ],
    [0x0002_0001, 0, 20], // version, initiator ID, chip clock in MHz
);
// i8042prt takes the data port first and the command port second.
static KBD_CFG: [u8; 56] = resource_list([port(KBD_DATA, 1), port(KBD_CMD, 1), interrupt(2, 4)], []);
static MOUSE_CFG: [u8; 56] = resource_list([port(KBD_DATA, 1), port(KBD_CMD, 1), interrupt(2, 4)], []);
static SERIAL_CFG: [u8; 80] = resource_list(
    [port(0x1fbd_9830, 8), port(0x1fbd_9838, 8), interrupt(2, 5)],
    [0x0002_0001, 10_000_000], // version, the IOC's default serial clock in Hz
);

/// Display data (design 5.6): version, REX3 base, width, height, bits per pixel, bitplanes, the
/// XMAP9 mode in use (not read), shadow base and size.
#[cfg(feature = "newport")]
static DISPLAY_CFG: [u8; 60] = resource_list([], [1, 0x1f0f_0000, 1280, 1024, 8, 8, 0, SHADOW_PHYS, SHADOW_BYTES]);

pub static TREE: &[Spec] = &[
    node(-1, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP22\0", &[]),
    node(0, PROCESSOR, CPU, 0, 0, "MIPS-R4400\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_ICACHE, 0, CACHE, "\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_DCACHE, 0, CACHE, "\0", &[]),
    node(1, PROCESSOR, FPU, 0, 0, "MIPS-R4400FPC\0", &[]),
    // The loader reads this into the PCR: Config has the line size but not the size.
    node(1, CACHE_CLASS, SECONDARY_CACHE, 0, SECONDARY, "\0", &[]),
    node(0, ADAPTER, SCSI_ADAPTER, 0, 0, "WD33C93\0", &SCSI_CFG),
    node(6, CONTROLLER, DISK_CONTROLLER, IO, 2, "\0", &[]),
    node(7, PERIPHERAL, DISK_PERIPHERAL, IO, 0, "DEVARC-RAMDISK\0", &[]),
    // The IOC's devices sit on a multifunction adapter, where i8042prt looks for them.
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "IP22-Internal Bus\0", &[]),
    node(9, CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "pckbd\0", &KBD_CFG),
    node(10, PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, "PCAT_ENHANCED\0", &[]),
    node(9, CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "pcms\0", &MOUSE_CFG),
    node(12, PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, "PS2 MOUSE\0", &[]),
    node(9, CONTROLLER, SERIAL_CONTROLLER, IO | CONSOLE_IN | CONSOLE_OUT, 0, "scc\0", &SERIAL_CFG),
    #[cfg(feature = "newport")]
    // IoQueryDeviceDescription finds a controller only under the bus adapter, as on the Jazz trace.
    node(9, CONTROLLER, 19, CONSOLE_OUT | OUTPUT, 0, "Newport\0", &DISPLAY_CFG),
];
