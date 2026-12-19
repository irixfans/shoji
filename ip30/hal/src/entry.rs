//! The kernel's interrupt entry and the HAL's handlers (target only).
//!
//! The kernel's general exception code (read in NTKRNLMP.EXE's interrupt path) picks the IRQL
//! from Cause through `PCR.IrqlMask`, writes the Status mask from `PCR.IrqlTable`, sets
//! Status.IE with EXL clear, and calls `PCR.InterruptRoutine[irql]` with `jalr`, the slot's own
//! value in a0 and the trap frame in `$fp`; the routine returns to the kernel, which restores
//! state. IRQL 3 and up run on the interrupt stack. So a handler is an ordinary function, and the
//! two stubs below only move `$fp` into the first argument.
use crate::nt::*;
use crate::{fault, irq};
use core::arch::global_asm;
use core::ffi::c_void;
use mmio::Mmio;
use mmio::Backend;

global_asm!(
    ".set push", ".set noreorder", ".set mips3", ".text",
    ".globl hal_device_entry",
    "hal_device_entry:",
    "  move $4, $30",
    "  j hal_device_interrupt",
    "  nop",
    ".globl hal_high_entry",
    "hal_high_entry:",
    "  move $4, $30",
    "  j hal_high_interrupt",
    "  nop",
    // hal_call_s8(target, a0, a1, frame): calls target(a0, a1) with $30 (s8) = frame.
    ".globl hal_call_s8",
    "hal_call_s8:",
    "  addiu $29, $29, -32",
    "  sw $31, 28($29)",
    "  sw $30, 24($29)",
    "  move $25, $4",
    "  move $4, $5",
    "  move $5, $6",
    "  jalr $25",
    "  move $30, $7",
    "  lw $30, 24($29)",
    "  lw $31, 28($29)",
    "  jr $31",
    "  addiu $29, $29, 32",
    ".set pop",
);

extern "C" {
    pub fn hal_device_entry();
    pub fn hal_high_entry();
    fn hal_call_s8(target: usize, a0: usize, a1: usize, frame: usize);
}

/// The kernel's interrupt dispatch leaves the trap frame in s8 and `KeIpiInterrupt` saves
/// floating-point state through it; compiled HAL code reuses s8, so it is set for this call.
unsafe fn ipi_interrupt(frame: *mut c_void) {
    hal_call_s8(KeIpiInterrupt as usize, frame as usize, 0, frame as usize);
}

/// `KeProfileInterrupt` saves floating-point state through s8 as `KeIpiInterrupt` does.
unsafe fn profile_interrupt(frame: *mut c_void) {
    hal_call_s8(KeProfileInterrupt as usize, frame as usize, 0, frame as usize);
}

/// IRQL 3: every device interrupt from the Bridge arrives on IP2. Each pending, enabled HEART
/// vector `v` is NT vector `0x20 + v`; the connected `KINTERRUPT`'s dispatch code is in
/// `InterruptRoutine[vector]` and takes its own address as its argument.
#[no_mangle]
pub unsafe extern "C" fn hal_device_interrupt(frame: *mut c_void) {
    let s = crate::exports::state();
    let cpu = pcr().Number as usize;
    irq::dispatch_level0(&mut Mmio, || s.enables.heart[cpu], || s.enables.direct, |vector| {
        #[cfg(feature = "trace")]
        if let Some(u) = s.uart {
            let mut t = fault::Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("irq {:#x}\n", vector));
            crate::console::put_str(&mut Mmio, u, t.bytes());
        }
        if let Some(f) = pcr().InterruptRoutine[vector as usize] {
            let f = f as usize;
            hal_call_s8(f, f, 0, frame as usize);
        }
    });
}

/// IRQL 7: the clock, HEART errors and interprocessor interrupts. A debugger stop is cleared and otherwise ignored: NT stops a processor
/// for its debugger with an interprocessor interrupt.
#[no_mangle]
pub unsafe extern "C" fn hal_high_interrupt(frame: *mut c_void) {
    let mut b = Mmio;
    for _ in 0..irq::MAX_ROUNDS {
        match irq::high_source(b.cause()) {
            Some(irq::High::Clock) => clock_tick(&mut b, frame),
            Some(irq::High::HeartError) => heart_error(&mut b),
            Some(irq::High::Ipi) => {
                let taken = irq::take_level2(&mut b, pcr().Number as u8);
                if taken.ipi {
                    ipi_interrupt(frame);
                } else if !taken.debugger {
                    break;
                }
            }
            None => break,
        }
    }
}

#[cfg(any(feature = "tick-log", feature = "trace"))]
static mut TICKS: u32 = 0;

unsafe fn clock_tick(b: &mut Mmio, frame: *mut c_void) {
    let s = crate::exports::state();
    let due = if pcr().Number == 0 { s.clock.tick(b) } else { s.clock_b.tick(b) };
    if due.profile {
        profile_interrupt(frame);
    }
    if !due.clock {
        return;
    }
    #[cfg(any(feature = "tick-log", feature = "trace"))]
    {
        TICKS += 1;
    }
    #[cfg(feature = "tick-log")]
    {
        if let Some(u) = s.uart {
            let mut t = fault::Text::new();
            let n = unsafe { TICKS };
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("tick {} rt {}\n", n, crate::clock::rt_count(b)));
            crate::console::put_str(b, u, t.bytes());
        }
    }
    #[cfg(feature = "trace")]
    if TICKS % 200 == 0 {
        if let Some(u) = s.uart {
            let w = s.platform.bridge_widget;
            let mut t = fault::Text::new();
            let _ = core::fmt::Write::write_fmt(&mut t, format_args!("isr {:#x} mask {:#x} bridge status {:#x} enable {:#x}\n",
                heart::heart64(b, heart::PI + heart::pi::ISR), s.enables.heart[pcr().Number as usize],
                bridge::bridge32(b, w, bridge::INT_STATUS), bridge::bridge32(b, w, bridge::INT_ENABLE)));
            crate::console::put_str(b, u, t.bytes());
        }
    }
    if pcr().Number == 0 {
        KeUpdateSystemTime(frame, hal_common::clock::TIME_INCREMENT);
    } else {
        KeUpdateRunTime(frame);
    }
}

/// Prints what HEART's error registers say. The pending error vectors clear by writing them to the
/// clear register; the bus error address words are read-only.
pub unsafe fn report_heart_error(b: &mut Mmio) {
    let isr = heart::heart64(b, heart::PI + heart::pi::ISR);
    let cause = heart::heart64(b, heart::PI + heart::pi::CAUSE);
    let addr = heart::heart64(b, heart::PI + fault::BUS_ERR_ADDR);
    let misc = heart::heart64(b, heart::PI + fault::BUS_ERR_MISC);
    if let Some(u) = crate::exports::state_opt().and_then(|s| s.uart) {
        crate::console::put_str(b, u, fault::describe_heart(isr, cause, addr, misc).bytes());
    }
    heart::set_heart64(b, heart::PI + heart::pi::CLR_ISR, isr >> 51 << 51);
}

unsafe fn heart_error(b: &mut Mmio) {
    report_heart_error(b);
    bug_check(crate::init::HAL_BUGCHECK, crate::init::WHY_HEART_ERROR, 0, 0, 0);
}

/// `PCR.DataBusError` and `InstructionBusError`: say where the processor stopped and what HEART saw, then decline, so the kernel
/// raises its own bus error bug check (whose parameters are all zero).
pub unsafe extern "C" fn bus_error(record: *mut _EXCEPTION_RECORD, _frame: *mut _KEXCEPTION_FRAME, _trap: *mut _KTRAP_FRAME, va: PVOID, _pa: PHYSICAL_ADDRESS) -> BOOLEAN {
    let mut b = Mmio;
    // ExceptionAddress is the fourth word of the record
    if let Some(u) = crate::exports::state_opt().and_then(|s| s.uart) {
        if !record.is_null() {
            let pc = *(record as *const u32).add(3);
            // the faulting page is mapped (that is how the access got to the bus) and faults again if read
            let bad = va as usize as u32 & !0xfff;
            let valid = |a: u32| hal_common::image::may_hold_image(a) && a & !0xfff != bad && MmIsAddressValid(a as *mut c_void) != 0;
            let image = hal_common::image::image_containing(&valid, &|x| *(x as *const u8), pc);
            crate::console::put_str(&mut b, u, fault::describe_bus_error_pc(pc, va as usize as u32, image.as_ref()).bytes());
        }
    }
    report_heart_error(&mut b);
    0
}

// ---- the cache error vector ----
//
// `KeSetCacheErrorRoutine` stores the routine's address OR 0xa0000000 at physical 0x400, and the
// cache-error vector jumps there: the routine runs through the uncached alias with ERL set and
// nothing about the caches to be trusted. The first instructions save the registers to the
// uncached alias of a HAL-owned area; then the stack moves into that area and `hal_cache_error`
// runs, still uncached, and stops the machine. NOT run: QEMU models no caches, so no guest can
// raise it.

#[repr(C, align(128))]
pub struct CacheErrArea(pub [u64; 256]);

#[no_mangle]
pub static mut HAL_CACHE_ERR_AREA: CacheErrArea = CacheErrArea([0; 256]);

global_asm!(
    ".set push", ".set noreorder", ".set noat", ".set mips3", ".text",
    ".globl hal_cache_error_vector",
    "hal_cache_error_vector:",
    "  lui $26, %hi(HAL_CACHE_ERR_AREA)",
    "  addiu $26, $26, %lo(HAL_CACHE_ERR_AREA)",
    "  lui $27, 0x2000",
    "  or $26, $26, $27",
    "  dmfc0 $27, $30",
    "  sd $27, 0($26)",
    "  dmfc0 $27, $27",
    "  sd $27, 8($26)",
    "  dmfc0 $27, $26",
    "  sd $27, 16($26)",
    "  dmfc0 $27, $28",
    "  sd $27, 24($26)",
    "  dmfc0 $27, $16",
    "  sd $27, 32($26)",
    "  dmfc0 $27, $15",
    "  sd $27, 40($26)",
    "  dmfc0 $27, $12",
    "  sd $27, 48($26)",
    "  dmfc0 $27, $13",
    "  sd $27, 56($26)",
    "  addiu $29, $26, 0x7f0",
    "  move $4, $26",
    "  lui $27, %hi(hal_cache_error)",
    "  addiu $27, $27, %lo(hal_cache_error)",
    "  lui $26, 0x2000",
    "  or $27, $27, $26",
    "  jr $27",
    "  nop",
    ".set pop",
);

extern "C" {
    pub fn hal_cache_error_vector();
}

#[no_mangle]
pub unsafe extern "C" fn hal_cache_error(area: *const fault::CacheErrState) -> ! {
    let st = core::ptr::read_volatile(area);
    if let Some(u) = crate::exports::state_opt().and_then(|s| s.uart) {
        crate::console::put_str(&mut Mmio, u, fault::describe_cache(&st).bytes());
    }
    bug_check(crate::init::HAL_BUGCHECK, crate::init::WHY_CACHE_ERROR, st.cache_err as u32, st.error_epc as u32, 0)
}
