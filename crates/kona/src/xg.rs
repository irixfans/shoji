//! XG widget layout, hand-written because kona-defs carries no XG header yet (request K14); every
//! constant here is flagged K14 and moves to the generated module when it lands.
//! Offsets are from the widget's 16 MiB window; the host-interface registers of `kona_defs::hip`
//! sit at `HIP`.

/// Widget identification register: revision 31:28, part 27:12, manufacturer 11:1, bit 0 one. K14
pub const WIDGET_ID: u64 = 0x04;
/// Widget control. K14
pub const XT_CTRL: u64 = 0x24;
/// Request timeout. K14
pub const REQ_TIMEOUT: u64 = 0x2c;
/// The map RAM, one 32-bit entry per 16 KiB device page. K14
pub const MAP_RAM: u64 = 0x10_0000;
/// Base of the host-interface registers. K14
pub const HIP: u64 = 0x80_0000;
/// The command FIFO page. K14
pub const CMD_PAGE: u64 = 0xc1_0000;

/// The host-interface kick register through the flow-controlled view, so a write reaches the interface in order with the
/// command words (kona `devices/hip/HIP.h`, `KONA_HIP_KICK_OFFSET`: established usage, inferred identity). K14
pub const KICK: u64 = 0xc0_0108;
/// What the kick takes: `PRIV` marks the words after it as the kernel's, `FORCE` lets them cut into another stream (what it does
/// inside the interface is unknown). K14
pub const KICK_PRIV: u32 = 0x1_0000;
pub const KICK_FORCE: u32 = 0x2_0000;

/// Part and manufacturer of the pipe's widget. K14
pub const PART: u32 = 0xc102;
pub const MANUFACTURER: u32 = 0x2aa;

/// The widget-control value IRIX writes at reset, SYS_END set. The target-widget and credit fields
/// are not located in any source, so the caller supplies them (`attach`). K14
pub const XT_CTRL_RESET: u32 = 0x0024_0200;
/// The byte-order bit of the widget control register. K14
pub const SYS_END: u32 = 1 << 9;

/// Map RAM entry written invalid at attach, plus the entry index. K14
pub const MAP_INVALID: u32 = 0x1000_0000;
/// Map RAM entry for one 16 KiB page, page-size code 1. K14
pub const fn map_page(phys: u64) -> u32 {
    0x2000_0000 | (((phys >> 14) as u32) << 2)
}

/// The host-interface register `off` of `kona_defs::hip` (its `OFFSET`) in window terms.
pub const fn hip(off: u64) -> u64 {
    HIP + off
}
