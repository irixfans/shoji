//! The Indy's reset entry. There is no RAM or stack until the memory controller is up, so the bring-up's phases are leaf
//! functions that assembly calls in turn, then the crate's `recomp_reset` runs on a stack.

// shared with our little-endian Indy PROM; its registers are the little-endian view, which `Board` moves for big-endian
#[path = "../../../ip22/prom/src/mcinit.rs"]
mod mcinit;

use core::arch::global_asm;
use core::ptr::{read_volatile, write_volatile};

extern "C" {
    /// Where the reset vector jumps.
    pub fn reset_entry() -> !;
}

const BIG: u32 = cfg!(target_endian = "big") as u32;
const MC: u32 = 0xbfa0_0000 + 4 * BIG;
// byte registers sit in the other lane of their word on a big-endian CPU
const IOC_ID: u32 = 0xbfbd_9858 ^ (3 * BIG);
const SCC_B: u32 = 0xbfbd_9830 ^ (3 * BIG);
const SCC_B_DATA: u32 = 0xbfbd_9834 ^ (3 * BIG);
/// The bank probe's TLB window, and the low RAM window uncached.
const WINDOW: u32 = 0x2000_0000;
const LOW: u32 = 0xa800_0000;

struct Board;

impl Board {
    #[inline(always)]
    fn put(&mut self, b: u8) {
        unsafe {
            while read_volatile(SCC_B as *const u8) & 4 == 0 {}
            write_volatile(SCC_B_DATA as *mut u8, b);
        }
    }

    #[inline(always)]
    fn console_on(&mut self) {
        unsafe {
            write_volatile(SCC_B as *mut u8, 5);
            write_volatile(SCC_B as *mut u8, 0x68);
        }
    }

    #[inline(always)]
    fn tlb_write(&mut self, index: u32, mask: u32, hi: u32, lo0: u32, lo1: u32) {
        unsafe {
            crate::mtc0::<0>(index);
            crate::mtc0::<5>(mask);
            crate::mtc0::<10>(hi);
            crate::mtc0::<2>(lo0);
            crate::mtc0::<3>(lo1);
            crate::nop();
            crate::nop();
            crate::nop();
            crate::tlbwi();
            crate::nop();
            crate::nop();
            crate::nop();
        }
    }
}

impl mcinit::Hw for Board {
    #[inline(always)]
    fn config(&mut self) -> u32 {
        unsafe { crate::mfc0::<16>() }
    }
    #[inline(always)]
    fn sysid(&mut self) -> u8 {
        unsafe { read_volatile(IOC_ID as *const u8) }
    }
    #[inline(always)]
    fn mc_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((MC + off) as *const u32) }
    }
    #[inline(always)]
    fn mc_write(&mut self, off: u32, v: u32) {
        // the sequence asks for a little-endian MC, which a big-endian CPU must not have
        let v = if BIG == 1 && off == mcinit::reg::CPUCTRL0 { v & !mcinit::LITTLE } else { v };
        unsafe { write_volatile((MC + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn hpc3_load(&mut self) {
        unsafe { read_volatile(0xbfbb_0000 as *const u32) };
    }
    #[inline(always)]
    fn map_window(&mut self, entries: u32) {
        // uncached, dirty, valid, global; 16 MiB pages, two to an entry
        let mut i = 0;
        while i < entries {
            let hi = WINDOW + i * 0x200_0000;
            let lo0 = (hi >> 6) | 0x17;
            self.tlb_write(i, 0x01ff_e000, hi, lo0, lo0 + 0x4_0000);
            i += 1;
        }
    }
    #[inline(always)]
    fn unmap_window(&mut self, entries: u32) {
        let mut i = 0;
        while i < entries {
            self.tlb_write(i, 0, 0x8000_0000 + i * 0x2000, 0, 0);
            i += 1;
        }
    }
    #[inline(always)]
    fn win_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((WINDOW + off) as *const u32) }
    }
    #[inline(always)]
    fn win_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((WINDOW + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn low_read(&mut self, off: u32) -> u32 {
        unsafe { read_volatile((LOW + off) as *const u32) }
    }
    #[inline(always)]
    fn low_write(&mut self, off: u32, v: u32) {
        unsafe { write_volatile((LOW + off) as *mut u32, v) }
    }
    #[inline(always)]
    fn tag_caches(&mut self) {
        // Index Store Tag of zero tags: the primaries and the secondary at one address, then the secondary at each doubling
        unsafe {
            crate::mtc0::<28>(0);
            crate::mtc0::<29>(0);
            crate::nop();
            crate::nop();
            crate::nop();
            crate::cache::<0x09>(0x8802_0000);
            crate::cache::<0x08>(0x8802_0000);
            crate::cache::<0x0b>(0x8802_0000);
            let mut o = 0x4_0000;
            while o <= 0x40_0000 {
                crate::cache::<0x0b>(0x8800_0000 + o);
                o <<= 1;
            }
        }
    }
    #[inline(always)]
    fn say(&mut self, text: &str) {
        self.console_on();
        for b in text.bytes() {
            self.put(b);
        }
    }
    #[inline(always)]
    fn say_hex(&mut self, v: u32) {
        self.console_on();
        let mut i = 8;
        while i > 0 {
            i -= 1;
            let n = (v >> (4 * i) & 0xf) as u8;
            self.put(if n < 10 { b'0' + n } else { b'a' + n - 10 });
        }
    }
}

/// Two words as o32 returns a doubleword: `first` in `$2`, `second` in `$3`.
#[inline(always)]
fn pair(first: u32, second: u32) -> u64 {
    let (high, low) = if BIG == 1 { (first, second) } else { (second, first) };
    u64::from(high) << 32 | u64::from(low)
}

#[no_mangle]
extern "C" fn recomp_mc_init() {
    mcinit::init(&mut Board)
}
#[no_mangle]
extern "C" fn recomp_mc_start() -> u32 {
    mcinit::start(&mut Board)
}
#[no_mangle]
extern "C" fn recomp_mc_lane(bank: u32, rev: u32) -> u32 {
    mcinit::lane_test(&mut Board, bank, rev)
}
/// The wrap distance, and the lane flags a partial wrap found.
#[no_mangle]
extern "C" fn recomp_mc_wrap(rev: u32) -> u64 {
    let (dist, flags) = mcinit::wrap(&mut Board, rev);
    pair(dist, flags)
}
#[no_mangle]
extern "C" fn recomp_mc_sub_bank(bank: u32, rev: u32, dist: u32) -> u32 {
    mcinit::sub_bank(&mut Board, bank, rev, dist)
}
#[no_mangle]
extern "C" fn recomp_mc_data_fill(fill: u32, mid: u32) {
    mcinit::data_fill(&mut Board, fill, mid)
}
#[no_mangle]
extern "C" fn recomp_mc_data_word(group: u32, word: u32, fill: u32, mid: u32) -> u32 {
    mcinit::data_word(&mut Board, group, word, fill, mid)
}
#[no_mangle]
extern "C" fn recomp_mc_bank_done(bank: u32, passed: u32) {
    mcinit::bank_done(&mut Board, bank, passed)
}
#[no_mangle]
extern "C" fn recomp_mc_place_start(rev: u32) -> u32 {
    mcinit::place_start(rev)
}
#[no_mangle]
extern "C" fn recomp_mc_place_bank(bank: u32, count: u32, rev: u32, next: u32) -> u32 {
    mcinit::place_bank(&mut Board, bank, count, rev, next)
}
/// The bytes in the low window and in the high one.
#[no_mangle]
extern "C" fn recomp_mc_place_totals(rev: u32, next: u32) -> u64 {
    let (low, high) = mcinit::place_totals(rev, next);
    pair(low, high)
}
#[no_mangle]
extern "C" fn recomp_mc_check(rev: u32, low: u32, high: u32, lanes: u32) -> u32 {
    mcinit::check(&mut Board, rev, low, high, lanes)
}
#[no_mangle]
extern "C" fn recomp_mc_address_test(low: u32) -> u32 {
    mcinit::address_test(&mut Board, low)
}
#[no_mangle]
extern "C" fn recomp_mc_clear(low: u32, high: u32) -> u32 {
    mcinit::clear(&mut Board, low, high)
}
#[no_mangle]
extern "C" fn recomp_mc_finish(rev: u32) {
    mcinit::finish(&mut Board, rev)
}

// the phases in the sequence's order, state in the saved registers; a failed DMA clear restarts the probe
global_asm!(
    ".pushsection .text.reset_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl reset_entry",
    "reset_entry:",
    "lui $8, 0x3041",
    "mtc0 $8, $12",
    "mtc0 $0, $13",
    "mtc0 $0, $5",
    "mtc0 $0, $18",
    "mtc0 $0, $19",
    "li $8, 2",
    "mtc0 $8, $16",
    "nop",
    "nop",
    "nop",
    "jal recomp_mc_init",
    "nop",
    "1:",
    "jal recomp_mc_start",
    "nop",
    "move $16, $2",
    "move $17, $0",
    "move $20, $0",
    "2:",
    "move $4, $20",
    "jal recomp_mc_lane",
    "move $5, $16",
    "bnez $2, 8f",
    "move $30, $2",
    "jal recomp_mc_wrap",
    "move $4, $16",
    "move $30, $3",
    "move $4, $20",
    "move $5, $16",
    "jal recomp_mc_sub_bank",
    "move $6, $2",
    "move $21, $2",
    "srl $22, $21, 1",
    "move $23, $0",
    "3:",
    "move $4, $23",
    "jal recomp_mc_data_fill",
    "move $5, $22",
    "move $18, $22",
    "4:",
    "li $19, 4",
    "5:",
    "addiu $19, $19, -1",
    "move $4, $18",
    "move $5, $19",
    "move $6, $23",
    "jal recomp_mc_data_word",
    "move $7, $22",
    "bnez $2, 6f",
    "nop",
    "bnez $19, 5b",
    "nop",
    "beqz $18, 11f",
    "nop",
    "b 4b",
    "move $18, $0",
    "11:",
    "bnez $23, 12f",
    "nop",
    "b 3b",
    "nor $23, $0, $0",
    "12:",
    "b 7f",
    "li $5, 1",
    "6:",
    "move $5, $0",
    "7:",
    "jal recomp_mc_bank_done",
    "move $4, $20",
    "8:",
    "srl $2, $30, 12",
    "sll $3, $20, 2",
    "sllv $2, $2, $3",
    "or $17, $17, $2",
    "addiu $20, $20, 1",
    "sltiu $2, $20, 4",
    "bnez $2, 2b",
    "nop",
    "jal recomp_mc_place_start",
    "move $4, $16",
    "move $22, $2",
    "li $21, 32",
    "9:",
    "move $20, $0",
    "10:",
    "move $4, $20",
    "move $5, $21",
    "move $6, $16",
    "jal recomp_mc_place_bank",
    "move $7, $22",
    "move $22, $2",
    "addiu $20, $20, 1",
    "sltiu $2, $20, 4",
    "bnez $2, 10b",
    "nop",
    "srl $21, $21, 1",
    "bnez $21, 9b",
    "nop",
    "move $4, $16",
    "jal recomp_mc_place_totals",
    "move $5, $22",
    "move $18, $2",
    "move $19, $3",
    "move $4, $16",
    "move $5, $18",
    "move $6, $19",
    "jal recomp_mc_check",
    "move $7, $17",
    "bnez $2, 13f",
    "nop",
    "jal recomp_mc_address_test",
    "move $4, $18",
    "bnez $2, 13f",
    "nop",
    "move $4, $18",
    "jal recomp_mc_clear",
    "move $5, $19",
    "bnez $2, 1b",
    "nop",
    "jal recomp_mc_finish",
    "move $4, $16",
    // uncached, where SGI's main routine has its stack
    "lui $29, 0xa87f",
    "jal recomp_reset",
    "ori $29, $29, 0xefd0",
    "13:",
    "b 13b",
    "nop",
    ".set pop",
    ".popsection",
);
