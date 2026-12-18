//! OrigiNT: the NT 4.0 HAL for the SGI Origin 200 and Origin 2000 (IP27, R10000). Logic modules are
//! generic over [`mmio::Backend`] and run on the host against a recording backend; `exports`
//! (target only) wraps them in the 69 names the kernel imports.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod cache;
pub mod platform;
pub mod irq;
pub mod cpus;
pub mod clock;
pub mod dma;
pub mod fault;
pub mod console;
pub mod serial;
pub mod serial_nodes;
pub mod rtc;
pub mod bootvars;
pub mod onewire;
pub mod reset;
pub mod banner;
pub mod init;

#[cfg(target_os = "none")]
mod entry;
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

    #[test]
    fn the_startup_banner_goes_to_the_uart_only() {
        let src = include_str!("exports.rs");
        let at = src.find("crate::banner::format").expect("the banner is printed in phase 0");
        let arm = &src[at..src[at..].find("TRUE").map_or(src.len(), |n| at + n)];
        assert!(!arm.contains("screen"), "the banner reaches the display:\n{arm}");
        assert!(arm.contains("console::put_str"), "the banner no longer reaches the UART");
    }
}
