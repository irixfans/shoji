//! XG widget layout, taken from `kona_defs::xg` (kona's generated header) except the flow-controlled kick register, which
//! the generated header does not carry. Offsets are from the widget's 16 MiB window; the host-interface registers of
//! `kona_defs::hip` sit at `HIP`.
use kona_defs::xg as x;

/// Widget identification register: revision 31:28, part 27:12, manufacturer 11:1, bit 0 one.
pub const WIDGET_ID: u64 = x::widget_id::OFFSET;
/// Widget control.
pub const XT_CTRL: u64 = x::xt_ctrl::OFFSET;
/// Request timeout.
pub const REQ_TIMEOUT: u64 = x::req_timeout::OFFSET;
/// The map RAM, one 32-bit entry per 16 KiB device page.
pub const MAP_RAM: u64 = x::MAP_RAM_BASE as u64;
/// Base of the host-interface registers.
pub const HIP: u64 = x::CLIENT_REGS as u64;
/// The command FIFO page.
pub const CMD_PAGE: u64 = x::FC_GFX as u64;

/// The host-interface kick register (`HH_GINTR_INFO`, offset 0x108) through the flow-controlled view, so a write reaches the
/// interface in order with the command words (kona `devices/hip/HIP.h`, `KONA_HIP_KICK_OFFSET`: established usage, inferred identity).
pub const KICK: u64 = x::FC_CLIENT_REGS as u64 + 0x108;
/// What the kick takes: `PRIV` marks the words after it as the kernel's, `FORCE` lets them cut into another stream (what it does
/// inside the interface is unknown).
pub const KICK_PRIV: u32 = 0x1_0000;
pub const KICK_FORCE: u32 = 0x2_0000;

/// Part and manufacturer of the pipe's widget.
pub const PART: u32 = x::WIDGET_PART;
pub const MANUFACTURER: u32 = x::WIDGET_MFR;

/// The widget-control value IRIX writes at reset, `SYS_END` set. The target-widget, credit and widget-number fields are the
/// caller's (`ctrl_fields`).
pub const XT_CTRL_RESET: u32 = x::CTRL_RESET_VALUE;
/// The byte-order bit of the widget control register.
pub const SYS_END: u32 = x::xt_ctrl::sys_end::MASK << x::xt_ctrl::sys_end::SHIFT;

/// Map RAM entry written invalid at attach.
pub const MAP_INVALID: u32 = x::MAP_RAM_INVALID_INIT;
/// Map RAM entry for one 16 KiB page: page-size code 1 and the 4 KiB frame number.
pub const fn map_page(phys: u64) -> u32 {
    let e = x::map_ram_entry::pagesize::set(0, x::enums::mapram_pagesize::KB16);
    x::map_ram_entry::ppn::set(e, ((phys >> 14) << 2) as u32)
}

/// The host-interface register `off` of `kona_defs::hip` (its `OFFSET`) in window terms.
pub const fn hip(off: u64) -> u64 {
    HIP + off
}

/// The widget-control fields an attach adds to [`XT_CTRL_RESET`]: the interrupt target (the Hub's widget id) in the DMA
/// destination field, the crossbar credit count and the pipe's own widget number (kona `platforms/ir/reset-and-interrupts.md`
/// section 5; `xt_ctrl` fields 25:22, 15:12 and 3:0, established as the sender's stores).
pub const fn ctrl_fields(widget: u32, target: u32, credits: u32) -> u32 {
    let v = x::xt_ctrl::dma_dest_id::set(0, target);
    let v = x::xt_ctrl::llp_xbar_crd::set(v, credits);
    x::xt_ctrl::widget_id::set(v, widget)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generated_header_agrees_with_the_values_the_driver_was_written_with() {
        assert_eq!((WIDGET_ID, XT_CTRL, REQ_TIMEOUT, MAP_RAM, HIP, CMD_PAGE, KICK), (0x4, 0x24, 0x2c, 0x10_0000, 0x80_0000, 0xc1_0000, 0xc0_0108));
        assert_eq!((PART, MANUFACTURER, XT_CTRL_RESET, SYS_END, MAP_INVALID), (0xc102, 0x2aa, 0x0024_0200, 1 << 9, 0x1000_0000));
        assert_eq!(map_page(0x1234_c000), 0x2001_234c);
    }

    /// The textport values IRIX stores are the reset value with the target, 3 or 4 credits and the widget number in.
    #[test]
    fn the_control_fields_reproduce_the_textport_words() {
        for (target, base) in [(9, 0x0264_0200u32), (10, 0x02a4_0200), (11, 0x02e4_0200)] {
            let want = base | 4 << 12 | 10;
            assert_eq!(XT_CTRL_RESET | ctrl_fields(10, target, 4), want, "target {target}");
        }
        assert_eq!(ctrl_fields(0, 0, 3), 3 << 12);
    }
}
