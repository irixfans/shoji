//! ScsiPort miniport for the QLogic ISP12160 on the onboard head (PCI bus 1 behind an XBridge, bus 0 behind a PIC): two buses of 16
//! targets, interrupt-driven, up to `MAX_OUT` commands in flight. The chip logic is `qlogic-isp`.
//! The adapter is found by its PCI identity on bus 1, then bus 0, and mapped through the HAL's window for that bus; a
//! firmware stage must already have given its memory BAR an address and turned on memory decode and bus mastering.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;

use nt_bindings::scsiport as sp;
use qlogic_isp::{completion, Cmd, Done, Hw, Isp, Queues, SubmitError, BUSES, ENTRY, FIRMWARE, TARGETS};

const PCI_BUS: i32 = 5;
const PCI_CONFIGURATION: u32 = 4;
/// The onboard head is PCI bus 1 on the XBridge boards, and the HAL routes its pins by that bus number. The IO9 behind a PIC is head 0, bus 0.
const BUSES_TRIED: [u32; 2] = [1, 0];
const VENDOR: u16 = 0x1077;
const DEVICE: u16 = 0x1216;
/// Memory BAR (the register file is also behind the I/O BAR at 0x10) and its size.
const BAR_MEMORY: usize = 0x14;
const REGS_LEN: u32 = 0x100;
const COMMAND_MEMORY_AND_MASTER: u16 = 0x6;

/// 64 entries each way: at most three entries per command and a marker, 16 commands in flight.
const RING: u16 = 64;
const MAX_OUT: usize = 16;
/// 64 KiB takes at most 17 page breaks, so 18 runs: a command entry and two continuations.
const MAX_TRANSFER: u32 = 64 * 1024;
const MAX_BREAKS: u32 = 17;
const MAX_RUNS: usize = 18;
/// Seconds the chip holds a bus quiet after a reset the port asks for.
const RESET_DELAY: u16 = 3;

struct Window {
    base: *mut u8,
}

impl Hw for Window {
    fn read(&mut self, off: u32) -> u16 {
        unsafe { sp::ScsiPortReadRegisterUshort(self.base.add(off as usize).cast()) }
    }
    fn write(&mut self, off: u32, v: u16) {
        unsafe { sp::ScsiPortWriteRegisterUshort(self.base.add(off as usize).cast(), v) }
    }
    fn stall_us(&mut self, mut us: u32) {
        // ScsiPortStallExecution is for short waits: 50 microseconds at a time
        while us > 0 {
            let n = us.min(50);
            unsafe { sp::ScsiPortStallExecution(n) };
            us -= n;
        }
    }
}

#[repr(C)]
pub struct DevExt {
    isp: MaybeUninit<Isp<Window>>,
    /// The SRB behind handle `i + 1`.
    srbs: [*mut sp::SCSI_REQUEST_BLOCK; MAX_OUT],
    /// NextRequest is owed: it was held back because no slot or ring room was left.
    owed: bool,
}

fn phys(p: sp::SCSI_PHYSICAL_ADDRESS) -> Option<u32> {
    let q = unsafe { p.QuadPart } as u64;
    (q >> 32 == 0).then_some(q as u32)
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> i32 {
    let mut hw: sp::HW_INITIALIZATION_DATA = core::mem::zeroed();
    hw.HwInitializationDataSize = size_of::<sp::HW_INITIALIZATION_DATA>() as u32;
    // the adapter is not behind a PCI bus ScsiPort can scan: the HAL has no resource assignment for bus 1
    hw.AdapterInterfaceType = sp::_INTERFACE_TYPE_Internal;
    hw.HwInitialize = Some(hw_initialize);
    hw.HwStartIo = Some(hw_start_io);
    hw.HwInterrupt = Some(hw_interrupt);
    hw.HwFindAdapter = Some(hw_find_adapter);
    hw.HwResetBus = Some(hw_reset_bus);
    hw.DeviceExtensionSize = size_of::<DevExt>() as u32;
    hw.NumberOfAccessRanges = 0;
    hw.MapBuffers = 1;
    hw.NeedPhysicalAddresses = 1;
    hw.AutoRequestSense = 1;
    sp::ScsiPortInitialize(driver, registry, &mut hw, ptr::null_mut()) as i32
}

unsafe fn ext<'a>(p: sp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

unsafe extern "C" fn hw_find_adapter(
    e: sp::PVOID,
    _context: sp::PVOID,
    _bus_info: sp::PVOID,
    _args: sp::PCHAR,
    cfg: *mut sp::PORT_CONFIGURATION_INFORMATION,
    again: sp::PBOOLEAN,
) -> u32 {
    *again = 0;
    let c = &mut *cfg;
    let mut found = None;
    'scan: for bus in BUSES_TRIED {
        for slot in 0..8u32 {
            let mut b = [0u8; 64];
            let n = sp::ScsiPortGetBusData(e, PCI_CONFIGURATION, bus, slot, b.as_mut_ptr().cast(), 64);
            if n >= 64 && u16::from_le_bytes([b[0], b[1]]) == VENDOR && u16::from_le_bytes([b[2], b[3]]) == DEVICE {
                found = Some((bus, slot, b));
                break 'scan;
            }
        }
    }
    let Some((bus, slot, b)) = found else { return sp::SP_RETURN_NOT_FOUND };
    let command = u16::from_le_bytes([b[4], b[5]]);
    let bar = u32::from_le_bytes([b[BAR_MEMORY], b[BAR_MEMORY + 1], b[BAR_MEMORY + 2], b[BAR_MEMORY + 3]]) & !0xf;
    if bar == 0 || command & COMMAND_MEMORY_AND_MASTER != COMMAND_MEMORY_AND_MASTER {
        return sp::SP_RETURN_NOT_FOUND;
    }
    let mut pa: sp::SCSI_PHYSICAL_ADDRESS = core::mem::zeroed();
    pa.QuadPart = i64::from(bar);
    let regs = sp::ScsiPortGetDeviceBase(e, PCI_BUS, bus, pa, REGS_LEN, 0);
    if regs.is_null() {
        return sp::SP_RETURN_ERROR;
    }

    // the HAL reads the level as pin + 1: INTA is pin = device on an XBridge and device - 1 on a PIC
    let level = if bus == 1 { slot + 1 } else { slot };
    c.SystemIoBusNumber = bus;
    c.BusInterruptLevel = level;
    c.BusInterruptVector = level;
    c.InterruptMode = sp::_KINTERRUPT_MODE_LevelSensitive;
    c.MaximumTransferLength = MAX_TRANSFER;
    c.NumberOfPhysicalBreaks = MAX_BREAKS;
    c.AlignmentMask = 0;
    c.NumberOfBuses = BUSES as u8;
    c.InitiatorBusId[0] = 7;
    c.InitiatorBusId[1] = 7;
    c.MaximumNumberOfTargets = TARGETS as u8;
    c.ScatterGather = 1;
    c.Master = 1;
    c.Dma32BitAddresses = 1;
    c.MapBuffers = 1;
    c.NeedPhysicalAddresses = 1;
    c.AutoRequestSense = 1;

    // the rings, 64-byte aligned inside the port's common buffer, after its size is known from the fields above
    let len = 2 * usize::from(RING) * ENTRY + ENTRY;
    let mem = sp::ScsiPortGetUncachedExtension(e, cfg, len as u32);
    if mem.is_null() {
        return sp::SP_RETURN_ERROR;
    }
    let mut n = 0u32;
    let Some(bus) = phys(sp::ScsiPortGetPhysicalAddress(e, ptr::null_mut(), mem, &mut n)) else { return sp::SP_RETURN_ERROR };
    let skew = (ENTRY - (mem as usize & (ENTRY - 1))) & (ENTRY - 1);
    let req = mem.cast::<u8>().add(skew);
    let resp = req.add(usize::from(RING) * ENTRY);
    let q = Queues {
        req,
        resp,
        req_bus: bus + skew as u32,
        resp_bus: bus + (skew + usize::from(RING) * ENTRY) as u32,
        req_n: RING,
        resp_n: RING,
    };
    let d = ext(e);
    d.isp = MaybeUninit::new(Isp::new(Window { base: regs.cast() }, q));
    d.srbs = [ptr::null_mut(); MAX_OUT];
    d.owed = false;
    sp::SP_RETURN_FOUND
}

unsafe extern "C" fn hw_initialize(e: sp::PVOID) -> sp::BOOLEAN {
    ext(e).isp.assume_init_mut().start(FIRMWARE).is_ok() as sp::BOOLEAN
}

unsafe extern "C" fn hw_reset_bus(e: sp::PVOID, path: u32) -> sp::BOOLEAN {
    let ok = ext(e).isp.assume_init_mut().reset_bus(path as u8, RESET_DELAY).is_ok();
    sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_ResetDetected, e);
    ok as sp::BOOLEAN
}

unsafe fn finish(e: sp::PVOID, srb: *mut sp::SCSI_REQUEST_BLOCK, status: u32) {
    (*srb).SrbStatus = status as u8;
    sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_RequestComplete, e, srb);
}

/// Lets ScsiPort send the next request when a slot is free and the ring can take a worst-case command.
unsafe fn next_request(e: sp::PVOID) {
    let d = ext(e);
    if d.srbs.iter().any(|s| s.is_null()) {
        d.owed = false;
        sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_NextRequest, e);
    } else {
        d.owed = true;
    }
}

unsafe extern "C" fn hw_start_io(e: sp::PVOID, srb: sp::PSCSI_REQUEST_BLOCK) -> sp::BOOLEAN {
    let s = &mut *srb;
    match s.Function as u32 {
        sp::SRB_FUNCTION_EXECUTE_SCSI => {}
        sp::SRB_FUNCTION_RESET_BUS => {
            hw_reset_bus(e, u32::from(s.PathId));
            finish(e, srb, sp::SRB_STATUS_SUCCESS);
            next_request(e);
            return 1;
        }
        sp::SRB_FUNCTION_ABORT_COMMAND => {
            let status = abort(e, s.NextSrb);
            finish(e, srb, status);
            next_request(e);
            return 1;
        }
        sp::SRB_FUNCTION_SHUTDOWN | sp::SRB_FUNCTION_FLUSH | sp::SRB_FUNCTION_TERMINATE_IO => {
            finish(e, srb, sp::SRB_STATUS_SUCCESS);
            next_request(e);
            return 1;
        }
        _ => {
            finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
            next_request(e);
            return 1;
        }
    }
    let bad = if s.CdbLength == 0 || s.CdbLength > 12 || s.DataTransferLength > MAX_TRANSFER {
        Some(sp::SRB_STATUS_INVALID_REQUEST)
    } else if usize::from(s.PathId) >= BUSES {
        Some(sp::SRB_STATUS_INVALID_PATH_ID)
    } else if usize::from(s.TargetId) >= TARGETS || s.Lun >= 8 {
        Some(sp::SRB_STATUS_INVALID_TARGET_ID)
    } else {
        None
    };
    if let Some(status) = bad {
        finish(e, srb, status);
        next_request(e);
        return 1;
    }

    let mut segs = [(0u32, 0u32); MAX_RUNS];
    let mut n = 0;
    let (mut va, mut left) = (s.DataBuffer.cast::<u8>(), s.DataTransferLength);
    let any_data = s.SrbFlags & (sp::SRB_FLAGS_DATA_IN | sp::SRB_FLAGS_DATA_OUT) != 0;
    while any_data && left > 0 {
        let mut run = 0u32;
        let bus = phys(sp::ScsiPortGetPhysicalAddress(e, srb, va.cast(), &mut run));
        let run = run.min(left);
        match bus {
            Some(a) if run != 0 && n < MAX_RUNS => {
                segs[n] = (a, run);
                n += 1;
                va = va.add(run as usize);
                left -= run;
            }
            _ => {
                finish(e, srb, sp::SRB_STATUS_ERROR);
                next_request(e);
                return 1;
            }
        }
    }

    let d = ext(e);
    let Some(slot) = d.srbs.iter().position(|p| p.is_null()) else {
        finish(e, srb, sp::SRB_STATUS_BUSY);
        return 1;
    };
    let cmd = Cmd {
        bus: s.PathId,
        target: s.TargetId,
        lun: s.Lun,
        cdb: &s.Cdb[..usize::from(s.CdbLength)],
        read: any_data && s.SrbFlags & sp::SRB_FLAGS_DATA_IN != 0,
        write: any_data && s.SrbFlags & sp::SRB_FLAGS_DATA_OUT != 0,
        timeout_s: s.TimeOutValue.min(0xffff) as u16,
        handle: slot as u32 + 1,
        segs: &segs[..n],
    };
    match d.isp.assume_init_mut().submit(&cmd) {
        Ok(()) => {
            d.srbs[slot] = srb;
            next_request(e);
        }
        Err(SubmitError::Full) => finish(e, srb, sp::SRB_STATUS_BUSY),
        Err(SubmitError::TooBig) => {
            finish(e, srb, sp::SRB_STATUS_INVALID_REQUEST);
            next_request(e);
        }
    }
    1
}

/// Aborts the command behind `victim`, which completes through the chip as aborted; fails if it is not in flight.
unsafe fn abort(e: sp::PVOID, victim: *mut sp::SCSI_REQUEST_BLOCK) -> u32 {
    let d = ext(e);
    let Some(slot) = d.srbs.iter().position(|&p| p == victim && !p.is_null()) else { return sp::SRB_STATUS_ABORT_FAILED };
    let v = &*victim;
    match d.isp.assume_init_mut().abort(v.PathId, v.TargetId, v.Lun, slot as u32 + 1) {
        Ok(()) => sp::SRB_STATUS_SUCCESS,
        Err(_) => sp::SRB_STATUS_ABORT_FAILED,
    }
}

unsafe extern "C" fn hw_interrupt(e: sp::PVOID) -> sp::BOOLEAN {
    let irq = ext(e).isp.assume_init_mut().interrupt(&mut |d| complete(e, d));
    if irq.bus_reset != 0 {
        sp::ScsiPortNotification(sp::_SCSI_NOTIFICATION_TYPE_ResetDetected, e);
    }
    if ext(e).owed {
        next_request(e);
    }
    irq.handled as sp::BOOLEAN
}

unsafe fn complete(e: sp::PVOID, d: &Done) {
    let slot = d.handle as usize;
    let ex = ext(e);
    if slot == 0 || slot > MAX_OUT || ex.srbs[slot - 1].is_null() {
        return;
    }
    let srb = ex.srbs[slot - 1];
    ex.srbs[slot - 1] = ptr::null_mut();
    let s = &mut *srb;
    s.ScsiStatus = d.status();
    let good = d.status() == sp::SCSISTAT_GOOD as u8;
    let mut status = match d.completion {
        completion::COMPLETE if good => sp::SRB_STATUS_SUCCESS,
        completion::COMPLETE => sp::SRB_STATUS_ERROR,
        completion::UNDERRUN | completion::OVERRUN => {
            s.DataTransferLength = s.DataTransferLength.saturating_sub(d.resid);
            if good { sp::SRB_STATUS_DATA_OVERRUN } else { sp::SRB_STATUS_ERROR }
        }
        completion::INCOMPLETE if d.state_flags & completion::STATE_GOT_TARGET != 0 => sp::SRB_STATUS_UNEXPECTED_BUS_FREE,
        completion::INCOMPLETE => sp::SRB_STATUS_SELECTION_TIMEOUT,
        completion::RESET => sp::SRB_STATUS_BUS_RESET,
        completion::ABORTED => sp::SRB_STATUS_ABORTED,
        completion::TIMEOUT => sp::SRB_STATUS_TIMEOUT,
        completion::QUEUE_FULL => sp::SRB_STATUS_BUSY,
        _ => sp::SRB_STATUS_ERROR,
    };
    let room = usize::from(s.SenseInfoBufferLength).min(usize::from(d.sense_len)).min(d.sense.len());
    if status == sp::SRB_STATUS_ERROR && !good && d.sense_valid() && s.SrbFlags & sp::SRB_FLAGS_DISABLE_AUTOSENSE == 0 && room > 0 {
        ptr::copy_nonoverlapping(d.sense.as_ptr(), s.SenseInfoBuffer.cast::<u8>(), room);
        status |= sp::SRB_STATUS_AUTOSENSE_VALID;
    }
    finish(e, srb, status);
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(size_of::<sp::SCSI_REQUEST_BLOCK>() == 64);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, SenseInfoBufferLength) == 11);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, SrbFlags) == 12);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, DataTransferLength) == 16);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, TimeOutValue) == 20);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, DataBuffer) == 24);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, SenseInfoBuffer) == 28);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, NextSrb) == 32);
    assert!(core::mem::offset_of!(sp::SCSI_REQUEST_BLOCK, Cdb) == 48);
    assert!(size_of::<sp::PORT_CONFIGURATION_INFORMATION>() == 136);
    assert!(size_of::<sp::HW_INITIALIZATION_DATA>() == 76);
};
