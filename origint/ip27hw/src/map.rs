//! Physical map of an Origin node as NT sees it (OrigiNT design, section 3). All addresses are
//! physical, reached through the KX window; node 0 owns physical 0 to 0xffff_ffff.

/// Hub register blocks of the node's own Hub (I/O space, widget 0 small window).
pub const HUB: u64 = 0x0100_0000;
pub const HUB_PI: u64 = HUB;
pub const HUB_MD: u64 = HUB + 0x20_0000;
pub const HUB_II: u64 = HUB + 0x40_0000;
pub const HUB_NI: u64 = HUB + 0x60_0000;

/// Processor interface registers (offsets from `HUB_PI`).
pub mod pi {
    pub const CPU_NUM: u64 = 0x20;
    pub const INT_PEND_MOD: u64 = 0x90;
    pub const INT_PEND0: u64 = 0x98;
    pub const INT_PEND1: u64 = 0xa0;
    pub const INT_MASK0_A: u64 = 0xa8;
    pub const INT_MASK1_A: u64 = 0xb0;
    pub const INT_MASK0_B: u64 = 0xb8;
    pub const INT_MASK1_B: u64 = 0xc0;
    pub const RT_COMPARE_A: u64 = 0x108;
    pub const RT_COMPARE_B: u64 = 0x110;
    pub const RT_PEND_A: u64 = 0x120;
    pub const RT_PEND_B: u64 = 0x128;
    pub const RT_ENABLE_A: u64 = 0x140;
    pub const RT_ENABLE_B: u64 = 0x148;
    pub const RT_COUNT: u64 = 0x3_0100;
    /// The real-time counter's rate (software expectation: OpenBSD and the PROM).
    pub const RT_HZ: u64 = 1_250_000;
    /// First Hub level free for Bridge pins: bits 0 to 6 of the first bank are the Hub's own.
    pub const FIRST_PIN_LEVEL: u8 = 16;
}

/// XIO address of the node's `PI_INT_PEND_MOD` as a Bridge's interrupt packet names it: I/O view
/// (bit 47), the node number at 46:38, and the node-explicit register window `0x0180_0000 + 0x90`
/// (the Hub model's inbound decode; Linux's IP27 setup builds the same address).
pub const fn int_pend_mod_xio(nasid: u8) -> u64 {
    (1 << 47) | ((nasid as u64) << 38) | 0x0180_0000 + pi::INT_PEND_MOD
}

pub const HUB_II_WIDGET_ID: u64 = HUB_II;
/// Network interface port reset: bit 0 resets the whole Hub (written with the bits the PROM uses).
pub const HUB_NI_PORT_RESET: u64 = HUB_NI + 0x08;
pub const PORT_RESET_WHOLE_HUB: u64 = 0x81;

/// Small window of widget `w`: 16 MiB at `w << 24`.
pub const fn widget_base(w: u8) -> u64 {
    (w as u64) << 24
}

/// Bridge face: registers, configuration space and device windows (Bridge spec tables 31 to 43).
pub mod bridge {
    pub const WIDGET: u8 = 8;
    pub const ID: u64 = 0x000;
    pub const STATUS: u64 = 0x008;
    pub const CONTROL: u64 = 0x020;
    pub const DIRECT_MAP: u64 = 0x080;
    /// Direct map bits 23:20: the widget of the Hub the mapped RAM is behind.
    pub const DIRECT_WIDGET: u32 = 0xf << 20;
    pub const INT_DEST_UPPER: u64 = 0x30;
    pub const INT_DEST_LOWER: u64 = 0x38;
    pub const INT_STATUS: u64 = 0x100;
    pub const INT_ENABLE: u64 = 0x108;
    pub const INT_RESET: u64 = 0x110;
    pub const INT_MODE: u64 = 0x118;
    pub const INT_DEVICE: u64 = 0x120;
    pub const fn int_host(pin: u8) -> u64 {
        0x130 + 8 * pin as u64
    }
    pub const fn device(n: u8) -> u64 {
        0x200 + 8 * n as u64
    }
    pub const CFG0_BASE: u64 = 0x2_0000;
    pub const CFG_DEVICE_STRIDE: u64 = 0x1000;
    pub const CFG_FUNCTION_STRIDE: u64 = 0x100;
    pub const DEVICES: u8 = 8;
    pub const PINS: u8 = 8;
    pub const WINDOW_BASE: u64 = 0x20_0000;
    /// Control bit 9: little-endian system mode (`SYS_END`); the HAL requires it clear.
    pub const CONTROL_SYS_END: u32 = 1 << 9;
    pub const DEV_MEMORY_SPACE: u32 = 1 << 12;
    pub const DEV_WINDOW_BASE: u32 = 0xfff;
    /// Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit direct map.
    pub const PCI_DIRECT_BASE: u32 = 0x8000_0000;
    /// Interrupt host register: level in bits 7:0, destination address bits in 17:8.
    pub const INT_HOST_LEVEL: u32 = 0xff;
}

/// IOC3 (device 2 on the Origin 200 Bridge) byte-wide SuperIO window and interrupt registers,
/// relative to the card's memory BAR0.
pub mod ioc3 {
    pub const SIO_IR: u64 = 0x1c;
    pub const SIO_IES: u64 = 0x20;
    pub const SIO_IEC: u64 = 0x24;
    pub const UART_A: u64 = 0x2_0178;
    pub const UART_B: u64 = 0x2_0170;
    pub const DEVICE: u8 = 2;
}
