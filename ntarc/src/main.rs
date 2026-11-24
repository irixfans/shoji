//! The NT ARC stage as firmware: one machine per build, chosen by feature.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

#[cfg(not(any(feature = "ip27", feature = "ip22", feature = "ip35")))]
compile_error!("select a machine feature: ip27, ip22 or ip35");
#[cfg(any(
    all(feature = "ip27", feature = "ip22"),
    all(feature = "ip27", feature = "ip35"),
    all(feature = "ip22", feature = "ip35")
))]
compile_error!("select one machine feature");

#[cfg(feature = "ip22")]
mod ip22;
#[cfg(feature = "ip27")]
mod ip27;
#[cfg(feature = "ip35")]
mod ip35;
#[cfg(any(feature = "ip27", feature = "ip35"))]
mod isp;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    ntarc::p!("\nntarc: panic: {}\n", info.message());
    loop {}
}
