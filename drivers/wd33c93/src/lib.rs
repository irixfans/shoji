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
use core::sync::atomic::{AtomicU32, Ordering};

use hpc3::dma::{self, Desc};
use hpc3::{Layout, Regs};
use mmio::Block;
use wd33c93::commonbuf::{self, BOUNCE_DUMP, BOUNCE_FULL, CHAIN_ALIGN};
use wd33c93::controller::{Completion, Config, Controller, Dir, Failure, Irq, Request};
use nt_bindings::scsiport as sp;

mod abi;

/// The channels `hw_find_adapter` has handed out, bit n for channel n.
static CLAIMED: AtomicU32 = AtomicU32::new(0);

/// Longest transfer one request may carry and the most physical breaks in
/// it: 64 KiB is at most 17 page runs, plus the final descriptor.
const MAX_TRANSFER: u32 = BOUNCE_FULL;
const MAX_BREAKS: u32 = 17;
const CHAIN_DESCS: usize = 64;
/// The R4400SC's secondary line, the longest on an Indy: a read not aligned to it is bounced, since the CPU
/// can refill or dirty a line the buffer shares while the DMA runs.
const LINE: u32 = 128;

/// The two register windows, mapped by ScsiPort. `Layout` offsets are from
/// the HPC3 block, so the window is chosen by range and rebased onto the channel's own layout.
struct NtBackend {
    chip: *mut u8,
    chan: *mut u8,
    layout: Layout,
}

impl NtBackend {
    fn at(&self, off: u32) -> *mut u8 {
        let (w, base) = if off >= self.layout.wd { (self.chip, self.layout.wd) } else { (self.chan, self.layout.dma) };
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
    bounce_len: u32,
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
    hw.NumberOfAccessRanges = 2;
    hw.MapBuffers = 1;
    hw.NeedPhysicalAddresses = 1;
    sp::ScsiPortInitialize(driver, registry, &mut hw, ptr::null_mut()) as i32
}

unsafe extern "C" fn hw_find_adapter(
    ext: sp::PVOID,
    _context: sp::PVOID,
    _bus_info: sp::PVOID,
    _args: sp::PCHAR,
    cfg: *mut sp::PORT_CONFIGURATION_INFORMATION,
    again: sp::PBOOLEAN,
) -> u32 {
    *again = 0;
    let c = &mut *cfg;
    let ranges = (*c.AccessRanges).as_mut_ptr();
    // The tree's range names the channel; with none, the first call is the Indy's one controller. Asking again lets a
    // second node (the Indigo2's) be found; a call that has no channel left ends the scan.
    let chip = if (*ranges).RangeLength == 0 { 0 } else { abi::low((*ranges).RangeStart) };
    let Some(ch) = hpc3::scsi_channel_for(chip, CLAIMED.load(Ordering::Relaxed)) else { return sp::SP_RETURN_NOT_FOUND };
    CLAIMED.fetch_or(1 << ch, Ordering::Relaxed);
    let layout = Layout::SCSI[ch];
    let windows = [(hpc3::PHYS + layout.wd, hpc3::SCSI_CHIP_LEN), (hpc3::PHYS + layout.dma, hpc3::SCSI_DMA_LEN)];
    let mut bases = [ptr::null_mut::<u8>(); 2];
    for (i, &(start, len)) in windows.iter().enumerate() {
        // the configuration tree's range wins; a missing one is the channel's own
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
    c.BusInterruptLevel = 0;
    c.BusInterruptVector = hpc3::SCSI_IRQ_BIT[ch];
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

    // the port sizes the adapter's common buffer from the fields above; the crash dump's copy of ScsiPort has under 8 KiB, so a smaller bounce buffer is the second ask
    let chain_bytes = (CHAIN_DESCS * size_of::<Desc>()) as u32;
    let mut bounce_len = BOUNCE_FULL;
    let mut area = sp::ScsiPortGetUncachedExtension(ext, cfg, chain_bytes + bounce_len + CHAIN_ALIGN);
    if area.is_null() {
        bounce_len = BOUNCE_DUMP;
        area = sp::ScsiPortGetUncachedExtension(ext, cfg, chain_bytes + bounce_len + CHAIN_ALIGN);
    }
    if area.is_null() {
        return sp::SP_RETURN_ERROR;
    }
    let mut len = 0u32;
    let pa = sp::ScsiPortGetPhysicalAddress(ext, ptr::null_mut(), area, &mut len);
    if abi::high(pa) != 0 {
        return sp::SP_RETURN_ERROR;
    }
    // the crash dump's port starts the extension on 8 bytes; the HPC3's descriptors sit on 16
    let pad = commonbuf::pad_to(abi::low(pa), CHAIN_ALIGN);
    let chain = area.cast::<u8>().add(pad as usize).cast::<core::ffi::c_void>();

    let regs = Regs::new(NtBackend { chip: bases[0], chan: bases[1], layout }, layout);
    let d = &mut *(ext as *mut DevExt);
    d.ctl = MaybeUninit::new(Controller::new(regs, Config::INDY));
    d.chain = chain.cast();
    d.chain_phys = abi::low(pa) + pad;
    d.bounce = chain.cast::<u8>().add(CHAIN_DESCS * size_of::<Desc>());
    d.bounce_len = bounce_len;
    d.bounced = false;
    d.cur = ptr::null_mut();
    *again = 1;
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
        let n = commonbuf::run_len(self.srb.is_null(), n, self.left);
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
    if d.bounced && !commonbuf::bounce_fits(len, d.bounce_len) {
        d.bounced = false;
        finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
        return 1;
    }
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
    assert!(commonbuf::dump_room(size_of::<DevExt>() as u32) >= (CHAIN_DESCS * size_of::<Desc>()) as u32 + BOUNCE_DUMP + CHAIN_ALIGN);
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
