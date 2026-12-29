//! Offers Start System to the NT ARC layer in flash segment `arcfw`, serving it from the PROM's own ARCS calls.
//! Little-endian only, so everything the PROM and the layer exchange is in the CPU's order.

use arcfw::env::stored_name;
use arcfw::memdesc::Desc;
use arcfw::o2scsi;
use arcfw::promsvc::{DiskInfo, DisplayInfo, Services, LOAD_ADDRESS, MAGIC, VERSION};
use core::ptr::{addr_of_mut, read_volatile, write_volatile};

/// The system parameter block's exception vector words and firmware vector.
const SPB: u32 = 0xa000_1000;
const FLASH: u32 = 0xbfc0_0000;
const FLASH_END: u32 = FLASH + 0x8_0000;
const HEADER: u32 = 0x40;
/// GBE, which scans the display from the tile list its frame control names.
const GBE: u32 = 0xb600_0000;
const MACE_PCI: u32 = 0xbf08_0000;
const HCNTRL: u32 = 0x87;

/// ARCS firmware vector entries.
const ENTRIES: usize = 35;
const HALT: usize = 3;
const GET_PEER: usize = 9;
const GET_CHILD: usize = 10;
const GET_PARENT: usize = 11;
const GET_MEMORY: usize = 18;
const OPEN: usize = 23;
const CLOSE: usize = 24;
const READ: usize = 25;
const READ_STATUS: usize = 26;
const WRITE: usize = 27;
const SEEK: usize = 28;
const GETENV: usize = 30;
const FLUSH: usize = 34;

const CONTROLLER_CLASS: u32 = 5;
const DISK_CONTROLLER: u32 = 0xf;
const CDROM_CONTROLLER: u32 = 0x11;
const DISKS: usize = 8;

/// The variables the layer and NT's loader read; ARCS cannot list the PROM's.
const NAMES: [&[u8]; 13] = [
    b"SystemPartition", b"OSLoader", b"OSLoadPartition", b"OSLoadFilename", b"OSLoadOptions", b"LoadIdentifier",
    b"AutoLoad", b"ConsoleIn", b"ConsoleOut", b"LastKnownGood", b"COUNTDOWN", b"FWSEARCHPATH", b"eaddr",
];

// the layer replaces the parameter block, so the PROM's entries are taken before it runs
static mut VECTOR: [u32; ENTRIES] = [0; ENTRIES];
static mut ENV: [[u8; 160]; NAMES.len()] = [[0; 160]; NAMES.len()];
static mut ENV_USED: usize = 0;
static mut FOUND: [Option<DiskInfo>; DISKS] = [None; DISKS];

unsafe fn word(pos: u32) -> u32 {
    read_volatile(pos as *const u32)
}

/// The PROM's routine in vector entry `n`, as a function of type `F`.
unsafe fn entry<F: Copy>(n: usize) -> F {
    let pos = read_volatile(addr_of_mut!(VECTOR[n]));
    core::mem::transmute_copy(&(pos as usize))
}

extern "C" fn console_write(buf: *const u8, n: u32) {
    let mut done = 0u32;
    unsafe { entry::<extern "C" fn(u32, *const u8, u32, *mut u32) -> u32>(WRITE)(1, buf, n, &mut done) };
}

extern "C" fn console_read() -> i32 {
    unsafe {
        if entry::<extern "C" fn(u32) -> u32>(READ_STATUS)(0) != 0 {
            return -1;
        }
        let (mut byte, mut got) = (0u8, 0u32);
        let rc = entry::<extern "C" fn(u32, *mut u8, u32, *mut u32) -> u32>(READ)(0, &mut byte, 1, &mut got);
        if rc != 0 || got == 0 { -1 } else { i32::from(byte) }
    }
}

extern "C" fn console_is_display() -> u32 {
    let out = getenv(c"console".as_ptr().cast());
    u32::from(!out.is_null() && unsafe { *out } == b'g')
}

/// Calls `f` with the name the PROM keeps `name` under: NT's boot paths stay apart from the ones IRIX boots from.
fn stored<R>(name: *const u8, f: impl FnOnce(*const u8) -> R) -> R {
    let plain = unsafe { core::ffi::CStr::from_ptr(name.cast()) }.to_bytes();
    let kept = stored_name(plain);
    if kept == plain {
        return f(name);
    }
    let mut own = [0u8; 24];
    own[..kept.len()].copy_from_slice(kept);
    f(own.as_ptr())
}

extern "C" fn getenv(name: *const u8) -> *const u8 {
    stored(name, |name| unsafe { entry::<extern "C" fn(*const u8) -> *const u8>(GETENV)(name) })
}

extern "C" fn env_count() -> u32 {
    let mut used = 0;
    for name in NAMES {
        let name = stored_name(name);
        let mut cname = [0u8; 24];
        cname[..name.len()].copy_from_slice(name);
        let mut value = getenv(cname.as_ptr());
        if value.is_null() {
            continue;
        }
        let out = unsafe { &mut *addr_of_mut!(ENV[used]) };
        out[..name.len()].copy_from_slice(name);
        out[name.len()] = b'=';
        let mut pos = name.len() + 1;
        unsafe {
            while *value != 0 && pos + 1 < out.len() {
                out[pos] = *value;
                pos += 1;
                value = value.add(1);
            }
        }
        out[pos] = 0;
        used += 1;
    }
    unsafe { write_volatile(addr_of_mut!(ENV_USED), used) };
    used as u32
}

extern "C" fn env_entry(i: u32) -> *const u8 {
    unsafe { addr_of_mut!(ENV[i as usize]).cast() }
}

extern "C" fn setenv(name: *const u8, value: *const u8) -> u32 {
    // mode 2 keeps a name SGI's segment does not know, which the PROM's SetEnvironmentVariable holds in RAM only
    stored(name, |name| unsafe { crate::routines::_setenv(name as *mut i8, value as *mut i8, 2) as u32 })
}

/// `dksc(C,T,10)`, the whole volume, which the PROM opens without an SGI volume header.
fn path(controller: u32, target: u32) -> [u8; 16] {
    let mut p = *b"dksc(0,0,10)\0\0\0\0";
    p[5] = b'0' + controller as u8 % 10;
    p[7] = b'0' + target as u8 % 10;
    p
}

extern "C" fn disk_read(unit: u32, lba: u32, buf: *mut u8, blocks: u32) -> u32 {
    let name = path(unit >> 8, unit & 0xff);
    let mut fd = 0u32;
    unsafe {
        let open = entry::<extern "C" fn(*const u8, u32, *mut u32) -> u32>(OPEN);
        if open(name.as_ptr(), 0, &mut fd) != 0 {
            return 1;
        }
        let pos = u64::from(lba) * 512;
        // the PROM's offset is the high word, then the low one, in either byte order
        let mut offset = [(pos >> 32) as u32, pos as u32];
        let (bytes, mut got) = (blocks * 512, 0u32);
        let mut rc = entry::<extern "C" fn(u32, *mut u32, u32) -> u32>(SEEK)(fd, offset.as_mut_ptr(), 0);
        if rc == 0 {
            rc = entry::<extern "C" fn(u32, *mut u8, u32, *mut u32) -> u32>(READ)(fd, buf, bytes, &mut got);
        }
        entry::<extern "C" fn(u32) -> u32>(CLOSE)(fd);
        u32::from(rc != 0 || got != bytes)
    }
}

/// The size in 512-byte blocks, from what the medium itself says: ARCS has no capacity call.
fn capacity(unit: u32, cd: bool) -> u32 {
    #[repr(align(128))]
    struct Sector([u8; 512]);
    let mut s = Sector([0; 512]);
    let le = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    if cd {
        // the ISO 9660 volume size, in 2048-byte sectors
        let ok = disk_read(unit, 64, s.0.as_mut_ptr(), 1) == 0 && &s.0[1..6] == b"CD001";
        return if ok { le(&s.0[80..]) * 4 } else { 0 };
    }
    if disk_read(unit, 0, s.0.as_mut_ptr(), 1) != 0 {
        return 0;
    }
    let end = |i: usize| le(&s.0[446 + 16 * i + 8..]).saturating_add(le(&s.0[446 + 16 * i + 12..]));
    let used = if s.0[510..] == [0x55, 0xaa] { (0..4).map(end).max().unwrap_or(0) } else { 0 };
    // a blank disk says nothing: offer what an MBR can address
    if used == 0 { 0x7fff_ffff } else { used }
}

unsafe fn scan(mut node: u32, count: &mut usize) {
    let child = entry::<extern "C" fn(u32) -> u32>(GET_CHILD);
    let peer = entry::<extern "C" fn(u32) -> u32>(GET_PEER);
    while node != 0 {
        let kind = word(node + 4);
        // the short path form below has room for one digit of target
        if word(node) == CONTROLLER_CLASS && (kind == DISK_CONTROLLER || kind == CDROM_CONTROLLER) && word(node + 0x10) < 10 && *count < DISKS {
            let controller = word(entry::<extern "C" fn(u32) -> u32>(GET_PARENT)(node) + 0x10);
            let target = word(node + 0x10);
            let cd = kind == CDROM_CONTROLLER;
            let unit = controller << 8 | target;
            let blocks = capacity(unit, cd);
            if blocks != 0 {
                let mut info = DiskInfo { controller, target, kind: if cd { 5 } else { 0 }, unit, block_size: 512, blocks, id: [0; 40] };
                let (len, ident) = (word(node + 0x1c).min(39) as usize, word(node + 0x20));
                for (i, b) in info.id.iter_mut().enumerate().take(len) {
                    *b = read_volatile((ident + i as u32) as *const u8);
                }
                write_volatile(addr_of_mut!(FOUND[*count]), Some(info));
                *count += 1;
            }
        }
        scan(child(node), count);
        node = peer(node);
    }
}

extern "C" fn disk_count() -> u32 {
    let mut count = 0;
    unsafe { scan(entry::<extern "C" fn(u32) -> u32>(GET_CHILD)(0), &mut count) };
    count as u32
}

extern "C" fn disk_info(i: u32, out: *mut DiskInfo) -> u32 {
    match unsafe { read_volatile(addr_of_mut!(FOUND[i as usize])) } {
        Some(d) => {
            unsafe { *out = d };
            0
        }
        None => 1,
    }
}

extern "C" fn memory_region(index: u32, out: *mut Desc) -> u32 {
    let next = unsafe { entry::<extern "C" fn(*const Desc) -> *const Desc>(GET_MEMORY) };
    let mut d = next(core::ptr::null());
    for _ in 0..index {
        if d.is_null() {
            break;
        }
        d = next(d);
    }
    if d.is_null() {
        return 1;
    }
    unsafe { *out = *d };
    0
}

extern "C" fn display(out: *mut DisplayInfo) -> u32 {
    let gbe = |pos: u32| u32::from_be(unsafe { word(GBE + pos) });
    // horizontal and vertical pixel enable: on in bits 23:12, off in 11:0
    let span = |r: u32| (r & 0xfff).wrapping_sub(r >> 12 & 0xfff);
    unsafe { *out = DisplayInfo { width: span(gbe(0x1_0034)), height: span(gbe(0x1_0038)), list_phys: gbe(0x3_000c) & !0x1ff } };
    0
}

/// Configuration cycles through the MACE bridge.
struct Bridge;

impl o2scsi::Config for Bridge {
    fn read(&mut self, dev: u32, reg: u32) -> u32 {
        unsafe {
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, (dev << 11 | reg).swap_bytes());
            word(MACE_PCI + 0xcfc).swap_bytes()
        }
    }
    fn write(&mut self, dev: u32, reg: u32, v: u32) {
        unsafe {
            write_volatile((MACE_PCI + 0xcf8) as *mut u32, (dev << 11 | reg).swap_bytes());
            write_volatile((MACE_PCI + 0xcfc) as *mut u32, v.swap_bytes());
        }
    }
}

/// Both SCSI controllers back to reset, which NT's driver waits for.
extern "C" fn quiesce_scsi() {
    use o2scsi::Config;
    for dev in o2scsi::DEVICES {
        // the memory base register, the second one
        let bar = Bridge.read(dev, o2scsi::BAR_FIRST + 4) & !0xf;
        if Bridge.read(dev, 0) == o2scsi::ID && bar >= o2scsi::MEMORY_BASE {
            let pos = o2scsi::register_address(o2scsi::register_base(bar), HCNTRL);
            unsafe { write_volatile(pos as *mut u8, 0x05) };
        }
    }
}

extern "C" fn flush_caches() {
    unsafe { entry::<extern "C" fn()>(FLUSH)() };
}

extern "C" fn exit(why: u32) -> ! {
    // halt, power down, restart, reboot and interactive mode are consecutive entries
    unsafe { entry::<extern "C" fn() -> !>(HALT + why.min(4) as usize)() }
}

/// The body of the flash segment `arcfw` and its length, found by its header as the PROM finds one.
unsafe fn layer() -> Option<(u32, u32)> {
    let mut pos = FLASH;
    while pos < FLASH_END {
        let w = |n: u32| u32::from_be(unsafe { word(pos + n) });
        let header = w(8) == u32::from_be_bytes(*b"SHDR") && (0..16).fold(0u32, |s, i| s.wrapping_add(w(4 * i))) == 0;
        if !header {
            pos += 0x100;
            continue;
        }
        let length = w(12);
        if w(20) == u32::from_be_bytes(*b"arcf") && w(24) >> 16 == u32::from(u16::from_be_bytes(*b"w\0")) {
            return Some((pos + HEADER, length - HEADER));
        }
        pos += (length + 0xff) & !0xff;
    }
    None
}

/// Runs the layer if the image carries one. It returns when the layer finds nothing to start.
pub unsafe fn run() {
    let Some((body, length)) = layer() else { return };
    let vector = word(SPB + 0x20);
    for n in 0..ENTRIES {
        write_volatile(addr_of_mut!(VECTOR[n]), word(vector + 4 * n as u32));
    }
    if u32::from_be(word(GBE + 0x3_000c)) & !0x1ff == 0 {
        console_write(b"arcfw: NT needs the display: setenv console g\r\n".as_ptr(), 47);
        return;
    }
    for i in (0..length).step_by(4) {
        write_volatile((LOAD_ADDRESS + i) as *mut u32, word(body + i));
    }
    let services = Services {
        magic: MAGIC,
        version: VERSION,
        general_vector: word(SPB + 0x14),
        utlb_vector: word(SPB + 0x18),
        memory_region,
        console_write,
        console_read,
        console_is_display,
        getenv,
        env_count,
        env_entry,
        setenv,
        disk_count,
        disk_info,
        disk_read,
        display,
        quiesce_scsi,
        flush_caches,
        exit,
    };
    let start: extern "C" fn(*const Services) -> u32 = core::mem::transmute(LOAD_ADDRESS as usize);
    start(&services);
}
