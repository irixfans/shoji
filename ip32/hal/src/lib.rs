//! windo2: the NT 4.0 HAL for the SGI O2. The logic modules are generic over [`Backend`] and
//! tested on the host; `exports` (target only) wraps them.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

/// What the logic modules ask of the machine: device access by physical address, coprocessor 0,
/// CACHE, TLB writes and plain RAM stores. `o2hw::Mmio` is the hardware, `mmio::rec::Recorder` the
/// host-test double.
pub trait Backend: mmio::Io + mips_cpu::Cp0 + mips_cpu::Cache + mips_cpu::Tlb64 + mips_cpu::RamStore32 {}
impl<T: mmio::Io + mips_cpu::Cp0 + mips_cpu::Cache + mips_cpu::Tlb64 + mips_cpu::RamStore32> Backend for T {}

pub mod banner;
pub mod bus;
pub mod cache;
pub mod clock;
pub mod cpu;
pub mod dma;
pub mod ds2502;
pub mod display;
pub mod env;
pub mod fault;
pub mod irq;
pub mod kd;
pub mod pci;
pub mod poweroff;
pub mod reset;
pub mod rtc;
pub mod serial;

#[cfg(target_os = "none")]
#[macro_use]
pub mod trace;
#[cfg(target_os = "none")]
mod entry;
#[cfg(target_os = "none")]
mod exports;
#[cfg(target_os = "none")]
mod isr;
#[cfg(target_os = "none")]
mod nt;

pub use hal_common::EXPORT_NAMES;

/// Helpers the logic modules' tests share over `mmio::rec::Recorder`: registers are stored as the
/// CPU reads them, so wide ones go through the CRIME and MACE byte-order rule.
#[cfg(test)]
pub(crate) mod testutil {
    pub use mmio::rec::{Op, Recorder};
    use crime::rule::{wire32, wire64};
    use std::vec::Vec;

    pub fn set64(r: &mut Recorder, pa: u64, v: u64) {
        r.regs.insert(pa, wire64(v));
    }
    pub fn set32(r: &mut Recorder, pa: u64, v: u32) {
        r.regs.insert(pa, wire32(v) as u64);
    }
    pub fn set8(r: &mut Recorder, pa: u64, v: u8) {
        r.regs.insert(pa, v as u64);
    }
    /// The device writes of `bytes` width as (address, raw value).
    pub fn writes(r: &Recorder, bytes: u8) -> Vec<(u64, u64)> {
        r.io_writes().into_iter().filter(|w| w.1 == bytes).map(|w| (w.0, w.2)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_export_has_a_definition() {
        let src = include_str!("exports.rs");
        for n in EXPORT_NAMES {
            let defined = src.contains(&std::format!("fn {n}(")) || src.contains(&std::format!("static mut {n}:")) || src.contains(&std::format!("    {n} = "));
            assert!(defined, "{n} is not defined in exports.rs");
        }
    }

    #[test]
    fn a_print_after_a_driver_returns_at_the_callers_irql_unless_it_is_a_bug_check() {
        let src = include_str!("exports.rs");
        let f = &src[src.find("fn HalDisplayString").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        assert!(!f.contains("KeSwapIrql(IRQL_HIGH)"), "HalDisplayString raises for good, whatever it prints");
        let raise = f.find("let _raised = Raised::new(").expect("HalDisplayString never raises, or drops the raise at once");
        for step in ["reset(cols, rows)", "c.reclaim()"] {
            assert!(raise < f.find(step).unwrap(), "{step} runs before the raise, where the driver's thread can still store to the board");
        }
    }
}
