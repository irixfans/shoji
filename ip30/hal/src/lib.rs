//! OrigiNT: the NT 4.0 HAL for the SGI Octane and Octane2 (IP30, R10000 and R12000), emulator only. Logic modules are
//! generic over [`mmio::Backend`] and run on the host against a recording backend; `exports`
//! (target only) wraps them in the 69 names the kernel imports.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod cache;
pub mod platform;
pub mod buses;
pub mod bigbar;
pub mod irq;
pub mod clock;
pub mod dma;
pub mod rtc;
pub mod bootvars;
pub mod nic;
pub mod pds;
pub mod fault;
pub mod console;
pub mod serial;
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
    fn the_banner_goes_to_the_uart_and_not_the_screen() {
        let src = include_str!("exports.rs");
        let from = &src[src.find("crate::banner::format").unwrap()..];
        let sink = &from[..from.find("\n    TRUE\n").unwrap()];
        assert!(sink.contains("console::put_str"));
        assert!(!sink.contains("screen"), "the banner reaches the display: {sink}");
    }

    #[test]
    fn the_hal_claims_both_at_disk_ports_for_the_setup_loaders_atdisk() {
        let src = include_str!("exports.rs");
        let report = &src[src.find("fn HalReportResourceUsage").unwrap()..];
        let report = &report[..report.find("\n}\n").unwrap()];
        for field in ["AtDiskPrimaryAddressClaimed", "AtDiskSecondaryAddressClaimed"] {
            assert!(report.contains(&std::format!("(*info).{field} = TRUE;")), "{field}");
        }
    }

    #[test]
    fn a_print_after_a_driver_returns_at_the_callers_irql_unless_it_is_a_bug_check() {
        let src = include_str!("exports.rs");
        let f = &src[src.find("fn HalDisplayString").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        assert!(!f.contains("KeSwapIrql(IRQL_HIGH)"), "HalDisplayString raises for good, whatever it prints");
        let raise = f.find("let _raised = Raised::new(").expect("HalDisplayString never raises, or drops the raise at once");
        for step in ["reset(cols, rows)", "c.driver_ran()", "c.reclaim()"] {
            assert!(raise < f.find(step).unwrap(), "{step} runs before the raise, where the driver's thread can still store to the board");
        }
    }

    #[test]
    fn every_extra_export_has_a_definition() {
        let src = include_str!("exports.rs");
        for n in include_str!("../../hal-extra.def").lines().filter_map(|l| l.split_whitespace().next()) {
            assert!(src.contains(&std::format!("fn {n}(")), "{n} is not defined in exports.rs");
            assert!(!EXPORT_NAMES.contains(&n), "{n} is already in hal.def");
        }
    }
}
