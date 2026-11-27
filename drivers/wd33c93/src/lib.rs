//! ScsiPort miniport for the WD33C93A behind the Indy's HPC3. The controller
//! logic is in `wd33c93` and `hpc3`; this crate is the NT glue: the entry points ScsiPort calls,
//! the register window, and the SRB to request mapping.
//!
//! Cache handling for data buffers: ScsiPort has the HAL write back and invalidate
//! the buffer once, before the request starts, and does nothing after it (observed
//! on iris), so a read whose buffer shares a cache line with other data goes through
//! the bounce buffer. The descriptor chain and the bounce buffer live in the uncached
//! extension, so they need no flush.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;

use hpc3::dma::{self, Desc};
use hpc3::{Layout, Regs};
use mmio::Block;
use wd33c93::controller::{Completion, Config, Controller, Dir, Failure, Irq, Request};
use nt_bindings::scsiport as sp;

mod abi;

/// Physical windows the miniport maps, in access-range order: the WD33C93A
/// and the HPC3 SCSI channel. GIO_MISC is the HAL's.
const WINDOWS: [(u32, u32); 2] = [(0x1fbc_4000, 0x400), (0x1fb9_0000, 0x2000)];

/// What the configuration tree and HAL provide through `HwContext`. The
/// Windy HAL design owns these; DriverEntry fills in channel 0 of an Indy.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HalContext {
    pub irq_level: u32,
    pub irq_vector: u32,
}

const INDY: HalContext = HalContext { irq_level: 0, irq_vector: 1 };

/// Longest transfer one request may carry and the most physical breaks in
/// it: 64 KiB is at most 17 page runs, plus the final descriptor.
const MAX_TRANSFER: u32 = 64 * 1024;
const MAX_BREAKS: u32 = 17;
const CHAIN_DESCS: usize = 64;
/// The R4400SC's secondary line, the longest on an Indy: a read not aligned to it is bounced, since the CPU
/// can refill or dirty a line the buffer shares while the DMA runs.
const LINE: u32 = 128;

/// The two register windows, mapped by ScsiPort. `Layout` offsets are from
/// the HPC3 block, so the window is chosen by range and rebased.
struct NtBackend {
    chip: *mut u8,
    chan: *mut u8,
}

impl NtBackend {
    fn at(&self, off: u32) -> *mut u8 {
        let (w, base) = if off >= 0x44000 { (self.chip, 0x44000) } else { (self.chan, 0x10000) };
        unsafe { w.add((off - base) as usize) }
    }
}

impl Block for NtBackend {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { sp::ScsiPortReadRegisterUchar(self.at(off)) }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { sp::ScsiPortWriteRegisterUchar(self.at(off), v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { sp::ScsiPortReadRegisterUlong(self.at(off).cast()) }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { sp::ScsiPortWriteRegisterUlong(self.at(off).cast(), v) }
    }
    fn sync(&mut self) {
        // the ScsiPort register accessors are uncached accesses; stores stay in order
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
    fn stall_us(&mut self, us: u32) {
        unsafe { sp::ScsiPortStallExecution(us) }
    }
}

#[repr(C)]
pub struct DevExt {
    ctl: MaybeUninit<Controller<NtBackend>>,
    chain: *mut Desc,
    chain_phys: u32,
    bounce: *mut u8,
    bounced: bool,
    cur: *mut sp::SCSI_REQUEST_BLOCK,
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> i32 {
    let mut hw: sp::HW_INITIALIZATION_DATA = core::mem::zeroed();
    hw.HwInitializationDataSize = size_of::<sp::HW_INITIALIZATION_DATA>() as u32;
    hw.AdapterInterfaceType = sp::_INTERFACE_TYPE_Internal;
    hw.HwInitialize = Some(hw_initialize);
    hw.HwStartIo = Some(hw_start_io);
    hw.HwInterrupt = Some(hw_interrupt);
    hw.HwFindAdapter = Some(hw_find_adapter);
    hw.HwResetBus = Some(hw_reset_bus);
    hw.DeviceExtensionSize = size_of::<DevExt>() as u32;
    hw.NumberOfAccessRanges = WINDOWS.len() as u32;
    hw.MapBuffers = 1;
    hw.NeedPhysicalAddresses = 1;
    let mut ctx = INDY;
    sp::ScsiPortInitialize(driver, registry, &mut hw, (&mut ctx as *mut HalContext).cast()) as i32
}

unsafe extern "C" fn hw_find_adapter(
    ext: sp::PVOID,
    context: sp::PVOID,
    _bus_info: sp::PVOID,
    _args: sp::PCHAR,
    cfg: *mut sp::PORT_CONFIGURATION_INFORMATION,
    again: sp::PBOOLEAN,
) -> u32 {
    *again = 0;
    let ctx = *(context as *const HalContext);
    let c = &mut *cfg;
    let ranges = (*c.AccessRanges).as_mut_ptr();
    let mut bases = [ptr::null_mut::<u8>(); 2];
    for (i, &(start, len)) in WINDOWS.iter().enumerate() {
        // the configuration tree's range wins; the Indy's fills a missing one
        let ar = &mut *ranges.add(i);
        if ar.RangeLength == 0 {
            ar.RangeStart = abi::phys(start);
            ar.RangeLength = len;
        }
        let b = sp::ScsiPortGetDeviceBase(ext, c.AdapterInterfaceType, c.SystemIoBusNumber, ar.RangeStart, ar.RangeLength, 0);
        if b.is_null() {
            return sp::SP_RETURN_ERROR;
        }
        bases[i] = b.cast();
    }
    c.BusInterruptLevel = ctx.irq_level;
    c.BusInterruptVector = ctx.irq_vector;
    c.InterruptMode = sp::_KINTERRUPT_MODE_LevelSensitive;
    c.MaximumTransferLength = MAX_TRANSFER;
    c.NumberOfPhysicalBreaks = MAX_BREAKS;
    c.AlignmentMask = 0;
    c.NumberOfBuses = 1;
    c.InitiatorBusId[0] = Config::INDY.host_id as i8;
    c.MaximumNumberOfTargets = 8;
    c.ScatterGather = 1;
    c.Master = 1;
    c.Dma32BitAddresses = 1;
    c.MapBuffers = 1;
    c.NeedPhysicalAddresses = 1;

    // the port sizes the adapter's common buffer from the fields above
    let chain = sp::ScsiPortGetUncachedExtension(ext, cfg, (CHAIN_DESCS * size_of::<Desc>()) as u32 + MAX_TRANSFER);
    if chain.is_null() {
        return sp::SP_RETURN_ERROR;
    }
    let mut len = 0u32;
    let pa = sp::ScsiPortGetPhysicalAddress(ext, ptr::null_mut(), chain, &mut len);
    if abi::high(pa) != 0 {
        return sp::SP_RETURN_ERROR;
    }

    let regs = Regs::new(NtBackend { chip: bases[0], chan: bases[1] }, Layout::SCSI0);
    let d = &mut *(ext as *mut DevExt);
    d.ctl = MaybeUninit::new(Controller::new(regs, Config::INDY));
    d.chain = chain.cast();
    d.chain_phys = abi::low(pa);
    d.bounce = chain.cast::<u8>().add(CHAIN_DESCS * size_of::<Desc>());
    d.bounced = false;
    d.cur = ptr::null_mut();
    sp::SP_RETURN_FOUND
}

unsafe fn ext<'a>(p: sp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

unsafe extern "C" fn hw_initialize(e: sp::PVOID) -> sp::BOOLEAN {
    ext(e).ctl.assume_init_mut().init().is_ok() as sp::BOOLEAN
}

unsafe extern "C" fn hw_reset_bus(e: sp::PVOID, _path: u32) -> sp::BOOLEAN {
    let d = ext(e);
    let (lost, r) = d.ctl.assume_init_mut().reset();
    if let Some(c) = lost {
        complete(e, c);
    }
    sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_ResetDetected, e);
    r.is_ok() as sp::BOOLEAN
}

/// Iterator over the physically contiguous runs of an SRB's data buffer.
struct Runs {
    e: sp::PVOID,
    srb: *mut sp::SCSI_REQUEST_BLOCK,
    va: *mut u8,
    left: u32,
    bad: bool,
}

impl Iterator for Runs {
    type Item = (u32, u32);
    fn next(&mut self) -> Option<(u32, u32)> {
        if self.left == 0 {
            return None;
        }
        let mut n = 0u32;
        let pa = unsafe { sp::ScsiPortGetPhysicalAddress(self.e, self.srb, self.va.cast(), &mut n) };
        let n = n.min(self.left);
        if n == 0 || abi::high(pa) != 0 {
            self.bad = true;
            return None;
        }
        self.va = unsafe { self.va.add(n as usize) };
        self.left -= n;
        Some((abi::low(pa), n))
    }
}

unsafe fn finish(e: sp::PVOID, srb: *mut sp::SCSI_REQUEST_BLOCK, status: u32) {
    (*srb).SrbStatus = status as u8;
    ext(e).cur = ptr::null_mut();
    sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_RequestComplete, e, srb);
    sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_NextRequest, e);
}

unsafe extern "C" fn hw_start_io(e: sp::PVOID, srb: sp::PSCSI_REQUEST_BLOCK) -> sp::BOOLEAN {
    let d = ext(e);
    let s = &mut *srb;
    match s.Function as u32 {
        sp::SRB_FUNCTION_EXECUTE_SCSI => {}
        sp::SRB_FUNCTION_RESET_BUS => {
            hw_reset_bus(e, 0);
            finish(e, srb, sp::SRB_STATUS_SUCCESS);
            return 1;
        }
        sp::SRB_FUNCTION_SHUTDOWN | sp::SRB_FUNCTION_FLUSH => {
            finish(e, srb, sp::SRB_STATUS_SUCCESS);
            return 1;
        }
        _ => {
            finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
            return 1;
        }
    }
    if s.CdbLength == 0 || s.CdbLength > 12 || s.PathId != 0 || s.TargetId > 7 {
        finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
        return 1;
    }
    let dir = if s.SrbFlags & sp::SRB_FLAGS_DATA_IN != 0 {
        Dir::In
    } else if s.SrbFlags & sp::SRB_FLAGS_DATA_OUT != 0 {
        Dir::Out
    } else {
        Dir::None
    };
    let len = if dir == Dir::None { 0 } else { s.DataTransferLength };
    if len > MAX_TRANSFER {
        finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
        return 1;
    }
    d.bounced = len > 0 && dir == Dir::In && (s.DataBuffer as u32 | len) & (LINE - 1) != 0;
    if len > 0 {
        let mut runs = if d.bounced {
            Runs { e, srb: ptr::null_mut(), va: d.bounce, left: len, bad: false }
        } else {
            Runs { e, srb, va: s.DataBuffer.cast(), left: len, bad: false }
        };
        let chain = core::slice::from_raw_parts_mut(d.chain, CHAIN_DESCS);
        let built = dma::build(chain, d.chain_phys, &mut runs);
        if built.is_err() || runs.bad {
            finish(e, srb, sp::SRB_STATUS_ERROR);
            return 1;
        }
    }
    let mut cdb = [0u8; 12];
    for (d, &b) in cdb.iter_mut().zip(s.Cdb.iter()).take(s.CdbLength as usize) {
        *d = b;
    }
    let req = Request { target: s.TargetId, lun: s.Lun, cdb, cdb_len: s.CdbLength, dir, len };
    d.cur = srb;
    if d.ctl.assume_init_mut().start(&req, d.chain_phys).is_err() {
        d.cur = ptr::null_mut();
        finish(e, srb, sp::SRB_STATUS_BUSY);
    }
    1
}

unsafe extern "C" fn hw_interrupt(e: sp::PVOID) -> sp::BOOLEAN {
    match ext(e).ctl.assume_init_mut().interrupt() {
        Irq::NotMine => 0,
        Irq::Handled(c) => {
            if let Some(c) = c {
                complete(e, c);
            }
            1
        }
    }
}

unsafe fn complete(e: sp::PVOID, c: Completion) {
    let srb = ext(e).cur;
    if srb.is_null() {
        return;
    }
    let s = &mut *srb;
    s.ScsiStatus = c.scsi_status;
    let d = ext(e);
    if d.bounced {
        d.bounced = false;
        ptr::copy_nonoverlapping(d.bounce, s.DataBuffer.cast::<u8>(), c.transferred.min(s.DataTransferLength) as usize);
    }
    let status = match c.result {
        Ok(()) if c.scsi_status != sp::SCSISTAT_GOOD as u8 => sp::SRB_STATUS_ERROR,
        Ok(()) if c.transferred < s.DataTransferLength => {
            s.DataTransferLength = c.transferred;
            sp::SRB_STATUS_DATA_OVERRUN
        }
        Ok(()) => sp::SRB_STATUS_SUCCESS,
        Err(Failure::SelectionTimeout) => sp::SRB_STATUS_SELECTION_TIMEOUT,
        Err(Failure::BusFree) => sp::SRB_STATUS_UNEXPECTED_BUS_FREE,
        Err(Failure::Phase(_)) => sp::SRB_STATUS_PHASE_SEQUENCE_FAILURE,
        Err(Failure::Reset) => sp::SRB_STATUS_BUS_RESET,
    };
    finish(e, srb, status);
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<sp::SCSI_REQUEST_BLOCK>() == 64);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, SrbFlags) == 12);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, DataBuffer) == 24);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, NextSrb) == 32);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, Cdb) == 48);
    assert!(size_of::<sp::PORT_CONFIGURATION_INFORMATION>() == 136);
    assert!(core::mem::offset_of!(sp::PORT_CONFIGURATION_INFORMATION, AccessRanges) == 56);
    assert!(core::mem::offset_of!(sp::PORT_CONFIGURATION_INFORMATION, Master) == 74);
    assert!(core::mem::offset_of!(sp::PORT_CONFIGURATION_INFORMATION, MaximumNumberOfTargets) == 89);
    assert!(core::mem::offset_of!(sp::PORT_CONFIGURATION_INFORMATION, SrbExtensionSize) == 132);
    assert!(size_of::<sp::HW_INITIALIZATION_DATA>() == 76);
    assert!(core::mem::offset_of!(sp::HW_INITIALIZATION_DATA, HwStartIo) == 12);
    assert!(core::mem::offset_of!(sp::HW_INITIALIZATION_DATA, MapBuffers) == 56);
    assert!(size_of::<sp::ACCESS_RANGE>() == 16);
};
