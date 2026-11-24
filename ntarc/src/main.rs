//! The NT ARC stage as firmware: one machine per build, chosen by feature.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

#[cfg(not(any(feature = "ip27", feature = "ip22")))]
compile_error!("select a machine feature: ip27 or ip22");
#[cfg(all(feature = "ip27", feature = "ip22"))]
compile_error!("select one machine feature");

#[cfg(feature = "ip22")]
mod ip22;
#[cfg(feature = "ip27")]
mod ip27;
#[cfg(feature = "ip27")]
mod isp;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    ntarc::p!("\nntarc: panic: {}\n", info.message());
    loop {}
}
