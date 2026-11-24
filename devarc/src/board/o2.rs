//! O2 (IP32) on QEMU's o2 machine with the little-endian CPU option. Console
//! is MACE UART A; RAM sits at physical 0.
use crate::cpu::{ld64, sd64};

// CRIME and MACE keep big-endian order in their 64-bit registers (address invariance), so a
// little-endian CPU swaps the value; RAM is not swapped.
unsafe fn reg_sd(addr: u32, v: u64) { sd64(addr, v.swap_bytes()) }
unsafe fn reg_ld(addr: u32) -> u64 { ld64(addr).swap_bytes() }
use crate::tree::*;
use core::ptr::{read_volatile, write_volatile};

pub const NAME: &str = "O2 (IP32)";
pub const RAM_BYTES: u32 = 128 << 20;
/// QEMU's loader device puts the disk image here.
pub const RAMDISK_PHYS: u32 = 0x00df_c000;
/// CP0 Count runs at half the 195 MHz CPU clock in the model.
pub const COUNT_HZ: u32 = 97_500_000;
/// ARC name of the RAM disk, whose partitions follow.
pub const BOOT_DEV: &str = "multi(0)disk(0)rdisk(0)";
/// Firmware pages that outlive the boot (none on this board).
pub const PERMANENT_PAGES: (u32, u32) = (0, 0);
/// With a display: the top 4 MiB of RAM holds the shadow frame, the tiles and the tile list.
#[cfg(feature = "gbe")]
pub const SHADOW_RESERVE: u32 = 4 << 20;
#[cfg(not(feature = "gbe"))]
pub const SHADOW_RESERVE: u32 = 0;

/// Called once the tree and the environment exist.
pub fn ready() {
    #[cfg(feature = "gbe")]
    gbe::start();
}

/// ARC FlushAllCaches: nothing to write back, no cache is initialised here.
pub fn flush_caches() {}

const MACE_RING_BASE: u32 = 0xbf31_0000; // bit 0 holds the ISA bus, and the UARTs, in reset
const UART: u32 = 0xbf39_0000; // registers 256 bytes apart
const CRIME_ID: u32 = 0xb400_0000;
/// Bank 0 to 7 controls, eight bytes apart.
const CRIME_BANKS: u32 = 0xb400_0208;
const BANK_128M: u64 = 0x100;

/// The PROM's final programming for eight 128 MiB banks: bank n takes the 64 Mbit geometry and
/// selector 4n, so bank n decodes at n * 128 MiB. Until a control is written the model answers only
/// 32 MiB at 0, so this runs before anything else uses RAM.
fn program_banks() {
    for n in 0..8u32 {
        unsafe { reg_sd(CRIME_BANKS + 8 * n, BANK_128M | u64::from(4 * n)) }
    }
}

/// The controls read back as written, and RAM answers at the ends of banks 0 and 1. Banks 2 and up
/// sit above 256 MiB, where CRIME and MACE take the low addresses; only the window at 0x40000000
/// reaches them.
pub fn memory_ok() -> bool {
    const PATTERN: u64 = 0x0123_4567_89ab_cdef;
    unsafe {
        (0..8u32).all(|n| reg_ld(CRIME_BANKS + 8 * n) == BANK_128M | u64::from(4 * n))
            && [0xa000_0000u32, 0xa7ff_fff8, 0xa800_0000, 0xafff_fff8].into_iter().all(|a| {
                sd64(a, PATTERN ^ u64::from(a));
                ld64(a) == PATTERN ^ u64::from(a)
            })
    }
}

pub fn init() {
    program_banks();
    unsafe {
        reg_sd(MACE_RING_BASE, 0);
        write_volatile((UART + 3 * 0x100) as *mut u8, 0x03); // 8N1
    }
}

pub fn put(b: u8) {
    unsafe {
        while read_volatile((UART + 5 * 0x100) as *const u8) & 0x20 == 0 {}
        write_volatile(UART as *mut u8, b);
    }
}

pub fn rx_ready() -> bool {
    unsafe { read_volatile((UART + 5 * 0x100) as *const u8) & 1 != 0 }
}

pub fn get_blocking() -> u8 {
    while !rx_ready() {}
    unsafe { read_volatile(UART as *const u8) }
}

pub fn cpu_name() -> &'static str {
    match crate::cpu::prid() >> 8 & 0xff {
        0x09 => "R10000",
        0x23 => "R5000",
        _ => "unknown",
    }
}

pub fn crime_id() -> u64 {
    unsafe { reg_ld(CRIME_ID) }
}

/// The O2's GBE display, brought up as SGI's PROM does: the same registers in the same order with the
/// values its timing table and formulas give for the 1024x768 60 Hz entry (read in the shipped 4.18
/// `firmware` segment, reproduced in `windo2/prom/firmware/src/gbe_display.rs`, whose names this follows).
/// Differences, none from the QEMU model: the pixel clock is 20 MHz, the tiles and list sit at the top of
/// RAM where this loader keeps them, the monitor and flat-panel probes are skipped (the panel constants
/// are the PROM's for no panel) and no delay is taken (the PLL lock time).
#[cfg(feature = "gbe")]
mod gbe {
    use super::RAM_BYTES;
    use core::ptr::{read_volatile, write_volatile};

    const REGS: u32 = 0xb600_0000;
    pub const W: u32 = 1024;
    pub const H: u32 = 768;
    /// The reserve is 1 MiB aligned in three parts: shadow, tiles, list.
    pub const SHADOW_PHYS: u32 = RAM_BYTES - super::SHADOW_RESERVE;
    pub const SHADOW_BYTES: u32 = W * H;
    const TILES_PHYS: u32 = SHADOW_PHYS + (1 << 20);
    pub const LIST_PHYS: u32 = SHADOW_PHYS + (2 << 20);
    const TILES_ACROSS: u32 = (W + 0x1ff) >> 9;
    const TILE_ROWS: u32 = (H + 0x7f) >> 7;

    // Register offsets, PROM names (`gbe_display_regs.rs`).
    const CTRLSTAT: u32 = 0;
    const DOTCLOCK: u32 = 4;
    const VT_XY: u32 = 0x10000;
    const VT_XYMAX: u32 = 0x10004;
    const VT_VSYNC: u32 = 0x10008;
    const VT_HSYNC: u32 = 0x1000c;
    const VT_VBLANK: u32 = 0x10010;
    const VT_HBLANK: u32 = 0x10014;
    const FP_HDRV: u32 = 0x10028;
    const FP_VDRV: u32 = 0x1002c;
    const FP_DE: u32 = 0x10030;
    const VT_HPIX_EN: u32 = 0x10034;
    const VT_VPIX_EN: u32 = 0x10038;
    const VT_HCMAP: u32 = 0x1003c;
    const VT_VCMAP: u32 = 0x10040;
    const DID_START_XY: u32 = 0x10044;
    const CRS_START_XY: u32 = 0x10048;
    const VC_START_XY: u32 = 0x1004c;
    const OVR_WIDTH_TILE: u32 = 0x20000;
    const FRM_SIZE_TILE: u32 = 0x30000;
    const FRM_SIZE_PIXEL: u32 = 0x30004;
    const FRM_INHWCTRL: u32 = 0x30008;
    const FRM_CONTROL: u32 = 0x3000c;
    const DID_CONTROL: u32 = 0x40004;
    const MODE_REGS: u32 = 0x48000;
    const CMAP: u32 = 0x50000;
    const GMAP: u32 = 0x60000;
    const CRS_POS: u32 = 0x70000;
    const CRS_CTL: u32 = 0x70004;
    const CRS_CMAP: u32 = 0x70008;
    const CTRL_RESET: u32 = 0x020a_a000;
    const CTRL_RUNNING: u32 = 0x300a_a000;
    const VT_FREEZE: u32 = 0x8000_0000;

    /// One entry of the PROM's timing table (id 4: 1024 by 768, 60.004 Hz) and its PLL divisors.
    struct Timing {
        htotal: i32,
        hblank_start: i32,
        hblank_end: i32,
        hsync_start: i32,
        hsync_end: i32,
        vtotal: i32,
        vblank_start: i32,
        vblank_end: i32,
        vsync_start: i32,
        vsync_end: i32,
    }
    const T: Timing = Timing {
        htotal: 1344, hblank_start: 1024, hblank_end: 1344, hsync_start: 1048, hsync_end: 1184,
        vtotal: 806, vblank_start: 768, vblank_end: 806, vsync_start: 771, vsync_end: 777,
    };
    /// The PROM's entry has m 13, n 2, p 1 (65 MHz; 48 thousand lines a second, which starved the
    /// emulated CPU); these give 20 MHz = 20 * 4 / (1 * 2^2).
    const PLL_M: i32 = 4;
    const PLL_N: i32 = 1;
    const PLL_P: i32 = 2;

    // GBE is a big-endian device: a 32-bit access from the little-endian CPU reads and writes
    // the value byte-swapped.
    unsafe fn wr(off: u32, v: u32) {
        unsafe { write_volatile((REGS + off) as *mut u32, v.swap_bytes()) }
    }
    unsafe fn rd(off: u32) -> u32 {
        unsafe { read_volatile((REGS + off) as *const u32).swap_bytes() }
    }
    fn pair(hi: i32, lo: i32) -> u32 {
        ((hi as u32 & 0xfff) << 12) | (lo as u32 & 0xfff)
    }

    /// VT_VSYNC, VT_HSYNC, VT_VBLANK, VT_HBLANK, VT_HCMAP, VT_VCMAP (`timing_registers`).
    fn timing_registers(t: &Timing) -> [u32; 6] {
        let hblank_start = (t.hblank_start + t.htotal - 5) % t.htotal;
        [
            pair(t.vsync_start, t.vsync_end),
            pair(t.hsync_start, t.hsync_end),
            pair(t.vblank_start, t.vblank_end),
            pair(hblank_start, t.hblank_end - 3),
            pair(t.hblank_start, t.hblank_end),
            pair(t.vblank_start, t.vblank_end),
        ]
    }

    /// The display ID, cursor and video capture start positions (`start_positions`).
    fn start_positions(t: &Timing) -> [u32; 3] {
        let v = t.vblank_start - t.vblank_end - 1;
        let v = (if v < 1 { v } else { -v } as u32 & 0xfff) << 12;
        let he = t.hblank_end;
        let a = if he < 0x14 { t.htotal + he } else { he };
        let did = v | (a - 0x14) as u32;
        let v = v | ((a - 0x14) as u32 & 0xff_f000);
        let b = if he < 0x36 { t.htotal + he } else { he };
        let crs = (v | (b - 0x36) as u32).wrapping_add(0x1000);
        let vc = v | ((b - 0x36) as u32 & 0xff_f000) | (he - 4) as u32;
        [did, crs, vc]
    }

    pub fn start() {
        let t = &T;
        unsafe {
            // the gamma ramp, identity (`load_gamma_ramp`, for the CTRLSTAT bits GBE resets with)
            for i in 0..256u32 {
                wr(GMAP + 4 * i, i << 24 | i << 16 | i << 8);
            }
            // `freeze_or_quiesce`: the counters come out of reset frozen
            wr(VT_XY, 0);
            for _ in 0..100 {
                if rd(VT_XY) & VT_FREEZE == 0 {
                    break;
                }
                wr(VT_XY, 0);
            }
            // `build_framebuffer_tables`: the list of 16-bit tile numbers, then the frame words. The PROM
            // loads the colour map when its console draws; this loader has no console on the display, so a
            // grey ramp (colour map entries are red, green, blue in bits 31:8) shows the tile pattern.
            for i in 0..256u32 {
                wr(CMAP + 4 * i, i << 24 | i << 16 | i << 8);
            }
            for i in 0..TILES_ACROSS * TILE_ROWS {
                let at = TILES_PHYS + i * 0x10000;
                let e = (at >> 16) as u16;
                write_volatile((0xa000_0000 | (LIST_PHYS + 2 * i)) as *mut u16, e.swap_bytes());
                // a stripe pattern so a screendump of the idle machine shows the layout
                let col = (i % TILES_ACROSS) * 512;
                for row in 0..128u32 {
                    for x in (0..512u32).step_by(4) {
                        let px = |k: u32| ((col + x + k) / 16 + row / 16) & 0xff;
                        let v = px(0) | px(1) << 8 | px(2) << 16 | px(3) << 24;
                        write_volatile((0xa000_0000 | (at + row * 512 + x)) as *mut u32, v);
                    }
                }
            }
            let rem = (W & 0x1ff) >> 5;
            let size_tile = if rem == 0 { TILES_ACROSS << 5 } else { rem | ((TILES_ACROSS - 1) * 0x20 & 0x1fe0) };
            for i in 0..32 {
                wr(MODE_REGS + 4 * i, 3);
            }
            // `program_timing_and_dma`; the monitor and panel probes are skipped, so the panel words
            // are the PROM's for no panel at this size (its stale constants 6 2 2 0)
            wr(DOTCLOCK, rd(DOTCLOCK) & 0xffff);
            wr(VT_XYMAX, 0);
            let r = timing_registers(t);
            wr(VT_VSYNC, r[0]);
            wr(VT_HSYNC, r[1]);
            wr(VT_VBLANK, r[2]);
            wr(VT_HBLANK, r[3]);
            wr(VT_HCMAP, r[4]);
            wr(VT_VCMAP, r[5]);
            wr(FP_DE, 2 << 12 | 6);
            wr(FP_HDRV, 0);
            wr(FP_VDRV, (2 + 1) | 0x1000);
            let p = start_positions(t);
            wr(DID_START_XY, p[0]);
            wr(CRS_START_XY, p[1]);
            wr(VC_START_XY, p[2]);
            wr(FRM_SIZE_TILE, size_tile);
            wr(FRM_SIZE_PIXEL, H << 16);
            wr(DOTCLOCK, (((PLL_N - 1) as u32 & 0x3f) << 8) | ((PLL_P as u32 & 3) << 14) | ((PLL_M - 1) as u32 & 0xff) | 0x10_0000);
            wr(VT_VPIX_EN, 0xff_ffff);
            wr(VT_HPIX_EN, 0xff_ffff);
            wr(VT_XYMAX, pair(t.vtotal, t.htotal));
            wr(FRM_SIZE_TILE, size_tile | 0x8000);
            wr(FRM_SIZE_TILE, size_tile);
            wr(OVR_WIDTH_TILE, 0x2000);
            wr(OVR_WIDTH_TILE, 0);
            wr(FRM_CONTROL, LIST_PHYS | 1);
            wr(DID_CONTROL, 0);
            // the plane's live word reads 1 once the first vertical blank has copied the pointer
            for _ in 0..4_000_000 {
                if rd(FRM_INHWCTRL) & 1 != 0 {
                    break;
                }
            }
            // wait for the counter to sit in the first half of a blank, then set the pixel windows
            let half = |end: i32, start: i32| {
                let d = end - start;
                (if d < 0 { d + 1 } else { d }) >> 1
            };
            let h_end = half(t.hblank_end, t.hblank_start) + t.hblank_start;
            let v_end = half(t.vblank_end, t.vblank_start) + t.vblank_start;
            for _ in 0..4_000_000 {
                let xy = rd(VT_XY);
                let (x, y) = ((xy & 0xfff) as i32, ((xy & 0xff_f000) >> 12) as i32);
                if (x >= t.hblank_start && x <= h_end) || (y >= t.vblank_start && y <= v_end) {
                    break;
                }
            }
            let mut start = t.hblank_end - 0x13;
            if start < 0 {
                start += t.htotal;
            }
            wr(VT_HPIX_EN, pair(start, (start + W as i32 - 2) % t.htotal));
            wr(VT_VPIX_EN, pair(t.vblank_end, t.vblank_start));
            if rd(CTRLSTAT) & CTRL_RESET == CTRL_RESET {
                wr(CTRLSTAT, CTRL_RUNNING);
            }
            // `finish_bringup`: cursor colours and position, cursor off
            wr(CRS_CMAP, 0xffff_ff00);
            wr(CRS_CMAP + 4, 0xff00_0000);
            wr(CRS_POS, 0);
            wr(CRS_CTL, 0);
            crate::p!("devarc: GBE CTRLSTAT {:#x} DOTCLOCK {:#x} VT_XY {:#x} XYMAX {:#x} FRM {:#x} {:#x} PIX_EN {:#x} {:#x}\n",
                rd(CTRLSTAT), rd(DOTCLOCK), rd(VT_XY), rd(VT_XYMAX), rd(FRM_CONTROL), rd(FRM_INHWCTRL), rd(VT_HPIX_EN), rd(VT_VPIX_EN));
        }
    }
}

#[cfg(feature = "gbe")]
const GBE_CFG_WORDS: [u32; 8] = [1, gbe::W, gbe::H, 8, gbe::LIST_PHYS, 0, gbe::SHADOW_PHYS, gbe::SHADOW_BYTES];
/// Display controller data (design 6.2): version, size, depth, tile list, entry view, shadow.
#[cfg(feature = "gbe")]
static DISPLAY_CFG: [u8; 56] = resource_list([], GBE_CFG_WORDS);

const CACHE: u32 = cache_key(32 << 10, 32);
const IO: u32 = INPUT | OUTPUT;

static SERIAL_CFG: [u8; 64] = serial_config(0xbf390000, 4, 0x19, 0x0040_9980);

pub static TREE: &[Spec] = &[
    node(-1, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP32\0", &[]),
    node(0, PROCESSOR, CPU, 0, 0, "MIPS-R5000\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_ICACHE, 0, CACHE, "\0", &[]),
    node(1, CACHE_CLASS, PRIMARY_DCACHE, 0, CACHE, "\0", &[]),
    node(1, PROCESSOR, FPU, 0, 0, "MIPS-R5000FPC\0", &[]),
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "PCI\0", &[]),
    node(5, CONTROLLER, DISK_CONTROLLER, IO, 0, "RAMDISK-CTL\0", &[]),
    node(6, PERIPHERAL, DISK_PERIPHERAL, IO, 0, "DEVARC-RAMDISK\0", &[]),
    node(5, CONTROLLER, SERIAL_CONTROLLER, IO | CONSOLE_IN | CONSOLE_OUT, 0, "MACE-UART-A\0", &SERIAL_CFG),
    // IoQueryDeviceDescription finds the display only under an Internal bus adapter, not under PCI.
    #[cfg(feature = "gbe")]
    node(0, ADAPTER, MULTI_ADAPTER, 0, 0, "IP32-Internal Bus\0", &[]),
    #[cfg(feature = "gbe")]
    node(9, CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, "SGI-CRM, Rev B/C\0", &DISPLAY_CFG),
];
