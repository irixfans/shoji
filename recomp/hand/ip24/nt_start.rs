//! Offers autoboot (Start System and the power-on countdown) to the NT ARC layer (devarc `ip22chain`) held in a flash
//! slot. Little-endian only.

use core::ptr::{read_volatile, write_volatile};
use recomp_rt::nt_ip24::handover::{self as handover, Board};

const FLASH: u32 = 0xbfc0_0000;
const FLASH_BYTES: u32 = 0x8_0000;
const KSEG1: u32 = 0xa000_0000;
/// MC MEMCFG0 and MEMCFG1 at a little-endian CPU's addresses.
const MEMCFG: [u32; 2] = [0xbfa0_00c0, 0xbfa0_00c8];
/// Where SGI's PROM places the first bank; the layer and NT want it at 0.
const BANKS_AT: u32 = 0x0800_0000;
/// The system parameter block's firmware vector, and ARCS FlushAllCaches in it.
const VECTOR: u32 = 0xa000_1020;
const FLUSH: u32 = 34;
const SCC_B: u32 = 0xbfbd_9830;
/// What the layer reads at entry (as `ip22/prom/src/le.rs` leaves them): its restart marker, seed and Express descriptor.
const MARKER: (u32, u32) = (0x6_0000, 0x1e11_f00d);
const ZEROED: [(u32, u32); 3] = [(0x6_0004, 0x20), (0x6_2000, 0x1c00), (0x6_4000, 0x14)];

fn flash_byte(off: u32) -> u8 {
    unsafe { read_volatile((FLASH + off) as *const u8) }
}

fn memcfg() -> [u32; 2] {
    MEMCFG.map(|r| unsafe { read_volatile(r as *const u32) })
}

/// Where physical address `phys` of the layer's map is while the banks are still where SGI's PROM put them.
fn staged(phys: u32) -> u32 {
    KSEG1 + BANKS_AT + phys
}

unsafe fn ram(phys: u32, len: usize) -> &'static mut [u8] {
    core::slice::from_raw_parts_mut(staged(phys) as *mut u8, len)
}

/// A MEMCFG half with its bank's base `BANKS_AT` down; an invalid bank as it is.
fn moved(half: u32) -> u32 {
    if half & 0x2000 != 0 { half - (BANKS_AT >> 22) } else { half }
}

struct Indy {
    table: u32,
}

impl Board for Indy {
    /// Nothing of this PROM runs once the layer has the machine.
    const PROM_PAGES: (u32, u32) = (0, 0);
    const BOARD: u8 = handover::chainload_board();
    fn say(&mut self, text: &'static [u8]) {
        for &b in text.iter().take_while(|&&b| b != 0) {
            unsafe {
                while read_volatile(SCC_B as *const u8) & 4 == 0 {}
                write_volatile((SCC_B + 4) as *mut u8, b);
            }
        }
    }
    fn load_record_page(&mut self, rec: &mut [u8]) -> bool {
        handover::slot_page(&mut flash_byte, self.table, rec)
    }
    fn load_layer(&mut self, len: u32) -> &[u8] {
        let dst = unsafe { ram(handover::LAYER_PHYS, len as usize) };
        if handover::slot_layer(&mut flash_byte, self.table, dst) { dst } else { &[] }
    }
    fn record_ram(&mut self) -> &mut [u8] {
        unsafe { ram(handover::RECORD_PHYS, handover::RECORD_MAX) }
    }
    fn regs(&mut self, _out: &mut dyn FnMut(u64, u64)) {}
    /// The banks as they will be once moved; none when one lies below where SGI's PROM starts them.
    fn ranges(&mut self, out: &mut dyn FnMut(u32, u32)) {
        let [a, b] = memcfg();
        let words = [(a >> 16) as u16, a as u16, (b >> 16) as u16, b as u16];
        let shift = BANKS_AT >> 12;
        let mut low = false;
        handover::banks(words, |first, _| low |= first < shift);
        if !low {
            handover::banks(words, |first, pages| out(first - shift, pages));
        }
    }
    fn enter(&mut self, entry: u32, arg: u32) {
        unsafe {
            // SGI's dirty lines would be written back to addresses that are gone after the move
            let flush = read_volatile((read_volatile(VECTOR as *const u32) + 4 * FLUSH) as *const u32);
            core::mem::transmute::<usize, extern "C" fn()>(flush as usize)();
            write_volatile(staged(MARKER.0) as *mut u32, MARKER.1);
            for (start, len) in ZEROED {
                for off in (0..len).step_by(4) {
                    write_volatile(staged(start + off) as *mut u32, 0);
                }
            }
            let [a, b] = memcfg().map(|w| moved(w >> 16) << 16 | moved(w & 0xffff));
            recomp_rt::nt_ip24::move_banks_and_jump(a, b, entry, arg)
        }
    }
}

/// The first slot table in the flash, wherever the packer put it.
fn slot() -> Option<u32> {
    (0..FLASH_BYTES).step_by(0x100).find(|&off| handover::Slot::new().read(&mut flash_byte, off))
}

/// Enters the layer if the image carries one. It returns when there is none or the hand-over is refused.
pub unsafe fn run() {
    let Some(table) = slot() else { return };
    handover::hand_over(
        &mut Indy { table },
        b"nt_start: no layer in the slot; staying with the PROM.\r\n",
        b"nt_start: the layer does not match its record; staying with the PROM.\r\n",
        b"nt_start: no RAM where SGI's PROM puts it; staying with the PROM.\r\n",
        b"nt_start: the record does not fit; staying with the PROM.\r\n",
    );
}
