//! The O2's NT ARC layer as a segment of the PROM image: the PROM did the hardware set-up and serves the console, disks,
//! environment and cache flush through `arcfw::promsvc::Services`. Linked for RAM (`link-o2prom.ld`); entered from Start System.
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

use arcfw::crimeram;
use arcfw::devsvc::{DevServices, RamMap};
use arcfw::disk::Disk;
use arcfw::env::{Env, Store};
use arcfw::fw::{self, Global};
use arcfw::memdesc::*;
use arcfw::o2cpu;
use arcfw::promsvc::*;
use arcfw::stage::{Exit, Layout, Platform};
use arcfw::status::EIO;

use crate::o2tree::{self, trim, Found};

/// Bank 0 control; the PROM has sized and programmed the eight banks by the time the layer runs.
const CRIME_BANKS: u32 = 0xb400_0208;
/// The CRIME timer, a doubleword at `+0x38` of the register block; its low word is the count.
const CRIME_TIMER: u32 = 0xb400_0038;
/// Timer polls before a measurement span is abandoned as a timer that does not run.
const CAL_POLLS: u32 = 10_000_000;
/// The layer's data is in uncached RAM above the PROM's heap (physical 0x1400000); the display's shadow frame follows at 0x1500000.
const SHADOW_PHYS: u32 = 0x0150_0000;
/// The region NT must leave alone ends here: the PROM's pages, the layer's data and the shadow.
const PERMANENT_END_PAGE: u32 = 0x1700;
const MAX_DISKS: usize = 8;
const BOUNCE_BYTES: usize = 64 << 10;

unsafe extern "C" {
    static mut __bss_start: u8;
    static mut __bss_end: u8;
}

#[repr(align(128))]
struct Bounce([u8; BOUNCE_BYTES]);
static BOUNCE: Global<Bounce> = Global::new(Bounce([0; BOUNCE_BYTES]));
static SVC: Global<Option<&'static Services>> = Global::new(None);

fn svc() -> &'static Services {
    SVC.m().expect("services installed")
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

/// Interrupts off: the PROM may have left them on, and NT's loader takes none.
fn interrupts_off() {
    unsafe { asm!(".set push", ".set noat", "mfc0 {t}, $12", "ori {t}, {t}, 1", "xori {t}, {t}, 1", "mtc0 {t}, $12", ".set pop", t = out(reg) _, options(nomem, nostack)) };
}

// ---- the platform

struct PromDisk {
    unit: u32,
    /// The sector size arcfw sees: 2048 for a CD, which the PROM's SCSI layer reads in 512-byte blocks.
    ss: u32,
    sectors: u64,
    /// PROM blocks in one of `ss` bytes.
    scale: u32,
}

impl Disk for PromDisk {
    fn sector_size(&self) -> u32 {
        self.ss
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    /// Through a bounce buffer in uncached RAM: the PROM's SCSI layer wants an aligned DMA buffer.
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let bounce = &mut BOUNCE.m().0;
        let block = (self.ss / self.scale) as usize;
        let per = BOUNCE_BYTES / block * block;
        let mut lba = lba as u32 * self.scale;
        for chunk in buf.chunks_mut(per) {
            let blocks = (chunk.len() / block) as u32;
            if (svc().disk_read)(self.unit, lba, bounce.as_mut_ptr(), blocks) != 0 {
                return Err(EIO);
            }
            chunk.copy_from_slice(&bounce[..chunk.len()]);
            lba += blocks;
        }
        Ok(())
    }
}

struct O2Prom {
    /// Measured at entry; the static stays zero, since the layer holds no initialised data.
    count_hz: u32,
    last: u32,
    ticks: u64,
    disks: [Option<PromDisk>; MAX_DISKS],
    ndisks: usize,
    /// All the RAM the PROM's bank controls describe.
    ram_bytes: u64,
}

static PLAT: Global<O2Prom> = Global::new(O2Prom { count_hz: 0, last: 0, ticks: 0, disks: [const { None }; MAX_DISKS], ndisks: 0, ram_bytes: 0 });

/// A CRIME register: a doubleword load, in the registers' big-endian order.
fn crime_reg(addr: u32) -> u64 {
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
    ((u64::from(hi) << 32) | u64::from(lo)).swap_bytes()
}

/// Count against the CRIME timer as the PROM measures its CPU clock; the HAL's nominal rate if the timer does not run.
fn measure_count_hz() -> u32 {
    let (mut counts, mut ticks) = (0u64, 0u64);
    for _ in 0..o2cpu::CAL_RUNS {
        let (t0, c0) = (crime_reg(CRIME_TIMER) as u32, count());
        let mut polls = 0;
        loop {
            let (t1, c1) = (crime_reg(CRIME_TIMER) as u32, count());
            if t1.wrapping_sub(t0) >= o2cpu::CAL_TIMER_TICKS {
                counts += u64::from(c1.wrapping_sub(c0));
                ticks += u64::from(t1.wrapping_sub(t0));
                break;
            }
            polls += 1;
            if polls > CAL_POLLS {
                return o2cpu::NOMINAL_COUNT_HZ;
            }
        }
    }
    o2cpu::count_hz(counts, ticks).unwrap_or(o2cpu::NOMINAL_COUNT_HZ)
}

impl Platform for O2Prom {
    fn put(&mut self, b: u8) {
        (svc().console_write)(&b, 1);
    }
    fn get(&mut self) -> Option<u8> {
        let c = (svc().console_read)();
        (c >= 0).then_some(c as u8)
    }
    fn millis(&mut self) -> u64 {
        let now = count();
        self.ticks += u64::from(now.wrapping_sub(self.last));
        self.last = now;
        self.ticks / (u64::from(self.count_hz) / 1000)
    }
    fn ndisks(&self) -> usize {
        self.ndisks
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        self.disks[i].as_mut().expect("a probed disk")
    }
    fn ram_map(&mut self) -> RamMap {
        let s = crimeram::split(self.ram_bytes);
        RamMap { ram_pages: s.low_pages, extra_first: s.extra_first, extra_pages: s.extra_pages }
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        (u64::from(phys) + u64::from(len) <= self.ram_bytes.min(crimeram::LOW_BYTES))
            .then(|| unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, len as usize) })
    }
    /// The loaders flush the caches once before they enter the kernel, after their last read. The SCSI
    /// controllers go back to reset, as they come up at power on and NT's driver waits for, and get the
    /// I/O windows the HAL's slot assignment expects the firmware to have given them.
    fn flush_caches(&mut self) {
        (svc().quiesce_scsi)();
        assign_scsi_windows();
        (svc().flush_caches)();
    }
    fn rtc(&mut self) -> Option<arcfw::stage::Time> {
        arcfw::ds1685::read_time(&mut o2tree::Clock)
    }
    fn exit(&mut self, why: Exit) -> ! {
        let code = match why {
            Exit::Halt => 0,
            Exit::PowerDown => 1,
            Exit::Restart => 2,
            Exit::Reboot => 3,
            Exit::Interactive => 4,
        };
        (svc().exit)(code)
    }
}

const MACE_PCI: u32 = 0xbf08_0000;
const MACE_PCI_ERROR_FLAGS: u32 = MACE_PCI + 0x04;

/// The two onboard AIC-7880s sit at PCI devices 1 and 2 on the MACE bridge. Each gets an I/O window at
/// 0x1000 and 0x1100 and bus mastering; the HAL turns memory decode on with its own BAR.
fn assign_scsi_windows() {
    for (card, dev) in [1u32, 2].into_iter().enumerate() {
        let cfg = |reg: u32| ((dev << 11) | reg).swap_bytes();
        unsafe {
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, cfg(0));
            if read_volatile((MACE_PCI + 0xcfc) as *const u32).swap_bytes() != 0x8078_9004 {
                continue;
            }
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, cfg(0x10));
            write_volatile((MACE_PCI + 0xcfc) as *mut u32, (0x1000 + 0x100 * card as u32 | 1).swap_bytes());
            // the PROM left a cache line size and latency timer in the controller's header
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, cfg(0x0c));
            write_volatile((MACE_PCI + 0xcfc) as *mut u32, 0);
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, cfg(0x04));
            write_volatile((MACE_PCI + 0xcfc) as *mut u32, 5u32.swap_bytes());
        }
    }
    // an empty device number answers all ones and sets the bridge's master-abort flag
    unsafe { write_volatile(MACE_PCI_ERROR_FLAGS as *mut u32, 0) };
}

/// The PROM's variables, kept in its flash `env` segment by its own writer.
struct PromEnv;

impl Store for PromEnv {
    fn load(&mut self, env: &mut Env) {
        for i in 0..(svc().env_count)() {
            let p = (svc().env_entry)(i);
            let mut n = 0;
            while unsafe { *p.add(n) } != 0 {
                n += 1;
            }
            let e = unsafe { core::slice::from_raw_parts(p, n) };
            if let Some(eq) = e.iter().position(|&c| c == b'=') {
                env.set(&e[..eq], &e[eq + 1..]);
            }
        }
    }
    fn save(&mut self, _env: &Env, name: &[u8], value: &[u8]) -> bool {
        let (mut n, mut v) = ([0u8; 64], [0u8; 192]);
        if name.len() >= n.len() || value.len() >= v.len() {
            return false;
        }
        n[..name.len()].copy_from_slice(name);
        v[..value.len()].copy_from_slice(value);
        (svc().setenv)(n.as_ptr(), v.as_ptr()) == 0
    }
}
static STORE: Global<PromEnv> = Global::new(PromEnv);

// ---- entry

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.entry")]
pub extern "C" fn layer_entry(services: *const Services) -> u32 {
    unsafe {
        let (mut p, end) = (core::ptr::addr_of_mut!(__bss_start), core::ptr::addr_of_mut!(__bss_end));
        while p < end {
            write_volatile(p, 0);
            p = p.add(1);
        }
    }
    let s = unsafe { &*services };
    if s.magic != MAGIC || s.version != VERSION {
        return DECLINED;
    }
    *SVC.m() = Some(s);
    interrupts_off();
    boot(s)
}

fn boot(s: &'static Services) -> u32 {
    let plat = PLAT.m();
    plat.count_hz = measure_count_hz();
    plat.last = count();
    plat.ram_bytes = crimeram::total_bytes(&core::array::from_fn(|n| crime_reg(CRIME_BANKS + 8 * n as u32)));
    fw::set_hooks(DevServices::for_platform(PLAT.m()), STORE.m());

    let mut found: [Found; MAX_DISKS] = [(0, 0, 0, [0; 28], 0, 0); MAX_DISKS];
    let n = ((s.disk_count)() as usize).min(MAX_DISKS);
    for (i, f) in found[..n].iter_mut().enumerate() {
        let mut d = DiskInfo { controller: 0, target: 0, kind: 0, unit: 0, block_size: 0, blocks: 0, id: [0; 40] };
        if (s.disk_info)(i as u32, &mut d) != 0 {
            continue;
        }
        let mut id = [0u8; 28];
        id.copy_from_slice(&d.id[..28]);
        *f = (d.controller as usize, d.target, if d.kind == 5 { 5 } else { 0 }, id, d.blocks.wrapping_sub(1), d.block_size);
        let scale = if d.kind == 5 && d.block_size < 2048 { 2048 / d.block_size } else { 1 };
        plat.disks[i] = Some(PromDisk { unit: d.unit, ss: d.block_size * scale, sectors: u64::from(d.blocks / scale), scale });
    }
    plat.ndisks = n;

    let mut disp = DisplayInfo { width: 0, height: 0, list_phys: 0 };
    (s.display)(&mut disp);

    let st = fw::stage();
    let ram = fw::plat().ram_map();
    let ram_pages = ram.ram_pages;
    st.layout = Layout {
        ram_pages,
        ram_cap_pages: RAM_CAP_PAGES,
        fixed: [
            (0, 1, EXCEPTION_BLOCK),
            (1, 2, SYSTEM_PARAMETER_BLOCK),
            (s.fw_first_page, PERMANENT_END_PAGE, FIRMWARE_PERMANENT),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
            (0, 0, 0),
        ],
        nfixed: 3,
        extra: (ram.extra_first, ram.extra_pages),
    };
    // the PROM's variables first: `eaddr` is the station address the PROM read from the ID chip (ff:ff:... when that read failed)
    STORE.m().load(&mut st.env);
    let mac = st.env.first(b"eaddr").and_then(ndis_eth::addr::parse).filter(|m| ndis_eth::addr::validate(m).is_ok());
    o2tree::build(st, &found[..n], prid(), &[1, disp.width, disp.height, 8, disp.list_phys, 0, SHADOW_PHYS, disp.width * disp.height], mac);
    fw::install(1, s.general_vector, s.utlb_vector);

    let derived = st.derive_boot(fw::plat(), STORE.m());
    // the PROM's seeded NT loader is on no disk yet: start Setup from the CD, as the reset-vector stage does
    let setup = !derived && st.derive_setup(fw::plat(), STORE.m());
    let (ci, co) = ("multi(0)key(0)keyboard(0)console(0)", "multi(0)video(0)monitor(0)console(0)");
    st.runtime_defaults(ci, co);

    // say nothing when there is no NT system, so the PROM's own boot goes on as it would have
    let Some(path) = st.env.first(b"OSLOADER").filter(|p| p.contains(&b'(')) else { return DECLINED };
    arcfw::p!("\narcfw: NT ARC layer in the PROM, CPU {}\n", o2tree::cpu_names(prid()).0);
    for f in &found[..n] {
        arcfw::p!("scsi({}) target {}: {} {} MiB, {}-byte blocks\n", f.0, f.1, trim(&f.3), (u64::from(f.4) + 1) * u64::from(f.5) >> 20, f.5);
    }
    if derived {
        arcfw::p!("boot variables derived from the NT layout on disk\n");
    } else if setup {
        arcfw::p!("no NT system on disk: running Setup from the CD\n");
    }
    arcfw::p!("arcfw: executing {}\n", core::str::from_utf8(path).unwrap_or("?"));
    let r = fw::boot(path);
    arcfw::p!("[arc] Execute returned {}\n", r);
    r
}
