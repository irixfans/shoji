//! Development-only ARC loader for bringing up NT HALs and drivers.
//!
//! Not product firmware: the rebuilt PROM replaces it. It presents the 32-bit
//! little-endian ARC interface NT 4.0's osloader uses and boots from a RAM disk.
#![no_std]
#![feature(asm_experimental_arch)]

#[cfg(any(
    all(feature = "o2", feature = "ip27"),
    all(feature = "o2", feature = "ip22"),
    all(feature = "ip27", feature = "ip22")
))]
compile_error!("select one board feature");
#[cfg(not(any(feature = "o2", feature = "ip27", feature = "ip22")))]
compile_error!("select a board feature: o2, ip27 or ip22");

#[cfg(feature = "ip22")]
#[path = "board/ip22.rs"]
pub mod board;
#[cfg(feature = "ip27")]
#[path = "board/ip27.rs"]
pub mod board;
#[cfg(feature = "o2")]
#[path = "board/o2.rs"]
pub mod board;

pub mod arc;
pub mod coff;
pub mod console;
pub mod cpu;
pub mod disk;
pub mod env;
pub mod fat;
pub mod mem;
pub mod restart;
pub mod time;
pub mod tree;

/// What the firmware tells the user it is, on every banner.
pub const BANNER: &str = "devarc: DEVELOPMENT-ONLY ARC loader, not product firmware";

/// Firmware boot after the reset stub has set up Status, the stack and .bss.
pub fn boot() -> ! {
    board::init();
    p!("\n{}\n", BANNER);
    arc::start()
}

pub fn panic(info: &core::panic::PanicInfo) -> ! {
    p!("\ndevarc: panic: {}\n", info.message());
    loop {}
}
