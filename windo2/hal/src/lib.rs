//! windo2: the NT 4.0 HAL for the SGI O2. The logic modules are generic over `o2hw::Backend`
//! and tested on the host; `exports` (target only) wraps them.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod banner;
pub mod bus;
pub mod cache;
pub mod clock;
pub mod dma;
pub mod display;
pub mod env;
pub mod irq;
pub mod kd;
pub mod pci;
pub mod reset;
pub mod rtc;

#[cfg(target_os = "none")]
#[macro_use]
pub mod trace;
#[cfg(target_os = "none")]
mod exports;
#[cfg(target_os = "none")]
mod isr;
#[cfg(target_os = "none")]
mod nt;

pub use hal_common::EXPORT_NAMES;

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
}
