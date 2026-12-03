//! The device-services table: what the ARC layer asks of the machine below it (console, clock, memory map, disks).
//! The layer is an o32 program because NT is, so the table is plain C: devarc's drivers fill it today, and a 64-bit
//! PROM's drivers will through o32-callable thunks. Both sides include this file. The layout is an ABI, fixed by
//! the tests and, on the o32 target, by the assertions below.
use core::mem::size_of;

use crate::disk::Disk;
use crate::stage::{Exit, Platform, Time};
use crate::status::*;

/// `"DVSC"`, checked by the layer before it uses the table.
pub const MAGIC: u32 = 0x4456_5343;
pub const VERSION: u32 = 1;

/// The calendar time, as the stage's `Time`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeFields {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// The RAM the machine has, in 4 KiB pages: the first block from address 0 and, for a machine with more, a second
/// block far above it on another node (`extra_pages` 0 for none).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RamMap {
    pub ram_pages: u32,
    pub extra_first: u32,
    pub extra_pages: u32,
}

/// Every entry takes `ctx` first. 64-bit values go by pointer or as a low and a high word, so no entry depends on how
/// an o32 or n64 caller passes a 64-bit argument. Disk units are numbered `0..disk_count()`. Statuses are ARC's
/// (`status.rs`), 0 for success.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DevServices {
    pub magic: u32,
    pub version: u32,
    /// `size_of::<DevServices>()` of the table's builder: a layer built against a longer table refuses a shorter one.
    pub size: u32,
    pub reserved: u32,
    /// The caller's own state, handed back to every entry.
    pub ctx: *mut u8,
    /// A byte to the console, as is.
    pub console_put: extern "C" fn(ctx: *mut u8, b: u32),
    /// A byte to an ARC console: 8-bit CSI (0x9b) becomes `ESC [` on a serial terminal.
    pub console_put_arc: extern "C" fn(ctx: *mut u8, b: u32),
    /// A console byte, or -1 when none is waiting.
    pub console_get: extern "C" fn(ctx: *mut u8) -> i32,
    /// Milliseconds since the layer started; must not wrap during a boot.
    pub clock_millis: extern "C" fn(ctx: *mut u8, out: *mut u64),
    /// The calendar time; nonzero when the machine has no clock.
    pub clock_time: extern "C" fn(ctx: *mut u8, out: *mut TimeFields) -> u32,
    pub ram_map: extern "C" fn(ctx: *mut u8, out: *mut RamMap),
    /// Writable RAM at a physical address for a program load; null outside RAM.
    pub ram_window: extern "C" fn(ctx: *mut u8, phys: u32, len: u32) -> *mut u8,
    pub disk_count: extern "C" fn(ctx: *mut u8) -> u32,
    pub disk_sector_size: extern "C" fn(ctx: *mut u8, unit: u32) -> u32,
    pub disk_sectors: extern "C" fn(ctx: *mut u8, unit: u32, out: *mut u64),
    /// `len` bytes, a whole number of sectors, from sector `lba_hi:lba_lo`.
    pub disk_read: extern "C" fn(ctx: *mut u8, unit: u32, lba_lo: u32, lba_hi: u32, buf: *mut u8, len: u32) -> u32,
    pub disk_write: extern "C" fn(ctx: *mut u8, unit: u32, lba_lo: u32, lba_hi: u32, buf: *const u8, len: u32) -> u32,
    pub flush_caches: extern "C" fn(ctx: *mut u8),
    /// Leave through the machine: 0 halt, 1 power down, 2 restart, 3 reboot, 4 interactive mode.
    pub exit: extern "C" fn(ctx: *mut u8, why: u32) -> !,
}

// The o32 layout, where every pointer is 32 bits: a change here changes the ABI and needs a new VERSION.
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(offset_of!(DevServices, ctx) == 16);
    assert!(offset_of!(DevServices, console_put) == 20);
    assert!(offset_of!(DevServices, ram_map) == 40);
    assert!(offset_of!(DevServices, disk_read) == 60);
    assert!(offset_of!(DevServices, exit) == 72);
    assert!(size_of::<DevServices>() == 76);
};

impl DevServices {
    /// Whether this is a table of this version, long enough to hold every entry.
    pub fn valid(&self) -> bool {
        self.magic == MAGIC && self.version == VERSION && self.size as usize >= size_of::<DevServices>()
    }

    /// A table whose entries call `p`'s `Platform` methods: how devarc's drivers fill it. `p` must outlive the table.
    pub fn for_platform<P: Platform>(p: &mut P) -> DevServices {
        DevServices {
            magic: MAGIC,
            version: VERSION,
            size: size_of::<DevServices>() as u32,
            reserved: 0,
            ctx: p as *mut P as *mut u8,
            console_put: tramp::put::<P>,
            console_put_arc: tramp::put_arc::<P>,
            console_get: tramp::get::<P>,
            clock_millis: tramp::millis::<P>,
            clock_time: tramp::time::<P>,
            ram_map: tramp::ram_map::<P>,
            ram_window: tramp::ram_window::<P>,
            disk_count: tramp::disk_count::<P>,
            disk_sector_size: tramp::sector_size::<P>,
            disk_sectors: tramp::sectors::<P>,
            disk_read: tramp::read::<P>,
            disk_write: tramp::write::<P>,
            flush_caches: tramp::flush::<P>,
            exit: tramp::exit::<P>,
        }
    }
}

pub fn exit_code(why: Exit) -> u32 {
    match why {
        Exit::Halt => 0,
        Exit::PowerDown => 1,
        Exit::Restart => 2,
        Exit::Reboot => 3,
        Exit::Interactive => 4,
    }
}

pub fn exit_reason(code: u32) -> Exit {
    match code {
        1 => Exit::PowerDown,
        2 => Exit::Restart,
        3 => Exit::Reboot,
        4 => Exit::Interactive,
        _ => Exit::Halt,
    }
}

/// The entries `for_platform` fills in: C functions over a `Platform` behind `ctx`.
mod tramp {
    use super::*;

    fn p<'a, P>(ctx: *mut u8) -> &'a mut P {
        unsafe { &mut *(ctx as *mut P) }
    }
    pub extern "C" fn put<P: Platform>(ctx: *mut u8, b: u32) {
        p::<P>(ctx).put(b as u8);
    }
    pub extern "C" fn put_arc<P: Platform>(ctx: *mut u8, b: u32) {
        p::<P>(ctx).put_arc(b as u8);
    }
    pub extern "C" fn get<P: Platform>(ctx: *mut u8) -> i32 {
        p::<P>(ctx).get().map_or(-1, i32::from)
    }
    pub extern "C" fn millis<P: Platform>(ctx: *mut u8, out: *mut u64) {
        unsafe { *out = p::<P>(ctx).millis() };
    }
    pub extern "C" fn time<P: Platform>(ctx: *mut u8, out: *mut TimeFields) -> u32 {
        match p::<P>(ctx).rtc() {
            Some(t) => {
                unsafe { *out = TimeFields { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, second: t.second } };
                0
            }
            None => 1,
        }
    }
    pub extern "C" fn ram_map<P: Platform>(ctx: *mut u8, out: *mut RamMap) {
        unsafe { *out = p::<P>(ctx).ram_map() };
    }
    pub extern "C" fn ram_window<P: Platform>(ctx: *mut u8, phys: u32, len: u32) -> *mut u8 {
        p::<P>(ctx).ram(phys, len).map_or(core::ptr::null_mut(), |s| s.as_mut_ptr())
    }
    pub extern "C" fn disk_count<P: Platform>(ctx: *mut u8) -> u32 {
        p::<P>(ctx).ndisks() as u32
    }
    pub extern "C" fn sector_size<P: Platform>(ctx: *mut u8, unit: u32) -> u32 {
        p::<P>(ctx).disk(unit as usize).sector_size()
    }
    pub extern "C" fn sectors<P: Platform>(ctx: *mut u8, unit: u32, out: *mut u64) {
        unsafe { *out = p::<P>(ctx).disk(unit as usize).sectors() };
    }
    pub extern "C" fn read<P: Platform>(ctx: *mut u8, unit: u32, lo: u32, hi: u32, buf: *mut u8, len: u32) -> u32 {
        let b = unsafe { core::slice::from_raw_parts_mut(buf, len as usize) };
        p::<P>(ctx).disk(unit as usize).read(u64::from(hi) << 32 | u64::from(lo), b).err().unwrap_or(0)
    }
    pub extern "C" fn write<P: Platform>(ctx: *mut u8, unit: u32, lo: u32, hi: u32, buf: *const u8, len: u32) -> u32 {
        let b = unsafe { core::slice::from_raw_parts(buf, len as usize) };
        p::<P>(ctx).disk(unit as usize).write(u64::from(hi) << 32 | u64::from(lo), b).err().unwrap_or(0)
    }
    pub extern "C" fn flush<P: Platform>(ctx: *mut u8) {
        p::<P>(ctx).flush_caches();
    }
    pub extern "C" fn exit<P: Platform>(ctx: *mut u8, why: u32) -> ! {
        p::<P>(ctx).exit(exit_reason(why))
    }
}

/// How many disks the layer will address through a table.
pub const MAX_DISKS: usize = 16;

/// A disk behind the table, named by unit. Valid for the `DevPlatform` that handed it out.
#[derive(Clone, Copy)]
struct DevDisk {
    svc: *const DevServices,
    unit: u32,
}

impl DevDisk {
    const NONE: DevDisk = DevDisk { svc: core::ptr::null(), unit: 0 };
    fn svc(&self) -> &DevServices {
        unsafe { &*self.svc }
    }
}

impl Disk for DevDisk {
    fn sector_size(&self) -> u32 {
        (self.svc().disk_sector_size)(self.svc().ctx, self.unit)
    }
    fn sectors(&self) -> u64 {
        let mut n = 0u64;
        (self.svc().disk_sectors)(self.svc().ctx, self.unit, &mut n);
        n
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), u32> {
        let s = self.svc();
        match (s.disk_read)(s.ctx, self.unit, lba as u32, (lba >> 32) as u32, buf.as_mut_ptr(), buf.len() as u32) {
            0 => Ok(()),
            e => Err(e),
        }
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), u32> {
        let s = self.svc();
        match (s.disk_write)(s.ctx, self.unit, lba as u32, (lba >> 32) as u32, buf.as_ptr(), buf.len() as u32) {
            0 => Ok(()),
            e => Err(e),
        }
    }
}

/// The stage's `Platform` over a table: every machine fact the stage reads goes through the table's entries.
pub struct DevPlatform {
    svc: DevServices,
    disks: [DevDisk; MAX_DISKS],
}

impl DevPlatform {
    pub fn new(svc: DevServices) -> DevPlatform {
        DevPlatform { svc, disks: [DevDisk::NONE; MAX_DISKS] }
    }

    pub fn services(&self) -> &DevServices {
        &self.svc
    }
}

impl Platform for DevPlatform {
    fn put(&mut self, b: u8) {
        (self.svc.console_put)(self.svc.ctx, u32::from(b));
    }
    fn put_arc(&mut self, b: u8) {
        (self.svc.console_put_arc)(self.svc.ctx, u32::from(b));
    }
    fn get(&mut self) -> Option<u8> {
        let c = (self.svc.console_get)(self.svc.ctx);
        (c >= 0).then_some(c as u8)
    }
    fn millis(&mut self) -> u64 {
        let mut ms = 0u64;
        (self.svc.clock_millis)(self.svc.ctx, &mut ms);
        ms
    }
    fn rtc(&mut self) -> Option<Time> {
        let mut t = TimeFields { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0 };
        ((self.svc.clock_time)(self.svc.ctx, &mut t) == ESUCCESS).then_some(Time { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, second: t.second })
    }
    fn ram_map(&mut self) -> RamMap {
        let mut m = RamMap { ram_pages: 0, extra_first: 0, extra_pages: 0 };
        (self.svc.ram_map)(self.svc.ctx, &mut m);
        m
    }
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        let p = (self.svc.ram_window)(self.svc.ctx, phys, len);
        (!p.is_null()).then(|| unsafe { core::slice::from_raw_parts_mut(p, len as usize) })
    }
    fn ndisks(&self) -> usize {
        (self.svc.disk_count)(self.svc.ctx) as usize
    }
    fn disk(&mut self, i: usize) -> &mut dyn Disk {
        let svc: *const DevServices = &self.svc;
        let d = &mut self.disks[i];
        *d = DevDisk { svc, unit: i as u32 };
        d
    }
    fn flush_caches(&mut self) {
        (self.svc.flush_caches)(self.svc.ctx);
    }
    fn exit(&mut self, why: Exit) -> ! {
        (self.svc.exit)(self.svc.ctx, exit_code(why))
    }
}
