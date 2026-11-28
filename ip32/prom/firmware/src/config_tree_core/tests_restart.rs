//! Host tests of the restart block and the halt-vector stubs.

use super::tests::run;
use crate::arcs_restart_block as restart;

pub(super) fn statics(name: &str) -> Option<u32> {
    Some(match name {
        "CPU_KEY_KNOWN" => *restart::CPU_KEY_KNOWN.get(),
        "CPU_KEY" => *restart::CPU_KEY.get(),
        _ => return None,
    })
}

pub(super) fn call(name: &str, a: &[u32]) -> Option<u32> {
    Some(match name {
        "cpu_key_of_tree" => restart::cpu_key_of_tree(),
        "restart_block_helper_a" => restart::restart_block_helper_a(),
        "restart_block_helper_b" => u32::from(restart::restart_block_helper_b()),
        "restart_block_helper_c" => {
            restart::restart_block_helper_c(a[0]);
            0
        }
        "build_restart_block" => {
            restart::build_restart_block();
            0
        }
        "alloc_restart_block" => restart::alloc_restart_block(a[0]),
        "set_restart_flags" => {
            restart::set_restart_flags(a[0]);
            0
        }
        "find_restart_block" => restart::find_restart_block(a[0]),
        "restart_checksum_zero" => restart::restart_checksum_zero(),
        "stub_halt" => {
            crate::arcs_entry_stubs::arcs_halt_stub();
            0
        }
        "stub_powerdown" => {
            crate::arcs_entry_stubs::arcs_powerdown_stub();
            0
        }
        "stub_restart" => {
            crate::arcs_entry_stubs::arcs_restart_stub();
            0
        }
        "stub_reboot" => {
            crate::arcs_entry_stubs::arcs_reboot_stub();
            0
        }
        "stub_enter_interactive" => {
            crate::arcs_entry_stubs::arcs_enter_interactive_stub();
            0
        }
        _ => return None,
    })
}

#[test]
fn restart_block_and_halt_stubs_match_the_stock_routines() {
    run(include_str!("../../tests/arcs_restart_stock.txt"));
}
