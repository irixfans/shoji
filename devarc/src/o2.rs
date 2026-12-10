//! O2 (IP32) on QEMU's `o2` machine with a little-endian R5000 (`big-endian=off`), which runs
//! little-endian from reset, so there is no byte-order switch to make. The console is MACE UART A.
//! Disks are found behind the two AIC-7880s on the MACE PCI bridge, the environment is the PROM's
//! `env` segment in the boot flash, and the display is the GBE brought up as the PROM does.
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use arcfw::devsvc::{DevServices, RamMap};
use arcfw::disk::Disk;
use arcfw::env::{Flash, O2Env, Store};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::stage::{Exit, Layout, Platform};
#[cfg_attr(feature = "ramdisk", allow(unused_imports))]
use arcfw::tree::*;

use crate::aic::{Aic, AicDisk, Shared};
use crate::gbe;
use crate::o2tree::{self, trim, Found, UART};

const NAME: &str = "O2 (IP32)";
/// Where the emulator's loader device puts the RAM disk (`run-qemu.py`'s DISK_AT).
#[cfg(feature = "ramdisk")]
const RAMDISK_PHYS: u32 = 0x00df_c000;
/// Eight 128 MiB banks are programmed, as the PROM leaves them; the stage hands NT the first 128 MiB.
pub const RAM_BYTES: u32 = 128 << 20;
/// CP0 Count runs at half the 195 MHz CPU clock in the model.
const COUNT_HZ: u32 = 97_500_000;
/// Firmware pages: exception block, SPB, the restart blocks (kept for the HAL), then code, data and stack.
const FIRMWARE_END_PAGE: u32 = 0x60;
const PERMANENT_PAGES: (u32, u32) = (2, 4);

const CRIME_ID: u32 = 0xb400_0000;
/// Bank 0 to 7 controls, eight bytes apart.
const CRIME_BANKS: u32 = 0xb400_0208;
const BANK_128M: u64 = 0x100;
const MACE_ISA: u32 = 0xbf31_0000; // bit 0 of the ring base holds the ISA bus, and the UARTs, in reset
const MACE_ISA_MISC: u32 = MACE_ISA + 0x08;
const FLASH_WRITE: u64 = 1;
const MACE_PCI: u32 = 0xbf08_0000;
const MACE_PCI_ERROR_FLAGS: u32 = MACE_PCI + 0x04;
const PCI_IO: u32 = 0xb800_0000;
const FLASH: u32 = 0xbfc0_0000;

// ---- reset and exceptions

// Status.BEV set, ERL clear, CU1 on for the loaders' FPU probe; exceptions land in flash. The stack
// sits at the top of the firmware's RAM, which .bss leaves free below it.
const STATUS_HI: u32 = 0x2040;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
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
    ".section .text.exc200,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc280,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc300,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".section .text.exc380,\"ax\"",
    "  j fw_exception",
    "  lui $29, 0xa005",
    ".text",
    status = const STATUS_HI,
);

#[unsafe(no_mangle)]
extern "C" fn fw_main() -> ! {
    boot()
}

#[unsafe(no_mangle)]
extern "C" fn fw_exception() -> ! {
    let (c, e, v, s): (u32, u32, u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", "mfc0 {2}, $8", "mfc0 {3}, $12", ".set pop", out(reg) c, out(reg) e, out(reg) v, out(reg) s, options(nomem, nostack)) };
    arcfw::p!("\ndevarc: exception cause={:#x} epc={:#x} badvaddr={:#x} status={:#x}\n", c, e, v, s);
    loop {}
}

// ---- CPU helpers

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

unsafe fn ld64(addr: u32) -> u64 {
    let (hi, lo): (u32, u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "ld {t}, 0({a})",
            "dsra32 {hi}, {t}, 0",
            "sll {lo}, {t}, 0",
            ".set pop",
            a = in(reg) addr, t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
            options(nostack),
        );
    }
    (u64::from(hi) << 32) | u64::from(lo)
}

unsafe fn sd64(addr: u32, v: u64) {
    let (hi, lo) = ((v >> 32) as u32, v as u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "dsll32 {t}, {hi}, 0",
            "dsll32 {u}, {lo}, 0",
            "dsrl32 {u}, {u}, 0",
            "or {t}, {t}, {u}",
            "sd {t}, 0({a})",
            ".set pop",
            a = in(reg) addr, hi = in(reg) hi, lo = in(reg) lo,
            t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

// CRIME and MACE keep big-endian order in their 64-bit registers (address invariance), so a
// little-endian CPU swaps the value; RAM is not swapped.
unsafe fn reg_sd(addr: u32, v: u64) {
    unsafe { sd64(addr, v.swap_bytes()) }
}
unsafe fn reg_ld(addr: u32) -> u64 {
    unsafe { ld64(addr).swap_bytes() }
}

// ---- hand-off to the HAL: memory banks, the ISA bus out of reset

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
fn memory_ok() -> bool {
    const PATTERN: u64 = 0x0123_4567_89ab_cdef;
    unsafe {
        (0..8u32).all(|n| reg_ld(CRIME_BANKS + 8 * n) == BANK_128M | u64::from(4 * n))
            && [0xa000_0000u32, 0xa7ff_fff8, 0xa800_0000, 0xafff_fff8].into_iter().all(|a| {
                sd64(a, PATTERN ^ u64::from(a));
                ld64(a) == PATTERN ^ u64::from(a)
            })
    }
}

// ---- the boot flash

// The AT29C040A garbles every read while it programs, so the sector load and wait run from RAM, with BEV
// clear and a RAM vector that skips a store the model refuses; the caller verifies and retries.
global_asm!(
    ".set noreorder",
    ".set mips3",
    ".section .ramtext,\"ax\"",
    ".globl o2_flash_sector",
    // a0 the sector in the flash, a1 its 256 bytes, a2 Count ticks to wait; v0 the stores that faulted
    "o2_flash_sector:",
    "  mfc0 $8, $12",
    "  lui $9, 0xffbf",
    "  ori $9, $9, 0xffff",
    "  and $9, $8, $9",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop",
    "  move $27, $zero",
    "  addiu $9, $zero, 256",
    "  move $10, $4",
    "  move $11, $5",
    "1: lbu $12, 0($11)",
    "  sb $12, 0($10)",
    "  addiu $11, $11, 1",
    "  addiu $9, $9, -1",
    "  bnez $9, 1b",
    "  addiu $10, $10, 1",
    "  mfc0 $12, $9",
    "2: mfc0 $13, $9",
    "  subu $13, $13, $12",
    "  sltu $13, $13, $6",
    "  bnez $13, 2b",
    "  nop",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop",
    "  jr $31",
    "  move $2, $27",
    // the general exception handler, copied to 0x180: skip the instruction, count it in k1
    ".globl o2_flash_fault",
    "o2_flash_fault:",
    "  mfc0 $26, $14",
    "  nop",
    "  addiu $26, $26, 4",
    "  mtc0 $26, $14",
    "  addiu $27, $27, 1",
    "  nop", "  nop",
    "  eret",
    "  nop",
    ".globl o2_flash_fault_end",
    "o2_flash_fault_end:",
    ".text",
);

unsafe extern "C" {
    static __ramtext_load: u8;
    static __ramtext_start: u8;
    static __ramtext_end: u8;
    static o2_flash_sector: u8;
    static o2_flash_fault: u8;
    static o2_flash_fault_end: u8;
}

fn load_ramtext() {
    unsafe {
        let n = core::ptr::addr_of!(__ramtext_end) as usize - core::ptr::addr_of!(__ramtext_start) as usize;
        let src = core::slice::from_raw_parts(core::ptr::addr_of!(__ramtext_load), n);
        let dst = core::slice::from_raw_parts_mut(core::ptr::addr_of!(__ramtext_start) as *mut u8, n);
        dst.copy_from_slice(src);
    }
}

/// The general exception vector the routine's handler runs at while BEV is clear.
const RAM_VECTOR: u32 = 0xa000_0180;

struct BootFlash;

impl Flash for BootFlash {
    fn rd(&mut self, off: u32) -> u8 {
        unsafe { read_volatile((FLASH + off) as *const u8) }
    }
    fn program(&mut self, off: u32, sector: &[u8; 256]) -> bool {
        // black_box keeps the call indirect: a `jal` cannot reach RAM from the flash's 256 MiB region
        let f: unsafe extern "C" fn(u32, *const u8, u32) -> u32 = unsafe { core::mem::transmute(core::hint::black_box(core::ptr::addr_of!(o2_flash_sector))) };
        let n = core::ptr::addr_of!(o2_flash_fault_end) as usize - core::ptr::addr_of!(o2_flash_fault) as usize;
        let handler = unsafe { core::slice::from_raw_parts(core::ptr::addr_of!(o2_flash_fault), n) };
        let misc = unsafe { reg_ld(MACE_ISA_MISC) };
        unsafe { reg_sd(MACE_ISA_MISC, misc | FLASH_WRITE) };
        for (i, b) in handler.iter().enumerate() {
            unsafe { write_volatile((RAM_VECTOR + i as u32) as *mut u8, *b) };
        }
        // 13 ms of Count: the part's 10 ms program cycle and some
        let ok = (0..100).any(|_| {
            unsafe { f(FLASH + off, sector.as_ptr(), COUNT_HZ / 75) };
            (0..256).all(|i| self.rd(off + i) == sector[i as usize])
        });
        for i in 0..n as u32 {
            unsafe { write_volatile((RAM_VECTOR + i) as *mut u8, 0) };
        }
        unsafe { reg_sd(MACE_ISA_MISC, misc) };
        ok
    }
}

// ---- PCI

/// A configuration register of device `dev` on bus 0, through the bridge's two 32-bit registers.
unsafe fn cfg_rd(dev: u32, reg: u32) -> u32 {
    unsafe {
        write_volatile((MACE_PCI + 0xcf8) as *mut u32, ((dev << 11) | reg).swap_bytes());
        read_volatile((MACE_PCI + 0xcfc) as *const u32).swap_bytes()
    }
}

unsafe fn cfg_wr(dev: u32, reg: u32, v: u32) {
    unsafe {
        write_volatile((MACE_PCI + 0xcf8) as *mut u32, ((dev << 11) | reg).swap_bytes());
        write_volatile((MACE_PCI + 0xcfc) as *mut u32, v.swap_bytes());
    }
}

/// The two onboard controllers sit at PCI devices 1 and 2.
const AIC_DEVICES: [u32; 2] = [1, 2];

// ---- the platform

struct O2 {
    last: u32,
    ticks: u64,
    disks: [Option<AicDisk>; 8],
    ndisks: usize,
}

static PLAT: Global<O2> = Global::new(O2 { last: 0, ticks: 0, disks: [const { None }; 8], ndisks: 0 });
static STORE: Global<O2Env<BootFlash>> = Global::new(O2Env { f: BootFlash });
static SHARED: Global<[Shared; 2]> = Global::new([Shared::new(), Shared::new()]);
static AICS: Global<[Option<Aic>; 2]> = Global::new([None, None]);
static BUF: Global<[u8; 36]> = Global::new([0; 36]);

fn reg(n: u32) -> u32 {
    UART + n * 0x100
}

impl Platform for O2 {
    fn put(&mut self, b: u8) {
        unsafe {
            while read_volatile(reg(5) as *const u8) & 0x20 == 0 {}
            write_volatile(reg(0) as *mut u8, b);
        }
    }
    fn get(&mut self) -> Option<u8> {
        unsafe { (read_volatile(reg(5) as *const u8) & 1 != 0).then(|| read_volatile(reg(0) as *const u8)) }
    }
    fn millis(&mut self) -> u64 {
        let now = count();
        self.ticks += u64::from(now.wrapping_sub(self.last));
        self.last = now;
        self.ticks / (u64::from(COUNT_HZ) / 1000)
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
        RamMap { ram_pages: RAM_BYTES >> 12, extra_first: 0, extra_pages: 0 }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= u64::from(RAM_BYTES))
            .then(|| unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, len as usize) })
    }
    /// The loaders flush the caches once before they enter the kernel. The part is left reset, as
    /// NT's driver finds it at power on; a later read starts it again.
    fn flush_caches(&mut self) {
        for a in AICS.m().iter_mut().flatten() {
            a.quiesce();
        }
    }
    fn exit(&mut self, why: Exit) -> ! {
        arcfw::p!("[arc] {:?}: halted\n", why);
        loop {}
    }
}

fn boot() -> ! {
    let plat = PLAT.m();
    load_ramtext();
    program_banks();
    unsafe {
        reg_sd(MACE_ISA, 0);
        write_volatile(reg(3) as *mut u8, 0x03); // 8N1
    }
    plat.last = count();
    fw::set_hooks(DevServices::for_platform(PLAT.m()), STORE.m());
    arcfw::p!("\ndevarc: bring-up and diagnostics firmware\n");
    arcfw::p!("board {}, CPU {}, RAM {} MiB{}\n", NAME, o2tree::cpu_names(prid()).0, RAM_BYTES >> 20, if memory_ok() { "" } else { " (does not read back)" });
    arcfw::p!("CRIME id {:#x}\n", unsafe { reg_ld(CRIME_ID) } & 0xff);

    // The two AIC-7880s: an I/O window and bus mastering, then every target answering INQUIRY. An
    // empty device number answers all ones (and sets the bridge's master-abort flag, cleared after).
    let mut found: [Found; 8] = [(0, 0, 0, [0; 28], 0, 0); 8];
    let mut nfound = 0;
    let devices: &[u32] = if cfg!(feature = "ramdisk") { &[] } else { &AIC_DEVICES };
    for (card, &dev) in devices.iter().enumerate() {
        let id = unsafe { cfg_rd(dev, 0) };
        if id != 0x8078_9004 {
            if id != 0xffff_ffff {
                arcfw::p!("PCI device {}: {:08x}\n", dev, id);
            }
            continue;
        }
        let port = 0x1000 + 0x100 * card as u32;
        unsafe {
            cfg_wr(dev, 0x10, port | 1);
            cfg_wr(dev, 0x04, 0x5); // I/O and bus master; the HAL turns memory on with its own BAR
        }
        let aic = Aic::new(PCI_IO + port, unsafe { &mut *(&mut SHARED.m()[card] as *mut Shared) }, count);
        AICS.m()[card] = Some(aic);
        let aic = AICS.m()[card].as_mut().expect("just made");
        if !aic.init() {
            arcfw::p!("AIC-7880 at PCI device {} did not start\n", dev);
            continue;
        }
        let buf = BUF.m();
        // targets 1 to 6 on the first controller, 1 to 15 on the second; the part is target 7
        for target in (0..16u32).filter(|&t| t != 7 && (card == 1 || t < 8)) {
            let Some((typ, id)) = aic.inquiry(target, buf) else { continue };
            if (typ == 0 || typ == 5) && nfound < found.len() {
                let cap = aic.capacity(target, buf).unwrap_or((0, 512));
                found[nfound] = (card, target, typ, id, cap.0, cap.1);
                nfound += 1;
            }
        }
    }
    unsafe { write_volatile(MACE_PCI_ERROR_FLAGS as *mut u32, 0) };

    #[cfg(feature = "ramdisk")]
    match crate::ramdisk::init(RAMDISK_PHYS, RAM_BYTES) {
        Some(d) => {
            arcfw::p!("RAM disk at {:#x}: {} KiB\n", RAMDISK_PHYS, d.len() / 1024);
            found[0] = (0, 1, 0, crate::ramdisk::ID, (d.len() / 512 - 1) as u32, 512);
            nfound = 1;
        }
        None => arcfw::p!("no RAM disk at {:#x} (no MBR signature)\n", RAMDISK_PHYS),
    }
    #[cfg(not(feature = "ramdisk"))]
    for (i, f) in found[..nfound].iter().enumerate() {
        let (card, target, _, id, last, bs) = *f;
        plat.disks[i] = Some(AicDisk {
            aic: AICS.m()[card].as_mut().expect("a started controller") as *mut Aic,
            target,
            ss: bs,
            sectors: u64::from(last) + 1,
        });
        arcfw::p!("scsi({}) target {}: {} {} MiB, {}-byte blocks\n", card, target, trim(&id), (u64::from(last) + 1) * u64::from(bs) >> 20, bs);
    }
    plat.ndisks = nfound;

    let st = fw::stage();
    let ram_pages = fw::plat().ram_map().ram_pages;
    st.layout = Layout {
        ram_pages,
        ram_cap_pages: RAM_CAP_PAGES,
        fixed: [
            (0, 1, EXCEPTION_BLOCK),
            (1, 2, SYSTEM_PARAMETER_BLOCK),
            (PERMANENT_PAGES.0, PERMANENT_PAGES.1, FIRMWARE_PERMANENT),
            (PERMANENT_PAGES.1, FIRMWARE_END_PAGE, FIRMWARE_TEMPORARY),
            ((RAM_BYTES - gbe::SHADOW_RESERVE) >> 12, ram_pages, FIRMWARE_PERMANENT),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
        ],
        nfixed: 5,
        extra: (0, 0),
    };
    #[cfg(feature = "ramdisk")]
    if nfound != 0 {
        crate::ramdisk::reserve(&mut st.layout, RAMDISK_PHYS);
    }
    o2tree::build(st, &found[..nfound], prid(), &[1, gbe::W, gbe::H, 8, gbe::LIST_PHYS, 0, gbe::SHADOW_PHYS, gbe::SHADOW_BYTES]);

    // the environment: the PROM's own segment in the boot flash
    let (ci, co) = ("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    STORE.m().load(&mut st.env);
    gbe::start();
    fw::install(1, 0xbfc0_0380, 0xbfc0_0200);
    if st.derive_boot(fw::plat(), STORE.m()) {
        arcfw::p!("boot variables derived from the NT layout on disk\n");
    } else if st.derive_setup(fw::plat(), STORE.m()) {
        arcfw::p!("no NT system on disk: running Setup from the CD\n");
    }
    st.runtime_defaults(ci, co);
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
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}; halted\n", r);
    loop {}
}
