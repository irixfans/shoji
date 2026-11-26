//! Work package a: the reset vector and its first test, and the three cache-size readers.
//!
//! The reset vector and the Status test behind it run in the reset-vector alias (`0xffffffffbfc00000 + offset`)
//! with no stack and no RAM, so they are hand assembly: the temporaries `k0`/`k1` hold all state. The size
//! readers are ordinary leaf routines of the cached alias. Specified in docs/research/specs/spec-ip30prom-a.md.

use core::arch::naked_asm;

use crate::mfc0;

/// Entry 0 of the boot stage's vector table: the reset vector sends the processor to the Status test.
#[unsafe(export_name = "rb_fn_00000")]
#[unsafe(link_section = ".text.k1.fn_00000")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_vector() -> ! {
    naked_asm!(".set noreorder", "j k1_fn_003c0", "nop", ".set reorder")
}

/// A reset with both the soft-reset and NMI bits of Status set (Status bits 20:19) is an NMI and goes to
/// the NMI entry; any other reset continues at the cold-reset code inside `fn_00634`.
#[unsafe(export_name = "rb_fn_003c0")]
#[unsafe(link_section = ".text.k1.fn_003c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_kind() -> ! {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "mfc0 $k0, $12",
        "srl $k0, $k0, 16",
        "andi $k0, $k0, 0x18",
        "addi $k0, $k0, -24",
        "beqz $k0, k1_fn_003e0",
        "nop",
        "j k1_fn_00634 + 0xdc",
        "nop",
        ".set at",
        ".set reorder",
    )
}

/// Size in bytes of the secondary cache: 512 KiB shifted left by Config bits 18:16.
#[unsafe(export_name = "rb_fn_16ec0")]
#[unsafe(link_section = ".text.fn_16ec0")]
#[inline(never)]
pub unsafe extern "C" fn secondary_cache_size() -> u64 {
    1 << (((mfc0!("16") >> 16) & 7) + 19)
}

/// Size in bytes of the primary instruction cache: 4 KiB shifted left by Config bits 31:29.
#[unsafe(export_name = "rb_fn_16ee0")]
#[unsafe(link_section = ".text.fn_16ee0")]
#[inline(never)]
pub unsafe extern "C" fn icache_size() -> u64 {
    1 << (((mfc0!("16") >> 29) & 7) + 12)
}

/// Size in bytes of the primary data cache: 4 KiB shifted left by Config bits 28:26.
#[unsafe(export_name = "rb_fn_16f04")]
#[unsafe(link_section = ".text.fn_16f04")]
#[inline(never)]
pub unsafe extern "C" fn dcache_size() -> u64 {
    1 << (((mfc0!("16") >> 26) & 7) + 12)
}
