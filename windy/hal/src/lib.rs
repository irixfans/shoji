//! Windy: the NT 4.0 HAL for the SGI Indy (IP24) and Indigo2 (IP22), R4x00. Logic modules are
//! generic over [`ip22hw::hw::Hw`] and run on the host against a recording backend; `exports`
//! (target only) wraps them in the 69 names the kernel imports.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod banner;
pub mod bootvars;
pub mod bus;
pub mod cache;
pub mod clock;
pub mod console;
pub mod fault;
pub mod font;
pub mod init;
pub mod irq;
pub mod isr;
pub mod loader;
pub mod reset;
pub mod selftest;

#[cfg(target_os = "none")]
mod exports;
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
