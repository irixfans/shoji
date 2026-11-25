//! The NT ARC stage as firmware: one machine per build, chosen by feature.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

#[cfg(not(any(feature = "ip27", feature = "ip22", feature = "ip35", feature = "ip30", feature = "o2")))]
compile_error!("select a machine feature: ip27, ip22, ip35, ip30 or o2");
#[cfg(any(
    all(feature = "ip27", feature = "ip22"),
    all(feature = "ip27", feature = "ip35"),
    all(feature = "ip27", feature = "o2"),
    all(feature = "ip22", feature = "ip35"),
    all(feature = "ip22", feature = "o2"),
    all(feature = "ip35", feature = "o2"),
    all(feature = "ip30", feature = "ip27"),
    all(feature = "ip30", feature = "ip22"),
    all(feature = "ip30", feature = "ip35"),
    all(feature = "ip30", feature = "o2")
))]
compile_error!("select one machine feature");

#[cfg(feature = "o2")]
mod aic;
#[cfg(feature = "o2")]
mod aic7880_seq;
#[cfg(feature = "o2")]
mod gbe;
#[cfg(feature = "ip22")]
mod ip22;
#[cfg(feature = "ip27")]
mod ip27;
#[cfg(feature = "ip30")]
mod ip30;
#[cfg(feature = "ip35")]
mod ip35;
#[cfg(any(feature = "ip27", feature = "ip35", feature = "ip30"))]
mod isp;
#[cfg(feature = "o2")]
mod o2;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    ntarc::p!("\nntarc: panic: {}\n", info.message());
    loop {}
}
