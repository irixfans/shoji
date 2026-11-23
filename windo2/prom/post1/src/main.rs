//! The `post1` segment image: the library linked by link.ld. On a host build
//! this is an empty program so that `cargo test` can build the package.

#![cfg_attr(target_arch = "mips", no_std, no_main)]

use post1 as _;

#[cfg(target_arch = "mips")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

#[cfg(not(target_arch = "mips"))]
fn main() {}
