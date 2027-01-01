//! The Octane's reset entry, and the memory bring-up it runs with no stack.
//! docs/research/specs/spec-fw-recomp-reset-ip30.md

#[path = "heartinit.rs"]
mod heartinit;

use core::arch::global_asm;
use core::ptr::{read_volatile, write_volatile};

extern "C" {
    /// Where the reset vector jumps.
    pub fn reset_entry() -> !;
}

/// Uncached physical addresses.
const PHYS: u64 = 0x9000_0000_0000_0000;
const HEART: u64 = PHYS + 0x0ff0_0000;
const MODE: u64 = HEART;
const STATUS: u64 = HEART + 0x80;
const ISR: u64 = HEART + 0x1_0030;
const PRID: u64 = HEART + 0x5_0000;
const SDRAM_MODE: u64 = HEART + 8;
const MEM_REF: u64 = HEART + 0x10;
const BANKS: u64 = HEART + 0x20;
/// HEART's widget block.
const WIDGET: u64 = PHYS + 0x1800_0000;
const BRIDGE: u64 = PHYS + 0x1f00_0000;
const IOC3: u64 = PHYS + 0x1f60_0000;
/// Where a probed bank decodes, and the PROM's megabyte of RAM.
const PROBE_BASE: u64 = PHYS + 0xa000_0000;
const PROM_RAM: core::ops::Range<u64> = PHYS + 0x20f0_0000..PHYS + 0x2100_0000;

const FORCE_WRITE: u64 = 1 << 21;

#[inline(always)]
unsafe fn put<T>(addr: u64, v: T) {
    write_volatile(addr as *mut T, v)
}
#[inline(always)]
unsafe fn get<T>(addr: u64) -> T {
    read_volatile(addr as *const T)
}

struct Heart;

impl heartinit::Hw for Heart {
    #[inline(always)]
    fn bank(&mut self, n: u32) -> u32 {
        unsafe { get(BANKS + 4 * u64::from(n)) }
    }
    #[inline(always)]
    fn set_bank(&mut self, n: u32, word: u32) {
        unsafe {
            put(BANKS + 4 * u64::from(n), word);
            // lands the store
            get::<u64>(WIDGET);
        }
    }
    #[inline(always)]
    fn revision(&mut self) -> u32 {
        unsafe { get::<u32>(WIDGET + 4) >> 28 }
    }
    #[inline(always)]
    fn load(&mut self, offset: u64) -> u64 {
        unsafe { get(PROBE_BASE + offset) }
    }
    #[inline(always)]
    fn store(&mut self, offset: u64, value: u64) {
        unsafe { put(PROBE_BASE + offset, value) }
    }
}

// The steps the reset entry calls in turn: none may touch a stack, which hand_ip30 checks at every opt level.

/// This processor's number.
#[no_mangle]
unsafe extern "C" fn recomp_heart_processor() -> u64 {
    get(PRID)
}

/// The first processor present disables the others and returns true; a later one waits until it is let go.
#[no_mangle]
unsafe extern "C" fn recomp_heart_first(id: u64) -> bool {
    let present = get::<u64>(STATUS) & 0xf0;
    let this = 1u64 << (4 + id);
    if present & (this - 1) == 0 {
        put(MODE, get::<u64>(MODE) | (present ^ this) << 56);
        return true;
    }
    while get::<u64>(ISR) & 1 << (46 + id) == 0 {}
    false
}

/// Holds the DIMMs' DQM line high.
#[no_mangle]
unsafe extern "C" fn recomp_heart_dqm() {
    // the Bridge's window to the IOC3, whose general-purpose pins hold the DIMMs' DQM line
    put(BRIDGE + 0x214, 0x1004u32);
    put(BRIDGE + 0x2_2004, get::<u32>(BRIDGE + 0x2_2004) | 2);
    put(BRIDGE + 0x2_2010, 0x40_0000u32);
    put(IOC3 + 0x50, 1u32);
    put(IOC3 + 0x34, 0x10u32);
    put(IOC3 + 0x50, 1u32);
}

/// Loads the SDRAM's mode register, then releases DQM.
#[no_mangle]
unsafe extern "C" fn recomp_heart_sdram() {
    let mut n = 8u64;
    while n > 0 {
        n -= 1;
        put(SDRAM_MODE, n << 16 | 0x21);
        crate::nop();
        crate::nop();
        crate::nop();
        crate::nop();
        crate::nop();
        crate::nop();
        crate::nop();
    }
    put(IOC3 + 0x50, 0u32);
}

/// Sets refresh going and turns every bank off; returns HEART's revision.
#[no_mangle]
unsafe extern "C" fn recomp_heart_start() -> u32 {
    put(MEM_REF, 0x8_4000u64);
    // off the cached PROM; forced writes while probing, refresh and error checks on
    put(MODE, get::<u64>(MODE) & !(1 << 17) | FORCE_WRITE | 1 << 11 | 1 << 4);
    put(BANKS, 0u64);
    put(BANKS + 8, 0u64);
    heartinit::Hw::revision(&mut Heart)
}

#[no_mangle]
extern "C" fn recomp_heart_present(n: u32) -> bool {
    heartinit::present(&mut Heart, n)
}
#[no_mangle]
extern "C" fn recomp_heart_geometry(addr: u64, revision: u32) -> usize {
    heartinit::geometry(&mut Heart, addr, revision)
}
#[no_mangle]
extern "C" fn recomp_heart_word(n: u32, first: usize, second: usize, revision: u32) -> u32 {
    heartinit::word(&mut Heart, n, first, second, revision)
}
#[no_mangle]
extern "C" fn recomp_heart_walk(addr: u64) -> bool {
    heartinit::walk(&mut Heart, addr)
}
#[no_mangle]
extern "C" fn recomp_heart_park(n: u32, word: u32) {
    heartinit::park(&mut Heart, n, word)
}
#[no_mangle]
extern "C" fn recomp_heart_place() -> u32 {
    heartinit::place(&mut Heart)
}

/// Clears the PROM's megabyte of RAM and ends the probing writes.
#[no_mangle]
unsafe extern "C" fn recomp_heart_finish() {
    let mut addr = PROM_RAM.start;
    while addr < PROM_RAM.end {
        put(addr, 0u64);
        addr += 8;
    }
    put(MODE, get::<u64>(MODE) & !FORCE_WRITE);
}

// The first processor present brings up the memory. A later one waits in recomp_heart_first and goes on with no size.
global_asm!(
    ".pushsection .text.reset_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl reset_entry",
    "reset_entry:",
    // 64-bit addressing and the FPU, then kseg0 uncached until the start-up sets the caches up
    "lui $8, 0x3441",
    "ori $8, $8, 0x80",
    "mtc0 $8, $12",
    "ctc1 $0, $31",
    "mtc0 $0, $19",
    "mtc0 $0, $18",
    "mtc0 $0, $13",
    "li $8, 2",
    "mtc0 $8, $16",
    "jal recomp_heart_processor",
    "nop",
    "move $16, $2",
    "jal recomp_heart_first",
    "move $4, $16",
    "beqz $2, 3f",
    "move $4, $0",
    "jal recomp_heart_dqm",
    "nop",
    "jal recomp_heart_sdram",
    "nop",
    "jal recomp_heart_start",
    "nop",
    // $17 the revision, $18 the bank, $19 and $20 its DIMMs' geometry, $21 its word
    "move $17, $2",
    "move $18, $0",
    "6:",
    "jal recomp_heart_present",
    "move $4, $18",
    "beqz $2, 7f",
    "move $21, $0",
    "move $4, $0",
    "jal recomp_heart_geometry",
    "move $5, $17",
    "move $19, $2",
    "li $4, 8",
    "jal recomp_heart_geometry",
    "move $5, $17",
    "move $20, $2",
    "move $4, $18",
    "move $5, $19",
    "move $6, $20",
    "jal recomp_heart_word",
    "move $7, $17",
    "move $21, $2",
    "jal recomp_heart_walk",
    "move $4, $0",
    "beqz $2, 7f",
    "li $4, 8",
    "jal recomp_heart_walk",
    "nop",
    "bnez $2, 8f",
    "nop",
    "7:",
    "move $21, $0",
    "8:",
    "move $4, $18",
    "jal recomp_heart_park",
    "move $5, $21",
    "addiu $18, $18, 1",
    "li $8, 4",
    "bne $18, $8, 6b",
    "nop",
    "jal recomp_heart_place",
    "nop",
    // no good bank: nothing can run
    "9:",
    "beqz $2, 9b",
    "nop",
    "jal recomp_heart_finish",
    "move $17, $2",
    "b 3f",
    "move $4, $17",
    "3:",
    // uncached, 32 KB a processor below the top of the PROM's megabyte
    "dli $29, 0x9000000020fff000",
    "dsll $8, $16, 15",
    "jal recomp_reset",
    "dsubu $29, $29, $8",
    "5:",
    "b 5b",
    "nop",
    ".set pop",
    ".popsection",
);
