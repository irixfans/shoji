//! Work package new-05: the coprocessor 0 write routines for registers 5 to 7 (0x3db8-0x3dc8); 0x3dd0 and on are in cpu.rs.
//! Each is `jr $ra` with `dmtc0 $a1, $N` in the delay slot; the first argument is unused. In our own words, from
//! docs/research/specs/spec-ip35prom-x05.md. Assembly is kept because Rust cannot write coprocessor 0.

use core::arch::naked_asm;

/// Writes the 64-bit `value` to coprocessor 0 register `$reg` (select 0) in the delay slot of the return.
macro_rules! cp0_write {
    ($sym:literal, $sec:literal, $fn:ident, $reg:literal) => {
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn(_unused: u64, _value: u64) {
            naked_asm!(
                ".set noreorder",
                "jr $ra",
                concat!("dmtc0 $a1, $", $reg),
            )
        }
    };
}

cp0_write!("rb_fn_03db8", ".text.fn_03db8", set_cp0_5, "5"); // PageMask
cp0_write!("rb_fn_03dc0", ".text.fn_03dc0", set_cp0_6, "6"); // Wired
cp0_write!("rb_fn_03dc8", ".text.fn_03dc8", set_cp0_7, "7"); // reserved
