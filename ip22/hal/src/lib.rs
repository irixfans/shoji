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
pub mod cacheerr;
pub mod clock;
pub mod cpuid;
pub mod dma;
pub mod express;
pub mod fault;
pub mod impact;
pub mod init;
pub mod irq;
pub mod isr;
pub mod nodes;
pub mod nvram;
pub mod ostype;
pub mod reset;
pub mod scache;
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

    #[test]
    fn no_export_is_left_as_a_stub_that_bug_checks() {
        let src = include_str!("exports.rs");
        assert!(!src.contains(&std::format!("{}!", "stubs")), "an export is a macro-made bug check");
        assert!(src.contains("fn HalRequestIpi(_mask: u32) {}"), "one processor: the IPI export does nothing");
    }

    #[test]
    fn the_banner_goes_to_the_serial_channel_and_not_the_display() {
        let src = include_str!("exports.rs");
        let from = src.find("banner::format(&ph.banner)").unwrap();
        let sent = &src[from..from + src[from..].find("KdComPortInUse").unwrap()];
        assert!(sent.contains("ioc::scc_put("));
        assert!(!sent.contains("console"), "the banner is written to the display console");
    }

    #[test]
    fn the_beep_is_probed_and_refused_off_the_indigo2() {
        let src = include_str!("exports.rs");
        assert!(src.contains("if board_now() != Board::Indigo2 {\n        return FALSE;"));
        assert!(src.contains("Mmio.read8(ioc2::beeper::PROBE_ADDR)"));
    }

    #[test]
    fn the_express_head_is_probed_under_the_bus_error_guard() {
        let src = include_str!("exports.rs");
        assert!(src.contains("(*(&raw mut PROBE)).begin();\n    let prepared = gr2::handover::Prepared::new("));
        assert!(src.contains("gr2::display::IDENTIFIER.as_bytes()"));
    }

    #[test]
    fn os_type_goes_to_the_settings_store_and_not_to_the_ram_block() {
        let src = include_str!("exports.rs");
        assert!(src.contains("if ostype::is_name(name) {\n        return at_high(|| ostype::read("));
        assert!(src.contains("if ostype::is_name(name) {\n        return at_high(|| ostype::write("));
        assert!(src.contains("if ostype::is_autoload(name) {\n        return at_high(|| ostype::read_autoload("));
        assert!(src.contains("if ostype::is_autoload(name) {\n        return at_high(|| ostype::write_autoload("));
    }

    #[test]
    fn the_bus_data_exports_read_only_the_indigo2s_eisa_slot_id_and_refuse_the_rest() {
        let src = include_str!("exports.rs");
        assert_eq!(src.matches("bus::bus_data(ty, bus, slot, len)").count(), 3, "the getters' fallback and the two setters");
        assert!(src.contains("if board_now() != Board::Indigo2 || bus != 0 {\n        return None;"));
        assert!(src.contains("Mmio.read32(ioc2::eisa::EIU_PROBE)"));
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
