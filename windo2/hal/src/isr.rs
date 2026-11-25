//! Interrupt entry (design 3.4). The kernel calls `PCR.InterruptRoutine[irql]` with the trap frame
//! in s8 and expects an ordinary return, so a two-instruction stub moves it into a0 for Rust.
use crate::nt::*;
use crate::{clock, irq};
#[allow(unused_imports)]
use crate::trace;
use core::arch::global_asm;
use core::ffi::c_void;
use mips_cpu::Cp0;
use o2hw::Mmio;

global_asm!(
    ".set push",
    ".set noreorder",
    ".text",
    ".globl w2_clock_entry",
    "w2_clock_entry:",
    "  move $4, $30",
    "  j w2_clock_isr",
    "  nop",
    ".globl w2_line_entry",
    "w2_line_entry:",
    "  move $4, $30",
    "  j w2_line_isr",
    "  nop",
    ".set pop",
);

extern "C" {
    fn w2_clock_entry();
    fn w2_line_entry();
}

/// Count ticks per clock interrupt, the next Compare value and the measured Count rate.
pub static mut CLOCK_INTERVAL: u32 = 0;
pub static mut COMPARE: u32 = 0;
pub static mut COUNT_RATE: u32 = 0;
pub static mut PERF: clock::PerfCounter = clock::PerfCounter::new();
pub static mut ENABLES: irq::Enables = irq::Enables { crime: 0, isa: 0 };
#[cfg(feature = "tick-log")]
static mut TICKS: u32 = 0;
/// A `stop-test` build's clock ticks since the video port took the display (0: not yet); the clock interrupt
/// bug-checks at `STOP_AFTER_TICKS`.
#[cfg(feature = "stop-test")]
pub static mut STOP_TICKS: u32 = 0;
#[cfg(feature = "stop-test")]
const STOP_AFTER_TICKS: u32 = 1500;

/// IRQL 3..6 go to the demultiplexer, 7 to the clock.
pub unsafe fn install() {
    let p = pcr();
    for irql in 3..=6 {
        p.InterruptRoutine[irql] = Some(core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn()>(w2_line_entry));
    }
    p.InterruptRoutine[7] = Some(core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn()>(w2_clock_entry));
}

/// Starts the clock: the first interrupt is one interval away.
pub unsafe fn arm_clock() {
    let mut b = Mmio;
    COMPARE = b.count().wrapping_add(CLOCK_INTERVAL);
    b.set_compare(COMPARE);
}

#[no_mangle]
pub unsafe extern "C" fn w2_clock_isr(trap_frame: *mut c_void) {
    let mut b = Mmio;
    let now = b.count();
    COMPARE = clock::next_compare(COMPARE, CLOCK_INTERVAL, now);
    b.set_compare(COMPARE);
    (*(&raw mut PERF)).update(now);
    #[cfg(feature = "tick-log")]
    {
        TICKS += 1;
        if TICKS % 100 == 0 {
            for &c in b"tick\r\n" {
                crate::kd::put_byte(&mut b, c);
            }
        }
    }
    #[cfg(feature = "stop-test")]
    if STOP_TICKS != 0 {
        STOP_TICKS += 1;
        if STOP_TICKS >= STOP_AFTER_TICKS {
            bug_check(0x5749_4e32, 0x101, 0, 0, 0);
        }
    }
    KeUpdateSystemTime(trap_frame, clock::TIME_INCREMENT);
}

/// Calls the routine connected to `vector`. The kernel's dispatch stub finds its interrupt object
/// from the address it is entered at, which it expects in a0.
unsafe fn dispatch(vector: u32) {
    if let Some(f) = pcr().InterruptRoutine[vector as usize] {
        let g = core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(usize)>(f);
        g(f as usize);
    }
}

#[no_mangle]
pub unsafe extern "C" fn w2_line_isr(_trap_frame: *mut c_void) {
    let mut b = Mmio;
    for _ in 0..16 {
        let pending = crime::int_status(&mut b) & (*(&raw const ENABLES)).crime;
        if pending == 0 {
            return;
        }
        trace!("line isr pending={:#x}", pending);
        for bit in irq::service_order(pending) {
            if (4..=6).contains(&bit) {
                // a group: its children are in the MACE ISA status
                let isa = mace::isa::int_status(&mut b) & (*(&raw const ENABLES)).isa;
                for n in (0..32u8).filter(|&n| irq::isa_parent(n) == bit && isa & (1 << n) != 0) {
                    dispatch(irq::vector(irq::Source::Isa(n)));
                }
            } else {
                dispatch(irq::vector(irq::Source::Crime(bit)));
            }
        }
    }
}
