//! The NT 4.0 HAL for the SGI Origin 300 (IP35 software platform, IP45 board, R14000). Logic modules are
//! generic over [`mmio::Backend`] and run on the host against a recording backend; `exports`
//! (target only) wraps them in the 69 names the kernel imports.
#![no_std]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(test)]
extern crate std;

pub mod cache;
pub mod platform;
pub mod irq;
pub mod clock;
pub mod dma;
pub mod ate;
pub mod fault;
pub mod console;
pub mod rtc;
pub mod reset;
pub mod bootvars;
pub mod irix;
pub mod banner;
pub mod init;
pub mod smp;
pub mod graphics;
pub mod isa;
pub mod vga;
pub mod stage_nodes;
pub mod ramgrow;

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
    fn the_banner_goes_to_the_uart_and_not_the_display() {
        let src = include_str!("exports.rs");
        let from = src.find("banner::format(&ph.banner)").unwrap();
        let sent = &src[from..from + src[from..].find("KdComPortInUse").unwrap()];
        assert!(sent.contains("console::put_str("));
        assert!(!sent.contains("screen"), "the banner is written to the display console");
    }

    #[test]
    fn every_extra_export_has_a_definition() {
        let src = include_str!("exports.rs");
        for n in include_str!("../../hal-extra.def").lines().filter_map(|l| l.split_whitespace().next()) {
            assert!(src.contains(&std::format!("fn {n}(")), "{n} is not defined in exports.rs");
            assert!(!EXPORT_NAMES.contains(&n), "{n} is already in hal.def");
        }
    }

    #[test]
    fn a_drivers_debug_line_leaves_the_display_drivers_screen_alone() {
        let src = include_str!("exports.rs");
        let f = &src[src.find("fn HalDisplayString").unwrap()..];
        let gate = f.find("if !taking_back || vga::is_stop_text(cstr(s))").expect("any text takes the screen back");
        assert!(gate < f.find("c.reclaim()").unwrap() && gate < f.find("c.write(cstr(s))").unwrap());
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
    fn the_vga_card_is_taken_back_and_written_above_every_driver_thread() {
        let src = include_str!("exports.rs");
        let f = &src[src.find("fn display_on_vga").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        let raise = f.find("let _raised = Raised::new(").expect("the font is loaded at the caller's IRQL");
        assert!(raise < f.find("t.reclaim(font)").unwrap() && raise < f.find("t.write(text)").unwrap());
    }
}
