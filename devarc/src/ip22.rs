//! Indy (IP24) or Indigo2 (IP22) on iris, little-endian, entered by the stock PROM's hand-off: the PROM runs a small
//! big-endian stub (`chainload/ip22`) that stages this image at physical 0x20000, moves a RAM bank to
//! physical 0 and has the PROM's own byte-order routine restart the CPU little-endian into it. With `chain` it is entered
//! instead from the little-endian PROM rebuild (`ip22/prom`), which stages it at 0x411000 and describes RAM in a saved record. The
//! console is the Z85C30 channel B, polled. Disks are found by probing the WD33C93A behind the HPC3
//! and read through its DMA channel, by the same controller code the NT miniport uses.
//!
//! Byte order follows the Indy chips, which follow the CPU: word registers keep their value, 8-bit
//! IOC devices are read and written as bytes at the lane the model maps to the register.
use core::arch::{asm, global_asm};
use core::mem::MaybeUninit;
use core::ptr::{read_volatile, write_volatile};

use hpc3::dma::{self, Desc};
use hpc3::{Layout as HpcLayout, Regs};
use mmio::Block;
use wd33c93::controller::{Config, Controller, Dir, Irq, Request};
use arcfw::devsvc::{DevServices, RamMap, MAX_DISKS};
use arcfw::disk::Disk;
use arcfw::env::{Env, NvBlock, Store};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::stage::{Exit, Layout, Platform, Time};
use arcfw::status::*;
use arcfw::tree::*;

// Pure settings-block code, shared with the HAL's host tests; each board uses only one of its readers.
#[allow(dead_code)]
#[path = "../../ip22/hal/src/nvram.rs"]
mod nvram;
// The identifiers the tree reports, which the HAL and the OEM CD's manifest also name.
#[allow(dead_code)]
#[path = "../../ip22/hal/src/nodes.rs"]
mod nodes;

// The stub and the PROM hook share these values with the layer.
#[cfg(feature = "ramdisk")]
use chainload::ip22::RAMDISK_PHYS;
use chainload::ip22::{EXPRESS_PAGES, EXPRESS_PHYS, HANDOFF_MAGIC, HANDOFF_PHYS as RESTART_PHYS, LAYER_ENTRY, LAYER_STACK, LAYER_STATUS, SEED_PHYS, SEED_SIZE};
#[cfg(feature = "gr2")]
use chainload::ip22::express_files;

#[cfg(not(feature = "indigo2"))]
const NAME: &str = "Indy (IP24)";
#[cfg(feature = "indigo2")]
const NAME: &str = "Indigo2 (IP22)";
/// Banks 0 and 1 of 128 MiB, base-0 bank first, as the stub's MEMCFG leaves them.
#[cfg(not(feature = "chain"))]
const RAM_BYTES: u32 = 256 << 20;
#[cfg(not(feature = "chain"))]
fn ram_bytes() -> u32 {
    RAM_BYTES
}
/// With the PROM's hand-over the size is the saved record's: the banks the PROM placed from physical 0.
#[cfg(feature = "chain")]
static RAM_TOTAL: Global<u32> = Global::new(0);
#[cfg(feature = "chain")]
fn ram_bytes() -> u32 {
    *RAM_TOTAL.m()
}
/// Count ticks per second, measured against 8254 counter 2 at start ([`measure_count_hz`]); zero until then.
static COUNT_HZ: Global<u32> = Global::new(0);
fn count_hz() -> u32 {
    *COUNT_HZ.m()
}
/// The layer's image, stacks and the pages below stay out of NT's free memory: a restart re-enters
/// the layer, and the HAL reads them.
/// With the Express node, the area where the stub stages the user's console microcode and timing files stays too.
const PERMANENT_PAGES: (u32, u32) = (0x20, if cfg!(feature = "gr2") { (EXPRESS_PHYS >> 12) + EXPRESS_PAGES } else { 0x64 });
/// The display miniport's shadow frame (1280x1024, one byte a pixel), kept out of NT's free memory.
/// `MmMapVideoDisplay` maps in 1 MiB TLB pages and rounds the base down to one, so the shadow
/// starts on a 1 MiB boundary and the 2 MiB pair behind it is reserved.
#[cfg(any(feature = "newport", feature = "gr2"))]
const SHADOW_BYTES: u32 = 1280 * 1024;
#[cfg(any(feature = "newport", feature = "gr2"))]
const SHADOW_RESERVE: u32 = 2 << 20;
#[cfg(not(any(feature = "newport", feature = "gr2")))]
const SHADOW_RESERVE: u32 = 0;
#[cfg(all(feature = "impact-gio", not(feature = "indigo2")))]
compile_error!("an IMPACT board is the Indigo2's: build impact-gio with indigo2");
#[cfg(all(feature = "impact-gio", any(feature = "newport", feature = "gr2")))]
compile_error!("one display board: impact-gio excludes newport and gr2");
// The secondary-cache size the PROM's own probe finds ([`scache`]); the line comes from Config.SB.
#[allow(dead_code)]
#[path = "../../ip22/hal/src/scache.rs"]
mod scache;
// The part's ARC names from PRId and the Count-rate arithmetic.
#[path = "../../ip22/hal/src/cpuid.rs"]
mod cpuid;
static SC_SIZE: Global<u32> = Global::new(0);
/// Config.SC set means no secondary cache.
const SC: u32 = 1 << 17;

/// The secondary cache's bytes, probed on first use with the PROM's loads and Index Load Tag at doubling offsets.
fn sc_bytes() -> u32 {
    let size = SC_SIZE.m();
    if *size == 0 {
        let tag_at = |offset: u32| -> u32 {
            let t: u32;
            unsafe {
                asm!(
                    ".set push", ".set noreorder", ".set noat", ".set mips3",
                    "cache 0x07, 0({a})",
                    "nop", "nop", "nop",
                    "mfc0 {t}, $28",
                    ".set pop",
                    a = in(reg) 0x8000_0000u32 + offset, t = out(reg) t, options(nostack),
                );
            }
            t
        };
        unsafe {
            // fill: every doubling offset becomes a valid line, then index 0 of every cache is cleared
            let mut o = scache::MIN;
            while o < scache::LIMIT {
                read_volatile((0x8000_0000u32 + o) as *const u32);
                o <<= 1;
            }
            asm!(
                ".set push", ".set noreorder", ".set noat", ".set mips3",
                "mtc0 $0, $28", "mtc0 $0, $29",
                "cache 0x08, 0({a})", "cache 0x09, 0({a})", "cache 0x0b, 0({a})",
                ".set pop",
                a = in(reg) 0x8000_0000u32, options(nostack),
            );
        }
        *size = scache::size_from_tags(tag_at);
        // Index Load Tag left a tag in TagLo; the index stores that follow need it zero
        unsafe { asm!("mtc0 $0, $28", "mtc0 $0, $29", options(nomem, nostack)) };
    }
    *size
}
/// The environment's NT block, and the seed text the stub stages from the volume-header disk.
const BOOT_VARS_PHYS: u32 = RESTART_PHYS + 0x1000;
const BOOT_VARS_SIZE: u32 = 0x1000;

const fn kseg1(phys: u32) -> u32 {
    0xa000_0000 | phys
}

fn count() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $9", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

fn prid() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $15", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

/// Write Compare half a Count wrap away, which also clears a pending IP7.
fn park_compare() {
    let v = count() ^ 0x8000_0000;
    unsafe { asm!(".set push", ".set noat", "mtc0 {0}, $11", ".set pop", in(reg) v, options(nomem, nostack)) };
}

// The hand-off enters here with the stack and Status from the block; start the stack over anyway.
global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  lui $29, 0xa006",
    "  lui $9, %hi(__bss_start)",
    "  addiu $9, $9, %lo(__bss_start)",
    "  lui $10, %hi(__bss_end)",
    "  addiu $10, $10, %lo(__bss_end)",
    "1: sltu $11, $9, $10",
    "  beqz $11, 2f",
    "  nop",
    "  sw $zero, 0($9)",
    "  b 1b",
    "  addiu $9, $9, 4",
    "2: j fw_main",
    "  nop",
    // Exceptions land in RAM at the BEV-clear vectors, which `install_vectors` points here. A bus
    // error at `probe_lw` resumes at `probe_fail`: an absent device answers a load with a fault.
    ".text",
    ".globl fw_exc",
    "fw_exc:",
    "  mfc0 $26, $14",
    "  lui $27, %hi(probe_lw)",
    "  addiu $27, $27, %lo(probe_lw)",
    "  bne $26, $27, 6f",
    "  nop",
    "  lui $26, %hi(probe_fail)",
    "  addiu $26, $26, %lo(probe_fail)",
    "  mtc0 $26, $14",
    "  nop", "  nop",
    "  eret",
    "  nop",
    "6: j fw_exception",
    "  lui $29, 0xa005",
    ".globl probe_read",
    "probe_read:",
    "probe_lw:",
    "  lw $2, 0($4)",
    "  jr $31",
    "  move $3, $0",
    "probe_fail:",
    "  li $2, -1",
    "  jr $31",
    "  li $3, 1",
);

unsafe extern "C" {
    /// A 32-bit load that survives a bus error: `(value, 0)`, or `(!0, 1)` when it faulted.
    fn probe_read(addr: u32) -> u64;
}

#[unsafe(no_mangle)]
extern "C" fn fw_main() -> ! {
    boot()
}

#[unsafe(no_mangle)]
extern "C" fn fw_exception() -> ! {
    let (c, e): (u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", ".set pop", out(reg) c, out(reg) e, options(nomem, nostack)) };
    arcfw::p!("\ndevarc: exception cause={:#x} epc={:#x}\n", c, e);
    loop {}
}

const SCC_B: u32 = 0xbfbd_9830; // KSEG1 of 0x1fbd9830: command at +0, data at +4
const KBD_DATA: u32 = 0x1fbd_9840;
const KBD_CMD: u32 = 0x1fbd_9844;

const RR0_RX_READY: u8 = 1;
const RR0_TX_EMPTY: u8 = 4;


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
/// loaders expect them, since the PROM's vectors run big-endian code. Behind the
/// little-endian PROM they are only for the guarded probes: `restore_vectors` gives its own back.
fn install_vectors() {
    unsafe extern "C" {
        fn fw_exc();
    }
    let target = fw_exc as *const () as usize as u32;
    // lui k0, hi; ori k0, k0, lo; jr k0; lui sp, 0xa005 (the exception stack)
    fw::borrow_vectors([0x3c1a_0000 | target >> 16, 0x375a_0000 | target & 0xffff, 0x0340_0008, 0x3c1d_a005]);
}

/// Behind the little-endian PROM its vectors go back before NT's loader runs, as they are when IRIX's kernel starts.
#[cfg(feature = "chain")]
fn restore_vectors() {
    arcfw::p!("{}", if fw::return_vectors() { "vectors: the PROM's words back, BEV on\n" } else { "vectors: the PROM's did not come back\n" });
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
    arcfw::p!("[ip22] RAM at 0 is its own bank, not the alias: {}; RAM at 0x600000: {}\n", separate, loader);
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
            index_all::<0x03>(sc_bytes(), 16 << (cfg >> 22 & 3));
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
            index_all::<0x0b>(sc_bytes(), 16 << (cfg >> 22 & 3));
        }
        // Byte registers at the lane the CPU's endian bit selects: offset +0.
        for off in [0x84u32, 0x8c, 0x94, 0x98] {
            write_volatile((0xbfbd_9800 + off) as *mut u8, 0);
        }
        write_volatile(0xbfb9_1004 as *mut u32, 0); // SCSI channel 0 control: not active
    }
    arcfw::p!("[ip22] entry state: K0 3, I-cache {} KiB/{} B and D-cache {} KiB/{} B tagged clear, TLB cleared, INT3 masked, SCSI DMA stopped\n",
        isz >> 10, iline, dsz >> 10, dline);
    if cfg & SC == 0 {
        arcfw::p!("[ip22] secondary cache {} KiB, {} B lines (probed with Index Load Tag)\n", sc_bytes() >> 10, 16 << (cfg >> 22 & 3));
    }
}

const MC_EEROM: u32 = 0xbfa0_0030;
/// The Indigo2's settings EEPROM, a 93CS56 on the HPC3's miscellaneous register (physical 0x1fbb0008).
#[cfg(feature = "indigo2")]
const HPC3_EEPROM: u32 = 0xbfbb_0008;
/// The Indy's settings block: battery RAM at physical 0x1fbe0100, one byte in each 32-bit word.
#[cfg(not(feature = "indigo2"))]
const BATTERY_RAM: u32 = 0xbfbe_0100;

/// One word of the MC's CPU-config 93C56, read bit by bit (read only).
fn eeprom_word(n: u32) -> u16 {
    eeprom_read(MC_EEROM, n)
}

/// One word of the 93C56-style part behind the control register `reg` (read only).
fn eeprom_read(reg: u32, n: u32) -> u16 {
    const CS: u32 = 1 << 1;
    const SK: u32 = 1 << 2;
    const SO: u32 = 1 << 3;
    let wr = |v: u32| unsafe { write_volatile(reg as *mut u32, v) };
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
        v = v << 1 | (unsafe { read_volatile(reg as *const u32) } >> 4 & 1) as u16;
    }
    wr(0);
    v
}

/// The PROM's settings block, where this machine keeps it: the Indigo2's EEPROM, 128 words, or the Indy's
/// battery RAM, the low byte of each word (as the PROM's checksum reads it).
fn settings_block() -> [u8; nvram::LEN] {
    #[cfg(feature = "indigo2")]
    {
        let mut words = [0u16; nvram::LEN / 2];
        for (n, w) in words.iter_mut().enumerate() {
            *w = eeprom_read(HPC3_EEPROM, n as u32);
        }
        nvram::block_from_words(&words)
    }
    #[cfg(not(feature = "indigo2"))]
    {
        let mut b = [0u8; nvram::LEN];
        for (n, x) in b.iter_mut().enumerate() {
            *x = unsafe { read_volatile((BATTERY_RAM + 4 * n as u32) as *const u32) } as u8;
        }
        b
    }
}

/// Count ticks per second against 8254 counter 2 (1 MHz) over 20 ms of it; `None` when the counter does not advance.
fn measure_count_hz() -> Option<u32> {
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
    let (c0, p0) = (count(), read());
    loop {
        let (c1, p1) = (count(), read());
        let ticks = p0.wrapping_sub(p1) & 0xffff;
        if ticks >= 20_000 {
            return cpuid::rate_hz(c1.wrapping_sub(c0), ticks);
        }
        // half a Count wrap with the counter still: it is not running
        if c1.wrapping_sub(c0) >= 1 << 31 {
            return None;
        }
    }
}

fn config() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $16", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

/// A load at `addr`, `None` if the access takes a bus error.
#[allow(dead_code)]
fn guarded_read(addr: u32) -> Option<u32> {
    let r = unsafe { probe_read(addr) };
    ((r >> 32) as u32 == 0).then_some(r as u32)
}

/// The graphics slot read word by word under the bus-error guard; an empty slot reads 0, which is no board's product word.
#[cfg(feature = "impact-gio")]
struct GioProbe;
#[cfg(feature = "impact-gio")]
impl mmio::Io for GioProbe {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert!(bytes == 4, "the probe reads product words");
        u64::from(guarded_read(kseg1(pa as u32)).unwrap_or(0))
    }
    fn io_write(&mut self, _pa: u64, _bytes: u8, _v: u64) {
        unreachable!("the stage only reads the board; the miniport sets it up")
    }
    fn sync(&mut self) {}
}

/// An IMPACT board in the Indigo2's graphics slot, by the GIO product word the kernel's probe tests, and the byte-lane rule that
/// makes it read so. Reads only: the HAL's text head starts the board.
#[cfg(feature = "impact-gio")]
fn find_impact() -> Option<mgras::display::Config> {
    let base = u64::from(mgras::display::Config::indigo2(0, mmio::Lane::Through).base);
    match mgras::probe_lane_on(&mut GioProbe, mgras::Host::Gio, base) {
        Ok((lane, id)) => {
            arcfw::p!("[ip22] IMPACT in the graphics slot: GIO product word {:#010x}, lane rule {:?}\n", id.raw, lane);
            Some(mgras::display::Config::indigo2(0, lane))
        }
        Err(e) => {
            arcfw::p!("[ip22] no IMPACT board in the graphics slot ({:?})\n", e);
            None
        }
    }
}

/// The board's video timing tables from the user's PROM in flash, which the one-image flash keeps as SGI stored them
/// (big-endian words, so a little-endian byte load takes the other lane).
#[cfg(feature = "impact-gio")]
fn impact_timing() -> Option<[u8; mgras::gio::TIMING_BYTES]> {
    let mut t = [0u8; mgras::gio::TIMING_BYTES];
    for (i, b) in t.iter_mut().enumerate() {
        let at = 0x1fc0_0000 + ((mgras::gio::REVE_TIMING_AT + i as u32) ^ 3);
        *b = unsafe { read_volatile(kseg1(at) as *const u8) };
    }
    let found = mgras::gio::digest(&t);
    if found != mgras::gio::REVE_TIMING_DIGEST {
        arcfw::p!("[ip22] IMPACT timing tables not in the flash (digest {:#010x}): no text console\n", found);
        return None;
    }
    arcfw::p!("[ip22] IMPACT timing tables staged: {} bytes from flash {:#x}\n", t.len(), mgras::gio::REVE_TIMING_AT);
    Some(t)
}

// ---- the SCSI buses: the HPC3's channels and the WD33C93A behind each

/// The Indigo2's HPC3 drives two SCSI buses, the Indy's one.
#[cfg(feature = "indigo2")]
const PORTS: usize = 2;
#[cfg(not(feature = "indigo2"))]
const PORTS: usize = 1;

/// The HPC3 block, first chip, physical 0x1fb80000.
struct HpcWin;
impl Block for HpcWin {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { read_volatile((0xbfb8_0000 + off) as *const u8) }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { write_volatile((0xbfb8_0000 + off) as *mut u8, v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((0xbfb8_0000 + off) as *const u32) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((0xbfb8_0000 + off) as *mut u32, v) }
    }
    fn sync(&mut self) {
        unsafe { asm!("sync", options(nostack)) };
    }
    fn stall_us(&mut self, us: u32) {
        let t0 = count();
        while u64::from(count().wrapping_sub(t0)) < cpuid::ticks_for_us(count_hz(), us) {}
    }
}

#[repr(C, align(16))]
struct Chain([Desc; 40]);
static CHAIN: Global<Chain> = Global::new(Chain([Desc { buf: 0, cnt: 0, next: 0, _pad: 0 }; 40]));
static SCRATCH: Global<[u8; 64]> = Global::new([0; 64]);
static CTL: Global<[MaybeUninit<Controller<HpcWin>>; PORTS]> = Global::new([const { MaybeUninit::uninit() }; PORTS]);

fn phys(p: u32) -> u32 {
    p & 0x1fff_ffff
}

fn ctl(port: usize) -> &'static mut Controller<HpcWin> {
    unsafe { CTL.m()[port].assume_init_mut() }
}

/// One command on `port`'s bus with `len` bytes of data at `pa` (read into memory when `dir` is `In`), polled to its end.
fn scsi(port: usize, target: u8, cdb: &[u8], dir: Dir, pa: u32, len: u32) -> bool {
    let mut c = [0u8; 12];
    c[..cdb.len()].copy_from_slice(cdb);
    let req = Request { target, lun: 0, cdb: c, cdb_len: cdb.len() as u8, dir, len };
    let chain = CHAIN.m();
    let base = phys(chain as *const Chain as u32);
    if dir != Dir::None && dma::build(&mut chain.0, base, core::iter::once((pa, len))).is_err() {
        return false;
    }
    if ctl(port).start(&req, base).is_err() {
        return false;
    }
    let t0 = count();
    let limit = cpuid::ticks_for_us(count_hz(), 4_000_000);
    while u64::from(count().wrapping_sub(t0)) < limit {
        if let Irq::Handled(Some(done)) = ctl(port).interrupt() {
            return done.result.is_ok() && done.scsi_status == 0 && done.transferred == len;
        }
    }
    false
}

/// A disk or CD-ROM found on a SCSI port: (port, target, SCSI type, INQUIRY text, last block, block size).
type Found = (usize, u8, u8, [u8; 28], u32, u32);

struct WdDisk {
    port: usize,
    target: u8,
    ss: u32,
    sectors: u64,
}

/// A transfer is at most this many bytes, through an uncached bounce buffer.
const CHUNK: usize = 32 << 10;

/// The HPC3 writes memory behind the CPU's caches (the Indy's DMA is not coherent) and the caller's
/// buffer is usually KSEG0, whose lines may hold stale data. The disk is read into this KSEG1
/// buffer and copied out, so the caller never sees a stale line.
#[repr(C, align(16))]
struct Bounce([u8; CHUNK]);
static BOUNCE: Global<Bounce> = Global::new(Bounce([0; CHUNK]));

impl Disk for WdDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let (mut lba, mut done) = (lba as u32, 0usize);
        while done < buf.len() {
            let n = (buf.len() - done).min(CHUNK);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x28, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            let bounce = BOUNCE.m();
            if !scsi(self.port, self.target, &cdb, Dir::In, phys(bounce as *const Bounce as u32), n as u32) {
                return Err(EIO);
            }
            buf[done..done + n].copy_from_slice(&bounce.0[..n]);
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let (mut lba, mut done) = (lba as u32, 0usize);
        while done < buf.len() {
            let n = (buf.len() - done).min(CHUNK);
            let blocks = (n as u32 / self.ss) as u16;
            let cdb = [0x2a, 0, (lba >> 24) as u8, (lba >> 16) as u8, (lba >> 8) as u8, lba as u8, 0, (blocks >> 8) as u8, blocks as u8, 0];
            let bounce = BOUNCE.m();
            bounce.0[..n].copy_from_slice(&buf[done..done + n]);
            if !scsi(self.port, self.target, &cdb, Dir::Out, phys(bounce as *const Bounce as u32), n as u32) {
                return Err(EIO);
            }
            lba += u32::from(blocks);
            done += n;
        }
        Ok(())
    }
}

// ---- the platform

struct Ip22 {
    last: u32,
    ticks: u64,
    disks: [Option<WdDisk>; MAX_DISKS],
    ndisks: usize,
}

static PLAT: Global<Ip22> = Global::new(Ip22 { last: 0, ticks: 0, disks: [const { None }; MAX_DISKS], ndisks: 0 });
static NV: Global<Option<NvBlock<'static>>> = Global::new(None);

/// Device registers by KSEG1 word, the only width the DS1386's lanes are known to take (the PROM's `lw` and `sw`).
struct Words;
impl mmio::Io for Words {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        assert_eq!(bytes, 4, "word registers only");
        u64::from(unsafe { read_volatile(kseg1(pa as u32) as *const u32) })
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        assert_eq!(bytes, 4, "word registers only");
        unsafe { write_volatile(kseg1(pa as u32) as *mut u32, v as u32) }
    }
    fn sync(&mut self) {
        unsafe { asm!("sync", options(nostack)) };
    }
}

fn scc_put(b: u8) {
    unsafe {
        while rr0() & RR0_TX_EMPTY == 0 {}
        write_volatile((SCC_B + 4) as *mut u8, b);
    }
}

fn scc_get() -> Option<u8> {
    (rr0() & RR0_RX_READY != 0).then(|| unsafe { read_volatile((SCC_B + 4) as *const u8) })
}

/// CPUCTRL0 WR_ST restarts the CPU and re-reads the CPU-config EEPROM; RAM stays, so the PROM's hook finds the hand-off block and
/// re-enters this image. A little-endian CPU reaches the register at the even word.
fn warm_restart() -> ! {
    unsafe {
        let r = 0xbfa0_0000 as *mut u32;
        write_volatile(r, read_volatile(r) | 1 << 16);
    }
    loop {}
}

/// The Reboot and Restart entries the HAL calls once the stage's state is gone: they touch only the hardware.
extern "C" fn arc_reboot() -> ! {
    warm_restart()
}

extern "C" fn arc_restart() -> ! {
    arcfw::stage::restart_dialog(scc_put, scc_get);
    warm_restart()
}

impl Platform for Ip22 {
    fn put(&mut self, b: u8) {
        scc_put(b)
    }
    fn get(&mut self) -> Option<u8> {
        scc_get()
    }
    fn millis(&mut self) -> u64 {
        let now = count();
        self.ticks += u64::from(now.wrapping_sub(self.last));
        self.last = now;
        cpuid::millis(self.ticks, count_hz())
    }
    fn ndisks(&self) -> usize {
        self.ndisks
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        #[cfg(feature = "ramdisk")]
        {
            let _ = i;
            return crate::ramdisk::disk();
        }
        #[cfg(not(feature = "ramdisk"))]
        self.disks[i].as_mut().expect("a probed disk")
    }
    fn ram_map(&mut self) -> RamMap {
        RamMap { ram_pages: ram_bytes() >> 12, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= u64::from(ram_bytes()))
            .then(|| unsafe { core::slice::from_raw_parts_mut(kseg1(phys) as *mut u8, len as usize) })
    }
    /// Write back the primary D-cache and invalidate the I-cache by index, so what the loaders
    /// stored through KSEG0 is what the kernel runs.
    fn flush_caches(&mut self) {
        flush_caches();
    }
    fn rtc(&mut self) -> Option<Time> {
        let t = ds1386::read_time(&mut Words)?;
        Some(Time { year: t.year, month: u16::from(t.month), day: u16::from(t.day), hour: u16::from(t.hour), minute: u16::from(t.minute), second: u16::from(t.second) })
    }
    fn exit(&mut self, why: Exit) -> ! {
        arcfw::p!("[arc] {:?}\n", why);
        match why {
            Exit::Restart => arc_restart(),
            Exit::Reboot => arc_reboot(),
            _ => {}
        }
        loop {}
    }
}

fn trim(id: &[u8]) -> &str {
    core::str::from_utf8(id).unwrap_or("").trim_end_matches(|c: char| c == ' ' || c == '\0')
}

/// The saved-data record the PROM wrote, read a byte at a time, and the RAM it describes from physical 0.
#[cfg(feature = "chain")]
fn chained_ram() -> Option<u32> {
    let base = 0xa000_0000 | chainload::ip22::RECORD_PHYS;
    static COPY: Global<[u8; chainload::saved::MAX]> = Global::new([0; chainload::saved::MAX]);
    let copy = COPY.m();
    for (i, b) in copy.iter_mut().enumerate() {
        *b = unsafe { read_volatile((base + i as u32) as *const u8) };
    }
    let r = match chainload::saved::Record::parse(copy) {
        Ok(r) if r.board == chainload::saved::Board::Ip22 as u8 => r,
        Ok(r) => {
            arcfw::p!("saved record is for board {}, not an Indy or Indigo2: halted\n", r.board);
            return None;
        }
        Err(e) => {
            arcfw::p!("saved record refused: {:?}\n", e);
            return None;
        }
    };
    // the stage's pointers reach KSEG1 only, so RAM stops where the devices start
    let total = r.ram_from_zero(|k| k == chainload::ip22::MEMORY_FREE).min(chainload::ip22::DEVICES_PHYS);
    arcfw::p!("entered from the PROM: layer {} bytes, RAM {} MiB from its banks\n", r.header.layer_len, total >> 20);
    (total >= 16 << 20).then_some(total as u32)
}

fn boot() -> ! {
    let plat = PLAT.m();
    install_vectors();
    // Before any device access: the MC steers HPC3's byte registers only once LITTLE is set. The flip's
    // WR_ST store clears it and nothing says WR_ST reloads it. The even word is a little-endian CPU's.
    let ctrl = unsafe {
        let r = 0xbfa0_0000 as *mut u32;
        write_volatile(r, mc::with_little(read_volatile(r)));
        read_volatile(r)
    };
    scc_cmd(5, 0x68); // 8 bits, transmitter on
    scc_cmd(3, 0xc1); // 8 bits, receiver on: arcinst's menus read the console
    fw::set_hooks(DevServices::for_platform(PLAT.m()), nv_store());
    #[cfg(feature = "chain")]
    match chained_ram() {
        Some(total) => *RAM_TOTAL.m() = total,
        None => loop {},
    }
    plat.last = count();
    let cfg = config();
    arcfw::p!("\ndevarc: bring-up and diagnostics firmware\n");
    let Some(cpu) = cpuid::names(prid()) else {
        arcfw::p!("PRId {:#x} is not a part this stage names: halted\n", prid());
        loop {}
    };
    arcfw::p!("board {}, CPU {}, RAM {} MiB\n", NAME, cpu.part, ram_bytes() >> 20);
    arcfw::p!("[ip22] Config {:#x} (BE {}), MC CPUCTRL0 {:#x} (LITTLE {})\n", cfg, cfg >> 15 & 1, ctrl, ctrl >> 18 & 1);
    probe_ram();
    entry_state(cfg);
    park_compare();
    let w17 = u32::from(eeprom_word(17));
    arcfw::p!("[ip22] CPU-config EEPROM word 0 {:#06x}, word 17 {:#06x}\n", eeprom_word(0), w17);
    let Some(hz) = measure_count_hz() else {
        arcfw::p!("[ip22] 8254 counter 2 does not advance, so Count cannot be timed: halted\n");
        loop {}
    };
    *COUNT_HZ.m() = hz;
    arcfw::p!("[ip22] Count {} Hz, measured against 8254 counter 2\n", hz);
    let hid = unsafe { read_volatile(kseg1(RESTART_PHYS + 32) as *const u32) };

    // the SCSI buses: descriptors little-endian for this CPU (GIO_MISC is the HPC3's one register), each controller reset, then every target
    let mut regs = Regs::new(HpcWin, HpcLayout::SCSI0);
    hpc3::set_descriptor_endian_little(&mut regs);
    let mut found: [Found; MAX_DISKS] = [(0, 0, 0, [0; 28], 0, 0); MAX_DISKS];
    let mut n = 0;
    let buf = phys(SCRATCH.m().as_ptr() as u32);
    for port in 0..PORTS {
        CTL.m()[port] = MaybeUninit::new(Controller::new(Regs::new(HpcWin, HpcLayout::SCSI[port]), Config::INDY));
        if ctl(port).init().is_err() {
            arcfw::p!("the WD33C93A of port {} did not reset\n", port);
        }
        let targets = if cfg!(feature = "ramdisk") { 0..0 } else { 0..7u8 };
        for target in targets {
            SCRATCH.m()[..36].fill(0xee);
            if !scsi(port, target, &[0x12, 0, 0, 0, 36, 0], Dir::In, buf, 36) {
                continue;
            }
            let typ = SCRATCH.m()[0] & 0x1f;
            let mut id = [0u8; 28];
            id.copy_from_slice(&SCRATCH.m()[8..36]);
            if typ != 0 && typ != 5 {
                continue;
            }
            // a CD answers its first commands with a unit attention
            let mut cap = None;
            for _ in 0..4 {
                if scsi(port, target, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], Dir::In, buf, 8) {
                    let s = &SCRATCH.m();
                    cap = Some((u32::from_be_bytes([s[0], s[1], s[2], s[3]]), u32::from_be_bytes([s[4], s[5], s[6], s[7]])));
                    break;
                }
                scsi(port, target, &[0, 0, 0, 0, 0, 0], Dir::None, 0, 0);
            }
            let (mut last, mut bs) = cap.unwrap_or((0, 512));
            // The PROM leaves a CD-ROM on 512-byte blocks, SGI's setting for IRIX. The ISO reader and NT's loaders want 2048, so
            // select it (SCSI-2 MODE SELECT, one block descriptor) and read the capacity again.
            if typ == 5 && bs != 2048 {
                SCRATCH.m()[..12].copy_from_slice(&[0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 8, 0]);
                if scsi(port, target, &[0x15, 0x10, 0, 0, 12, 0], Dir::Out, buf, 12) && scsi(port, target, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], Dir::In, buf, 8) {
                    let s = &SCRATCH.m();
                    (last, bs) = (u32::from_be_bytes([s[0], s[1], s[2], s[3]]), u32::from_be_bytes([s[4], s[5], s[6], s[7]]));
                }
            }
            found[n] = (port, target, typ, id, last, bs);
            plat.disks[n] = Some(WdDisk { port, target, ss: bs, sectors: u64::from(last) + 1 });
            arcfw::p!("scsi({}) target {}: {} {} MiB, {}-byte blocks\n", port, target, trim(&id), (u64::from(last) + 1) * u64::from(bs) >> 20, bs);
            // The first sector of a disk behind the second port, read through it, shows that port's DMA works before NT starts.
            if port > 0 && typ == 0 && bs == 512 {
                let mut sector = [0u8; 512];
                let read = plat.disks[n].as_mut().expect("just probed").read(0, &mut sector);
                let what = if read.is_err() { "read failed" } else if sector[510..] == [0x55, 0xaa] { "read, MBR signature 55aa" } else { "read, no MBR signature" };
                arcfw::p!("scsi({}) target {}: sector 0 {}\n", port, target, what);
            }
            n += 1;
        }
    }
    #[cfg(feature = "ramdisk")]
    match crate::ramdisk::init(RAMDISK_PHYS, ram_bytes()) {
        Some(d) => {
            arcfw::p!("RAM disk at {:#x}: {} KiB\n", RAMDISK_PHYS, d.len() / 1024);
            // the SCSI id of the bench disk NT's own miniport reads, so the ARC names match the stage's
            found[0] = (0, 2, 0, crate::ramdisk::ID, (d.len() / 512 - 1) as u32, 512);
            n = 1;
        }
        None => arcfw::p!("no RAM disk at {:#x} (no MBR signature)\n", RAMDISK_PHYS),
    }
    plat.ndisks = n;

    let st = fw::stage();
    let shadow_pages = SHADOW_RESERVE >> 12;
    let top = ram_bytes() >> 12;
    let mut fixed = [(0, 0, 0); 8];
    let mut nfixed = 0;
    let mut keep = |region: (u32, u32, u32)| {
        fixed[nfixed] = region;
        nfixed += 1;
    };
    keep((0, 1, EXCEPTION_BLOCK));
    keep((1, 2, SYSTEM_PARAMETER_BLOCK));
    keep((2, PERMANENT_PAGES.0, FIRMWARE_TEMPORARY));
    keep((PERMANENT_PAGES.0, PERMANENT_PAGES.1, FIRMWARE_PERMANENT));
    // the layer itself, staged by the PROM, is firmware NT calls into
    #[cfg(feature = "chain")]
    keep((chainload::ip22::STAGING_PAGES.0, chainload::ip22::STAGING_PAGES.1, FIRMWARE_PERMANENT));
    if shadow_pages != 0 {
        keep((top - shadow_pages, top, FIRMWARE_PERMANENT));
    }
    st.layout = Layout { ram_pages: fw::plat().ram_map().ram_pages, ram_cap_pages: RAM_CAP_PAGES, fixed, nfixed, extra: (0, 0) };
    #[cfg(feature = "ramdisk")]
    if n != 0 {
        crate::ramdisk::reserve(&mut st.layout, RAMDISK_PHYS);
    }
    #[cfg(feature = "impact-gio")]
    let impact = find_impact().map(|c| c.with_shadow(crate::shadow::place(&mut st.layout, &mut shadow_refresh::Reserve::new(ram_bytes()))));
    let mac = nvram::station_address(&settings_block());
    match mac {
        Some(m) => arcfw::p!("[ip22] station address {:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}\n", m[0], m[1], m[2], m[3], m[4], m[5]),
        None => arcfw::p!("[ip22] settings block invalid or no station address: network node without one\n"),
    }
    build_tree(
        st,
        &found[..n],
        [1, 0, cfg, w17, hid, BOOT_VARS_PHYS, BOOT_VARS_SIZE, RESTART_PHYS],
        mac,
        #[cfg(feature = "impact-gio")]
        impact,
    );

    // the environment: the NT block that survives a restart, else the seed the stub staged
    let nv = nv_store();
    if !nv_restore(&mut st.env) {
        let seed = unsafe { core::slice::from_raw_parts(kseg1(SEED_PHYS) as *const u8, SEED_SIZE as usize) };
        let len = seed.iter().position(|&c| c == 0).unwrap_or(seed.len());
        st.env.seed_text(&seed[..len]);
        arcfw::p!("[ip22] environment seeded from the volume-header disk: {} bytes\n", len);
    } else {
        arcfw::p!("[ip22] environment restored from the NT block\n");
    }
    fw::install(1, 0x8000_0180, 0x8000_0000);
    fw::set_exit_entries(arc_restart, arc_reboot);
    if st.derive_boot(fw::plat(), nv) {
        arcfw::p!("boot variables derived from the NT layout on disk\n");
    } else if fw::start_setup(nv, "multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)") {
        arcfw::p!("no NT system on disk: running Setup from the CD\n");
    }
    // NT's AUTOLOAD is the PROM's own flag while its table is valid; the HAL writes it there.
    if let Some(v) = nvram::autoload(&settings_block()) {
        st.env.set(b"AutoLoad", v);
    }
    st.runtime_defaults("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    nv.save(&st.env, b"", b"");
    // the restart marker the PROM hook looks for after a WR_ST
    let m = kseg1(RESTART_PHYS) as *mut u32;
    for (i, w) in [HANDOFF_MAGIC, LAYER_ENTRY, 0, 0, 0, LAYER_STACK, LAYER_STATUS, 0, hid].iter().enumerate() {
        unsafe { write_volatile(m.add(i), *w) };
    }
    arcfw::p!("[ip22] restart marker at {:#x}\n", RESTART_PHYS);
    arcfw::p!("SPB at 0x1000, vector 35 entries at 0x1800, restart block {:#x}\n", fw::stage_restart());
    fw::dump();

    let auto = st.env.get(b"AutoLoad").is_some_and(|v| v.first().is_some_and(|c| c.eq_ignore_ascii_case(&b'y')));
    let Some(path) = st.env.first(b"OSLOADER").filter(|p| p.contains(&b'(')) else {
        arcfw::p!("nothing to boot\n");
        loop {}
    };
    if !auto {
        arcfw::p!("AutoLoad is off: halted\n");
        loop {}
    }
    arcfw::p!("executing {}\n", core::str::from_utf8(path).unwrap_or("?"));
    #[cfg(feature = "chain")]
    restore_vectors();
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}; halted\n", r);
    loop {}
}

/// The NT block in the boot-variable page, as the stage's store.
fn nv_store() -> &'static mut dyn Store {
    if NV.m().is_none() {
        let page = unsafe { core::slice::from_raw_parts_mut(kseg1(BOOT_VARS_PHYS) as *mut u8, BOOT_VARS_SIZE as usize) };
        *NV.m() = Some(NvBlock { page });
    }
    NV.m().as_mut().expect("just made")
}

fn nv_restore(env: &mut Env) -> bool {
    NV.m().as_ref().is_some_and(|b| b.restore(env))
}

const IO: u32 = INPUT | OUTPUT;

/// The configuration tree, from what probing found. `words` are the HAL's platform words: version, board
/// (0 Indy), Config, EEPROM word 17, scsihostid, boot-variable page and size, restart marker (physical). `mac` is the
/// PROM's station address; the network node carries it only when the settings block was valid.
fn build_tree(
    st: &mut arcfw::stage::Stage,
    found: &[Found],
    words: [u32; 8],
    mac: Option<[u8; 6]>,
    #[cfg(feature = "impact-gio")] impact: Option<mgras::display::Config>,
) {
    let t = &mut st.tree;
    let mut cfgbytes = [0u8; 32];
    for (i, w) in words.iter().enumerate() {
        cfgbytes[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    let cfg = config();
    let l1 = cache_key(16 << 10, 16);
    let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP22", &cfgbytes).expect("tree");
    let names = cpuid::names(prid()).expect("boot halts on a part with no name");
    let cpu = t.add(Some(sys), PROCESSOR, CPU, 0, 0, names.cpu, &[]).expect("tree");
    t.add(Some(cpu), CACHE, PRIMARY_ICACHE, 0, l1, "", &[]).expect("tree");
    t.add(Some(cpu), CACHE, PRIMARY_DCACHE, 0, l1, "", &[]).expect("tree");
    t.add(Some(cpu), PROCESSOR, FPU, 0, 0, names.fpu, &[]).expect("tree");
    // The loader reads this into the PCR: Config has the line size but not the size.
    if cfg & SC == 0 {
        t.add(Some(cpu), CACHE, SECONDARY_CACHE, 0, cache_key(sc_bytes(), 16 << (cfg >> 22 & 3)), "", &[]).expect("tree");
    }
    let mut res = [0u8; 96];
    let n = nodes::scsi_resources(&mut res, 0);
    let scsi = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, 0, nodes::SCSI_NODE, &res[..n]).expect("tree");
    // The Indigo2's HPC3 has a second SCSI port (iris's indigo2_ip22 models it), whose adapter node holds the disks found behind it.
    #[cfg(feature = "indigo2")]
    let scsi1 = {
        let n = nodes::scsi_resources(&mut res, 1);
        t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, 1, nodes::SCSI_NODE, &res[..n]).expect("tree")
    };
    #[cfg(not(feature = "indigo2"))]
    let scsi1 = scsi;
    let adapters = [scsi, scsi1];
    for (i, f) in found.iter().enumerate() {
        let (port, target, typ, id, _, _) = *f;
        let scsi = adapters[port];
        let node = if typ == 5 {
            let c = t.add(Some(scsi), CONTROLLER, CDROM_CONTROLLER, READ_ONLY | REMOVABLE | INPUT, u32::from(target), "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, FLOPPY_PERIPHERAL, READ_ONLY | REMOVABLE | INPUT, 0, trim(&id), &[]).expect("tree")
        } else {
            let c = t.add(Some(scsi), CONTROLLER, DISK_CONTROLLER, IO, u32::from(target), "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, DISK_PERIPHERAL, IO, 0, trim(&id), &[]).expect("tree")
        };
        t.set_disk(node, i);
    }
    // The IOC's devices sit on a multifunction adapter, where i8042prt looks for them.
    let bus = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IP22-Internal Bus", &[]).expect("tree");
    // i8042prt takes the data port first and the command port second.
    let mut kbd = [0u8; 56];
    let k = resource_list(&mut kbd, &[(1, [KBD_DATA, 0, 1]), (1, [KBD_CMD, 0, 1]), (2, [2, 4, 0])], &[]);
    let kc = t.add(Some(bus), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "pckbd", &kbd[..k]).expect("tree");
    t.add(Some(kc), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, nodes::KEYBOARD_ID, &[]).expect("tree");
    let pc = t.add(Some(bus), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "pcms", &kbd[..k]).expect("tree");
    t.add(Some(pc), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, nodes::POINTER_ID, &[]).expect("tree");
    // The Seeq's node: the miniport reads the address from its device-specific block, else from the registry.
    let mut net = [0u8; 96];
    let k = nvram::net_resources(&mut net, mac);
    t.add(Some(bus), CONTROLLER, NETWORK_CONTROLLER, IO, 0, "SEEQ8003", &net[..k]).expect("tree");
    // The SCC's channels; the HAL claims their ranges and the debugger's port so stock serial.sys leaves them alone (it stopped
    // the first boot with STOP 0x1E on an unclaimed node). The Indigo2 wires the SCC to the same mappable bit behind local 0 bit 7
    // in its INT2 at 0x1fbd9000 (chips devices/int2, software expectation), so it lists them as the Indy does.
    for n in 0..nodes::SCC_PORTS.len() {
        let mut ser = [0u8; 72];
        let k = nodes::serial_resources(&mut ser, n);
        t.add(Some(bus), CONTROLLER, SERIAL_CONTROLLER, IO, n as u32, nodes::SERIAL_NODE, &ser[..k]).expect("tree");
    }
    // Display data: version, REX3 base, width, height, bits per pixel, bitplanes, the XMAP9 mode in use
    // (not read), shadow base and size, and 1 on an Indigo2. IoQueryDeviceDescription finds a controller only under the bus
    // adapter, as on the Jazz trace.
    #[cfg(feature = "newport")]
    {
        let mut disp = [0u8; 64];
        let d = resource_list(&mut disp, &[], &[1, 0x1f0f_0000, 1280, 1024, 8, 8, 0, ram_bytes() - SHADOW_RESERVE, SHADOW_BYTES, cfg!(feature = "indigo2") as u32]);
        // Setup takes the first display controller and maps its identifier through the OEM CD's [Map.Display]. The miniport and the
        // HAL read this node's data; no stand-in node goes ahead of it.
        for (key, id) in nodes::DISPLAY_NODES.iter().enumerate() {
            t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, key as u32, id, &disp[..d]).expect("tree");
        }
    }
    // The Express board in the graphics slot: its window, the screen the stage expects and where the stub staged the user's
    // console microcode and timing files (absent ones read as zero), for the HAL's text head and gr2.sys, and the shadow frame
    // gr2.sys hands Setup's text mode.
    #[cfg(feature = "gr2")]
    {
        let cfg = gr2::display::Config { base: 0x1f00_0000, size: gr2::display::WINDOW_BYTES, width: 1280, height: 1024 };
        let mut staged = [0u32; 5];
        for (i, w) in staged.iter_mut().enumerate() {
            *w = unsafe { read_volatile((kseg1(EXPRESS_PHYS) as *const u32).add(i)) };
        }
        let f = express_files(staged).map(|(addr, len)| gr2::display::File { addr, len });
        let files = gr2::display::Files { console_hq2: f[0], console_ge7: f[1], timing_60hz: f[2], timing_72hz: f[3] };
        arcfw::p!("[ip22] Express files staged: console {}+{} bytes, timing {}+{} bytes\n", f[0].len, f[1].len, f[2].len, f[3].len);
        let shadow = gr2::display::Shadow { base: ram_bytes() - SHADOW_RESERVE, size: SHADOW_BYTES };
        let mut disp = [0u8; 96];
        let d = resource_list(&mut disp, &[], &cfg.words_with_shadow(&files, &shadow));
        t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, gr2::display::IDENTIFIER, &disp[..d]).expect("tree");
    }
    // The IMPACT board for the HAL's text head and mgras.sys: its window, the mode, the frame the layout kept and, for the
    // HAL, the timing tables it starts the board with.
    #[cfg(feature = "impact-gio")]
    if let Some(c) = impact {
        let mut disp = [0u8; 1024];
        let d = match impact_timing() {
            Some(t) => resource_list(&mut disp, &[], &c.words_timing(&t)),
            None => resource_list(&mut disp, &[], &c.words_shadow()),
        };
        t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, mgras::display::IDENTIFIER, &disp[..d]).expect("tree");
    }
}
