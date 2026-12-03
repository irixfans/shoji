//! The device-services table: a caller that fills it by hand, as a PROM's thunks will, and the stage reading and
//! writing through it.
use super::*;
use crate::devsvc::{self, DevPlatform, DevServices, RamMap, TimeFields};
use crate::stage::{Exit, Out};
use core::fmt::Write;
use core::mem::{offset_of, size_of};

/// What a foreign caller keeps behind the table: the table's `ctx` points at it.
struct World {
    fake: Fake,
    clock: bool,
}

fn w<'a>(ctx: *mut u8) -> &'a mut World {
    unsafe { &mut *(ctx as *mut World) }
}
extern "C" fn c_put(ctx: *mut u8, b: u32) {
    w(ctx).fake.out.push(b as u8);
}
extern "C" fn c_put_arc(ctx: *mut u8, b: u32) {
    let o = &mut w(ctx).fake.out;
    if b == 0x9b {
        o.extend_from_slice(b"\x1b[");
    } else {
        o.push(b as u8);
    }
}
extern "C" fn c_get(ctx: *mut u8) -> i32 {
    w(ctx).fake.input.pop_front().map_or(-1, i32::from)
}
extern "C" fn c_millis(ctx: *mut u8, out: *mut u64) {
    let f = &mut w(ctx).fake;
    f.ms += 5;
    unsafe { *out = f.ms };
}
extern "C" fn c_time(ctx: *mut u8, out: *mut TimeFields) -> u32 {
    if !w(ctx).clock {
        return 1;
    }
    unsafe { *out = TimeFields { year: 2026, month: 11, day: 24, hour: 1, minute: 2, second: 3 } };
    0
}
extern "C" fn c_ram_map(_: *mut u8, out: *mut RamMap) {
    unsafe { *out = RamMap { ram_pages: RAM_PAGES, extra_first: 0x40_0000, extra_pages: 16 } };
}
extern "C" fn c_ram_window(ctx: *mut u8, phys: u32, len: u32) -> *mut u8 {
    let ram = &mut *w(ctx).fake.ram;
    if phys as usize + len as usize <= ram.len() { unsafe { ram.as_mut_ptr().add(phys as usize) } } else { core::ptr::null_mut() }
}
extern "C" fn c_disk_count(ctx: *mut u8) -> u32 {
    w(ctx).fake.disks.len() as u32
}
extern "C" fn c_sector_size(ctx: *mut u8, unit: u32) -> u32 {
    w(ctx).fake.disks[unit as usize].ss
}
extern "C" fn c_sectors(ctx: *mut u8, unit: u32, out: *mut u64) {
    let d = &w(ctx).fake.disks[unit as usize];
    unsafe { *out = d.data.len() as u64 / u64::from(d.ss) };
}
extern "C" fn c_read(ctx: *mut u8, unit: u32, lo: u32, hi: u32, buf: *mut u8, len: u32) -> u32 {
    let d = &mut w(ctx).fake.disks[unit as usize];
    let at = ((u64::from(hi) << 32 | u64::from(lo)) * u64::from(d.ss)) as usize;
    match d.data.get(at..at + len as usize) {
        Some(s) => unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), buf, len as usize) },
        None => return EIO,
    }
    0
}
extern "C" fn c_write(ctx: *mut u8, unit: u32, lo: u32, hi: u32, buf: *const u8, len: u32) -> u32 {
    let d = &mut w(ctx).fake.disks[unit as usize];
    let at = ((u64::from(hi) << 32 | u64::from(lo)) * u64::from(d.ss)) as usize;
    match d.data.get_mut(at..at + len as usize) {
        Some(s) => unsafe { core::ptr::copy_nonoverlapping(buf, s.as_mut_ptr(), len as usize) },
        None => return EIO,
    }
    0
}
extern "C" fn c_flush(ctx: *mut u8) {
    w(ctx).fake.out.extend_from_slice(b"<flush>");
}
extern "C" fn c_exit(_: *mut u8, _: u32) -> ! {
    unreachable!("a test cannot leave through exit");
}

fn table(world: &mut World) -> DevServices {
    DevServices {
        magic: devsvc::MAGIC,
        version: devsvc::VERSION,
        size: size_of::<DevServices>() as u32,
        reserved: 0,
        ctx: world as *mut World as *mut u8,
        console_put: c_put,
        console_put_arc: c_put_arc,
        console_get: c_get,
        clock_millis: c_millis,
        clock_time: c_time,
        ram_map: c_ram_map,
        ram_window: c_ram_window,
        disk_count: c_disk_count,
        disk_sector_size: c_sector_size,
        disk_sectors: c_sectors,
        disk_read: c_read,
        disk_write: c_write,
        flush_caches: c_flush,
        exit: c_exit,
    }
}

/// The same machine twice: once behind a hand-filled table, once as the platform itself.
fn world_and_stage() -> (Stage, Box<World>) {
    let (st, fake) = machine();
    (st, Box::new(World { fake, clock: true }))
}

#[test]
fn a_disk_image_opens_seeks_and_reads_through_the_table() {
    let (mut st, mut world) = world_and_stage();
    let mut dp = DevPlatform::new(table(&mut world));
    let id = st.open(&mut dp, LOADER, 0).unwrap();
    assert!(id >= 2);
    let mut b = [0u8; 62];
    assert_eq!(st.seek(id, 100, 0), ESUCCESS);
    assert_eq!(st.read(&mut dp, id, &mut b).unwrap(), 62);
    assert_eq!(&b[..], &program()[100..162]);
    assert_eq!(st.seek(id, 99_999, 0), EINVAL);
    assert_eq!(st.close(id), ESUCCESS);
}

#[test]
fn the_cd_and_a_raw_disk_read_through_the_table() {
    let (mut st, mut world) = world_and_stage();
    let mut dp = DevPlatform::new(table(&mut world));
    let raw = st.open(&mut dp, b"scsi(0)disk(1)rdisk(0)partition(0)", 2).unwrap();
    let mut mbr = [0u8; 512];
    assert_eq!(st.read(&mut dp, raw, &mut mbr).unwrap(), 512);
    assert_eq!(&mbr[510..], &[0x55, 0xaa]);
    st.seek(raw, 0, 0);
    assert_eq!(st.write(&mut dp, raw, &[9u8; 4]).unwrap(), 4, "a write goes to the foreign caller's disk");
    assert_eq!(&dp_world(&mut dp).fake.disks[0].data[..4], &[9u8; 4]);
    let cd = st.open(&mut dp, b"scsi(0)cdrom(4)fdisk(0)partition(0)\\mips\\setupldr", 0).unwrap();
    let mut b = [0u8; 16];
    assert_eq!(st.read(&mut dp, cd, &mut b).unwrap(), 16);
    assert_eq!(&b[..], &program()[..16]);
}

fn dp_world(dp: &mut DevPlatform) -> &mut World {
    w(dp.services().ctx)
}

#[test]
fn a_program_loads_into_the_ram_the_table_hands_out() {
    let (mut st, mut world) = world_and_stage();
    let mut dp = DevPlatform::new(table(&mut world));
    let img = st.load(&mut dp, LOADER).unwrap();
    assert_eq!((img.low, img.entry), (0x8060_0000, 0x8060_0010));
    assert_eq!(&dp_world(&mut dp).fake.ram[0x60_0000..0x60_0003], &program()[20 + 56 + 40..][..3]);
    assert!(dp.ram(0xffff_0000, 16).is_none(), "a null window is outside RAM");
}

#[test]
fn console_bytes_and_keys_cross_the_table() {
    let (_, mut world) = world_and_stage();
    world.fake.input.extend(*b"k");
    let mut dp = DevPlatform::new(table(&mut world));
    write!(Out(&mut dp), "a\nb").unwrap();
    dp.put_arc(0x9b);
    dp.put_arc(b'x');
    assert_eq!(dp_world(&mut dp).fake.out, b"a\r\nb\x1b[x");
    assert_eq!((dp.get(), dp.get()), (Some(b'k'), None));
}

#[test]
fn the_clock_gives_time_fields_and_milliseconds() {
    let (mut st, mut world) = world_and_stage();
    world.fake.ms = 12_345;
    let mut dp = DevPlatform::new(table(&mut world));
    let t = *st.time_fields(&mut dp);
    assert_eq!(&t[..7], &[2026, 11, 24, 1, 2, 3, 350]);
    assert_eq!(st.relative_time(&mut dp), 12);
    dp_world(&mut dp).clock = false;
    assert_eq!(&st.time_fields(&mut dp)[..3], &[1996, 1, 1], "no clock reads as the stage's default date");
}

#[test]
fn the_memory_map_comes_from_the_table() {
    let (_, mut world) = world_and_stage();
    let mut dp = DevPlatform::new(table(&mut world));
    assert_eq!(dp.ram_map(), RamMap { ram_pages: RAM_PAGES, extra_first: 0x40_0000, extra_pages: 16 });
}

#[test]
fn flush_caches_and_exit_reach_the_foreign_caller() {
    let (_, mut world) = world_and_stage();
    let mut dp = DevPlatform::new(table(&mut world));
    dp.flush_caches();
    assert_eq!(dp_world(&mut dp).fake.out, b"<flush>");
    for (why, code) in [(Exit::Halt, 0), (Exit::PowerDown, 1), (Exit::Restart, 2), (Exit::Reboot, 3), (Exit::Interactive, 4)] {
        assert_eq!(devsvc::exit_code(why), code);
        assert_eq!(devsvc::exit_reason(code), why);
    }
}

#[test]
fn a_table_is_used_only_with_its_magic_version_and_size() {
    let (_, mut world) = world_and_stage();
    let ok = table(&mut world);
    assert!(ok.valid());
    assert!(!DevServices { magic: 0, ..table(&mut world) }.valid());
    assert!(!DevServices { version: devsvc::VERSION + 1, ..table(&mut world) }.valid());
    assert!(!DevServices { size: ok.size - 1, ..table(&mut world) }.valid(), "a short table lacks entries");
    assert!(DevServices { size: ok.size + 8, ..table(&mut world) }.valid(), "a longer one only adds");
}

/// Filling the table from a Rust `Platform` must change nothing NT can see.
#[test]
fn a_platform_behind_the_table_answers_as_it_does_directly() {
    let (mut st_a, mut direct) = machine();
    let (mut st_b, mut behind) = machine();
    let mut dp = DevPlatform::new(DevServices::for_platform(&mut behind));
    assert!(dp.services().valid());
    let (ia, ib) = (st_a.open(&mut direct, LOADER, 0).unwrap(), st_b.open(&mut dp, LOADER, 0).unwrap());
    assert_eq!(ia, ib);
    let (mut a, mut b) = ([0u8; 5000], [0u8; 5000]);
    assert_eq!(st_a.read(&mut direct, ia, &mut a).unwrap(), st_b.read(&mut dp, ib, &mut b).unwrap());
    assert_eq!(a, b);
    assert_eq!(st_a.time_fields(&mut direct), st_b.time_fields(&mut dp));
    st_a.load(&mut direct, LOADER).unwrap();
    st_b.load(&mut dp, LOADER).unwrap();
    assert_eq!(st_a.mem.list(), st_b.mem.list());
    write!(Out(&mut direct), "x\n").unwrap();
    write!(Out(&mut dp), "x\n").unwrap();
    assert_eq!(direct.out, behind.out);
    assert_eq!(direct.ram_map(), dp.ram_map());
}

/// The table is an ABI: a PROM's thunks and devarc's trampolines both build it. Offsets are in 32-bit words on the
/// o32 target, which `devsvc` asserts at compile time; the host's pointers are wider, so the entries here are
/// counted in pointers.
#[test]
fn the_table_layout_is_fixed() {
    let p = size_of::<usize>();
    assert_eq!(offset_of!(DevServices, magic), 0);
    assert_eq!(offset_of!(DevServices, version), 4);
    assert_eq!(offset_of!(DevServices, size), 8);
    assert_eq!(offset_of!(DevServices, reserved), 12);
    assert_eq!(offset_of!(DevServices, ctx), 16);
    let entries = [
        offset_of!(DevServices, console_put),
        offset_of!(DevServices, console_put_arc),
        offset_of!(DevServices, console_get),
        offset_of!(DevServices, clock_millis),
        offset_of!(DevServices, clock_time),
        offset_of!(DevServices, ram_map),
        offset_of!(DevServices, ram_window),
        offset_of!(DevServices, disk_count),
        offset_of!(DevServices, disk_sector_size),
        offset_of!(DevServices, disk_sectors),
        offset_of!(DevServices, disk_read),
        offset_of!(DevServices, disk_write),
        offset_of!(DevServices, flush_caches),
        offset_of!(DevServices, exit),
    ];
    for (i, at) in entries.iter().enumerate() {
        assert_eq!(*at, 16 + p * (i + 1), "entry {i}");
    }
    assert_eq!(size_of::<DevServices>(), 16 + p * 15);
    assert_eq!((devsvc::MAGIC, devsvc::VERSION), (0x4456_5343, 1));
    assert_eq!((size_of::<RamMap>(), size_of::<TimeFields>()), (12, 12));
    assert_eq!((offset_of!(RamMap, extra_first), offset_of!(RamMap, extra_pages)), (4, 8));
    assert_eq!(offset_of!(TimeFields, second), 10);
}
