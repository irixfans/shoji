//! devarc: the bring-up and diagnostics firmware, one machine per build, chosen by feature.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

#[cfg(all(feature = "chain", not(any(feature = "ip27", feature = "ip35", feature = "ip30", feature = "ip22"))))]
compile_error!("the chain feature is entered from a PROM or boot block: build it with ip27, ip35, ip30 or ip22");

#[cfg(all(any(feature = "fuel", feature = "pic"), not(feature = "ip35")))]
compile_error!("the fuel and pic features are boards of the ip35 stage");
#[cfg(all(feature = "fuel", feature = "pic"))]
compile_error!("the fuel and pic boards are exclusive");

#[cfg(all(feature = "impact", not(feature = "ip30")))]
compile_error!("the impact feature is the Octane's: build it with ip30");
#[cfg(all(feature = "impact", feature = "vpro"))]
compile_error!("the impact and vpro boards are exclusive");

#[cfg(not(any(feature = "ip27", feature = "ip22", feature = "ip35", feature = "ip30", feature = "o2", feature = "o2prom")))]
compile_error!("select a machine feature: ip27, ip22, ip35, ip30, o2 or o2prom");
#[cfg(all(feature = "ramdisk", not(any(feature = "o2", feature = "ip27", feature = "ip22"))))]
compile_error!("the RAM-disk mode is for the o2, ip27 and ip22 boards");
#[cfg(all(feature = "irix", not(feature = "ip35")))]
compile_error!("the way back to IRIX is the IP35 family's: build it with ip35");
#[cfg(all(feature = "ramdisk", feature = "chain"))]
compile_error!("the chain loader stages no RAM disk");
// at most one machine: the features are pairwise exclusive
const _: () = assert!(
    cfg!(feature = "ip27") as u8 + cfg!(feature = "ip22") as u8 + cfg!(feature = "ip35") as u8 + cfg!(feature = "ip30") as u8
        + cfg!(feature = "o2") as u8 + cfg!(feature = "o2prom") as u8 == 1,
    "select one machine feature"
);

#[cfg(feature = "o2")]
mod aic;
#[cfg(feature = "o2")]
mod aic7880_seq;
#[cfg(feature = "o2")]
mod gbe;
#[cfg(any(feature = "o2", feature = "o2prom"))]
mod o2tree;
#[cfg(feature = "ip22")]
mod ip22;
#[cfg(feature = "ip27")]
mod ip27;
#[cfg(feature = "ip30")]
mod ip30;
// The Origin 350 reads through the ISP12160 only: the XBridge and ISP1040 code stays compiled for the shared disk types.
#[cfg(feature = "ip35")]
#[cfg_attr(feature = "pic", allow(dead_code))]
mod ip35;
// the Origin 300's way back to IRIX allocates (nodeflash)
#[cfg(feature = "irix")]
extern crate alloc;
#[cfg(any(feature = "ip27", feature = "ip35", feature = "ip30"))]
#[cfg_attr(feature = "pic", allow(dead_code))]
mod isp;
#[cfg(feature = "isp12160")]
mod isp12160;
#[cfg(feature = "o2")]
mod o2;
#[cfg(feature = "ramdisk")]
mod ramdisk;
#[cfg(any(feature = "ip27", feature = "kona-display", all(feature = "ip30", any(feature = "vpro", feature = "impact")), all(feature = "ip35", feature = "vpro"), all(feature = "ip22", feature = "impact-gio")))]
mod shadow;
#[cfg(feature = "o2prom")]
mod o2prom;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    #[cfg(feature = "irix")]
    if ip35::serving() {
        loop {}
    }
    say(info);
    loop {}
}

// Out of line: the way back to IRIX's closure check stops at the handler and cannot follow the format strings.
#[inline(never)]
fn say(info: &core::panic::PanicInfo) {
    match info.location() {
        Some(l) => arcfw::p!("\ndevarc: panic at {}:{}: {}\n", l.file(), l.line(), info.message()),
        None => arcfw::p!("\ndevarc: panic: {}\n", info.message()),
    }
}
