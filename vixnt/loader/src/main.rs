//! The loader's PROM entry. The PROM calls it as a stdcall ARC client in flat protected mode with
//! paging on and interrupts off; the compiler's `ret $0xc` hands the status back.
#![no_std]
#![no_main]

mod arc;
mod boot;
mod bootreg;
mod disk;
mod enter;
mod file;
mod heap;
mod hive;
mod log;
mod modules;
mod pe;
mod place;
mod rt;
mod selftest;
mod tree;
mod xp;

use core::fmt::Write;
use core::panic::PanicInfo;

/// The PROM redraws its menu as soon as a client returns, so hold the screen for a screendump.
const PAUSE: u32 = 5;
/// The last line on COM2, followed by the status the loader returns.
const EXIT_LINE: &str = "vixnt-loader: exit status";

#[unsafe(no_mangle)]
pub extern "system" fn arc_main(argc: u32, argv: *const *const u8, _envp: *const *const u8) -> u32 {
    let mut out = log::Log::new();
    let _ = write!(out, "vixnt loader: hello from an ARC client, argc {argc}\r\n");
    if argc > 0 {
        let _ = write!(out, "argv[0] = {}\r\n", unsafe { arc::cstr(*argv) });
    }
    let opts = arc::getenv(b"OSLoadOptions\0").unwrap_or("");
    let _ = write!(out, "OSLoadOptions = {opts}\r\n");
    let status = if argc == 0 {
        arc::ESUCCESS
    } else if modules::has_switch(opts, "SELFTEST") {
        // milestone 2's file-layer check; the default builds the loader block and starts the kernel
        if selftest::run(&mut out, unsafe { arc::cstr(*argv) }) { arc::ESUCCESS } else { arc::EIO }
    } else if modules::has_switch(opts, "M3") {
        // milestone 3: map the images and stop
        modules::run(&mut out, unsafe { arc::cstr(*argv) })
    } else {
        boot::run(&mut out, argc, argv)
    };
    let _ = write!(out, "returning to the PROM in {PAUSE} s\r\n");
    let t0 = arc::relative_time();
    while arc::relative_time().wrapping_sub(t0) < PAUSE {}
    // the PROM's own "exits with a status" text does not always show, so boot-check reads this line
    let _ = write!(out, "{EXIT_LINE} {status}\r\n");
    status
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let _ = write!(log::Log::new(), "vixnt loader: panic: {info}\r\n");
    loop {
        core::hint::spin_loop();
    }
}
