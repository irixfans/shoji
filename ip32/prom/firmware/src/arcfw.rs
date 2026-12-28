//! The `arcfw` option: the services the NT ARC layer calls (the PROM's console, SCSI, environment and cache
//! routines) and the call into the layer, the flash segment `arcfw` copied to RAM.

use arcfw::memdesc::Desc;
use arcfw::promsvc::{DiskInfo, DisplayInfo, Services, DECLINED, LOAD_ADDRESS, MAGIC, VERSION};

use crate::config_tree_core::{GetChild, GetPeer, CLASS, CLASS_CONTROLLER, IDENT, IDENT_LENGTH, KEY, PARENT, TYPE};
use crate::flash_segment_find::{find_segment, FLASH_AREA};
use crate::hw::r32;
use crate::regs::{FWV_ENTER_INTERACTIVE, FWV_HALT, FWV_POWER_DOWN, FWV_REBOOT, FWV_RESTART, SPB_FIRMWARE_VECTOR, SPB_GE_VECTOR, SPB_UTLB_VECTOR};
use crate::rt::Global;
use crate::scsi_command_layer::{scsi_command_layer_fn_028c0c, scsi_command_layer_fn_02992c, CDB_READ10};
use crate::scsi_command_layer_regs::U_BLOCK_SIZE;
use crate::scsi_ext::{r32 as ram32, static_addr};

#[path = "../../../../ip27/prom/unpack/src/lzma.rs"]
mod lzma;

const SEGMENT: &[u8] = b"arcfw\0";
const HEADER: usize = 0x40;
/// A packed layer's body is this word, the layer's length and an LZMA stream (lc 1, lp 2, pb 2), made by tools/pack/dualpack.py.
const PACKED: u32 = u32::from_be_bytes(*b"LZMA");
/// The decoder's model, 16 KB below the layer.
const MODEL: u32 = LOAD_ADDRESS - 0x1_0000;

/// The packed layer's bytes, read straight from flash.
struct Flash(*const u8);

impl lzma::Input for Flash {
    #[inline(always)]
    unsafe fn byte(&mut self) -> u32 {
        unsafe {
            let b = *self.0 as u32;
            self.0 = self.0.add(1);
            b
        }
    }
}
/// The component types the SCSI scan gives disk and CD-ROM controllers.
const TYPE_DISK_CONTROLLER: u32 = 0xf;
const TYPE_CDROM_CONTROLLER: u32 = 0x11;
/// Partition 10 is the whole volume; the unit is opened without reading it.
const WHOLE_DISK: u32 = 10;
const MAX_DISKS: usize = 8;

#[unsafe(link_section = ".bss.late")]
static SERVICES: Global<Option<Services>> = Global::new(None);
#[unsafe(link_section = ".bss.late")]
static EXITS: Global<[u32; 5]> = Global::new([0; 5]);
#[unsafe(link_section = ".bss.late")]
static DISKS: Global<[Option<DiskInfo>; MAX_DISKS]> = Global::new([None; MAX_DISKS]);
static SCANNED: Global<bool> = Global::new(false);

extern "C" fn console_write(buf: *const u8, n: u32) {
    let mut done = 0u32;
    crate::arcs_io::write(1, buf as usize as u32, n, &mut done as *mut u32 as usize as u32);
}

extern "C" fn console_read() -> i32 {
    if crate::arcs_io::GetReadStatus(0) != 0 {
        return -1;
    }
    let (mut byte, mut got) = (0u8, 0u32);
    let rc = crate::arcs_io::read(0, core::ptr::addr_of_mut!(byte) as usize as u32, 1, core::ptr::addr_of_mut!(got) as usize as u32);
    if rc != 0 || got == 0 { -1 } else { i32::from(byte) }
}

extern "C" fn console_is_display() -> u32 {
    u32::from(crate::console_open::console_is_display())
}

extern "C" fn getenv(name: *const u8) -> *const u8 {
    crate::env_core::getenv(name)
}

extern "C" fn env_count() -> u32 {
    crate::env_core::ext::strtab_count(*crate::env_core::ENV_TABLE_PTR.get())
}

extern "C" fn env_entry(i: u32) -> *const u8 {
    crate::env_core::ext::strtab_entry(*crate::env_core::ENV_TABLE_PTR.get(), i)
}

extern "C" fn setenv(name: *const u8, value: *const u8) -> u32 {
    // NT's names are not among SGI's, and a normal set would keep them in RAM only
    crate::env_core::env_set(name, value, crate::env_core::MODE_KEEP_UNKNOWN) as u32
}

fn copy_ident(node: u32, out: &mut [u8; 40]) {
    let len = r32(node + IDENT_LENGTH).min(39) as usize;
    let at = r32(node + IDENT) as usize as *const u8;
    for (i, b) in out.iter_mut().enumerate().take(len) {
        *b = unsafe { *at.add(i) };
    }
}

/// The disk and CD-ROM controllers of the PROM's configuration tree: the adapter's key is the SCSI
/// controller number and the controller's the target.
fn scan(node: u32) {
    let mut node = node;
    while node != 0 {
        let ty = r32(node + TYPE);
        if r32(node + CLASS) == CLASS_CONTROLLER && (ty == TYPE_DISK_CONTROLLER || ty == TYPE_CDROM_CONTROLLER) {
            let (controller, target) = (r32(r32(node + PARENT) + KEY), r32(node + KEY));
            if let Some(slot) = DISKS.get().iter_mut().find(|d| d.is_none()) {
                let mut info = DiskInfo { controller, target, kind: if ty == TYPE_CDROM_CONTROLLER { 5 } else { 0 }, unit: 0, block_size: 0, blocks: 0, id: [0; 40] };
                copy_ident(node, &mut info.id);
                *slot = Some(info);
            }
        }
        scan(GetChild(node));
        node = GetPeer(node);
    }
}

/// Open each disk the tree names as the PROM's own `dksc` driver does (inquiry, ready, block size), without
/// requiring an SGI volume header, and ask for its capacity.
fn open_disks() {
    scan(GetChild(0));
    for slot in DISKS.get().iter_mut() {
        let Some(d) = slot else { continue };
        *crate::scsi_glue::DISK_ERROR.get() = 0;
        let device = WHOLE_DISK | d.target << 5 | d.controller << 9;
        crate::disk_dksc::disk_dksc_fn_0278fc(device, 0, 4);
        let unit = ram32(crate::disk_dksc::unit_slot(d.controller, d.target));
        if *crate::scsi_glue::DISK_ERROR.get() != 0 || unit == 0 {
            *slot = None;
            continue;
        }
        d.unit = unit;
        d.block_size = ram32(unit + U_BLOCK_SIZE);
        d.blocks = scsi_command_layer_fn_02992c(unit);
    }
}

extern "C" fn disk_count() -> u32 {
    if !*SCANNED.get() {
        *SCANNED.get() = true;
        open_disks();
    }
    DISKS.get().iter().filter(|d| d.is_some()).count() as u32
}

extern "C" fn disk_info(i: u32, out: *mut DiskInfo) -> u32 {
    match DISKS.get().iter().flatten().nth(i as usize) {
        Some(d) => {
            unsafe { *out = *d };
            0
        }
        None => 1,
    }
}

extern "C" fn disk_read(unit: u32, lba: u32, buf: *mut u8, blocks: u32) -> u32 {
    u32::from(scsi_command_layer_fn_028c0c(unit, buf as usize as u32, lba, blocks, static_addr(&CDB_READ10)) == 0)
}

extern "C" fn display(out: *mut DisplayInfo) -> u32 {
    if !crate::console_open::console_is_display() {
        crate::gbe_display::bring_up_display();
    }
    unsafe {
        *out = DisplayInfo {
            width: u32::from(*crate::gbe_display::WIDTH.get()),
            height: u32::from(*crate::gbe_display::HEIGHT.get()),
            list_phys: crate::gbe_display_regs::FRM_LIST,
        };
    }
    0
}

extern "C" fn quiesce_scsi() {
    for n in 0..2 {
        let adapter = crate::scsi_adaptec::adapter(n);
        if adapter != 0 {
            let base = ram32(adapter + crate::scsi_adaptec_regs::A_BASE);
            crate::scsi_adaptec_ext::adp_write_u8(base + crate::scsi_adaptec_regs::HCNTRL, 0x05);
        }
    }
}

extern "C" fn memory_region(index: u32, out: *mut Desc) -> u32 {
    match crate::memory_descriptors::descriptor_at(index) {
        Some([typ, base, pages]) => {
            unsafe { *out = Desc { typ, base, pages } };
            0
        }
        None => 1,
    }
}

extern "C" fn flush_caches() {
    crate::cpu::flush_all();
}

extern "C" fn exit(why: u32) -> ! {
    let routine = EXITS.get()[(why as usize).min(4)];
    let f: extern "C" fn() -> ! = unsafe { core::mem::transmute(routine as usize) };
    f()
}

/// Start System under the option: ask the layer to boot the NT system the boot variables or the disks
/// name. Answers `DECLINED` (the PROM goes on with its own candidates) when the image has no layer or
/// the layer finds nothing to start, else what the loader it ran returned.
pub fn start() -> u32 {
    let seg = find_segment(&FLASH_AREA, SEGMENT.as_ptr(), core::ptr::null());
    if seg.is_null() {
        return DECLINED;
    }
    // the layer replaces the parameter block, so keep what it must hand back
    let vector = r32(SPB_FIRMWARE_VECTOR);
    for (slot, offset) in EXITS.get().iter_mut().zip([FWV_HALT, FWV_POWER_DOWN, FWV_RESTART, FWV_REBOOT, FWV_ENTER_INTERACTIVE]) {
        *slot = r32(vector + offset);
    }
    *SERVICES.get() = Some(Services {
        magic: MAGIC,
        version: VERSION,
        general_vector: r32(SPB_GE_VECTOR),
        utlb_vector: r32(SPB_UTLB_VECTOR),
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
    });
    let svc = SERVICES.get().as_ref().expect("just set") as *const Services;
    // run it from RAM like the PROM's own code: the layer is linked for no flash address
    let length = r32(seg as usize as u32 + 12) as usize - HEADER;
    let body = unsafe { seg.add(HEADER) };
    if r32(body as usize as u32) == PACKED {
        let raw = r32(body as usize as u32 + 4) as usize;
        if !unsafe { lzma::decode::<_, 1, 2, 2>(Flash(body.add(8)), LOAD_ADDRESS as usize as *mut u8, raw, MODEL as usize as *mut u16) } {
            return DECLINED;
        }
    } else {
        unsafe { core::ptr::copy_nonoverlapping(body, LOAD_ADDRESS as usize as *mut u8, length) };
    }
    let entry: extern "C" fn(*const Services) -> u32 = unsafe { core::mem::transmute(LOAD_ADDRESS as usize) };
    entry(svc)
}
