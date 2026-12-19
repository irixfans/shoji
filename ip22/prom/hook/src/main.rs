//! The os_type check for the Indy and Indigo2 PROMs' big-endian half in the one-image layout (`tools/pack/ip22dual.py`). SGI's board bring-up calls the
//! automatic boot once the console is up; the packer points that call at a veneer in the RAM image, which calls `os_type_hook` here, from flash,
//! and then goes on to the automatic boot. The check is `ostype.rs`'s, as the little-endian half runs it; a switch to NT does not come back.
#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

#[path = "../../src/ostype.rs"]
mod ostype;

use core::ptr::read_volatile;

unsafe extern "C" {
    /// The PROM's printf, at its RAM address from the link (build.rs).
    fn prom_printf(fmt: u32);
}

/// Called through a pointer: the flash and the PROM's RAM copy are in different 256 MiB regions, which a `jal` cannot reach.
static PRINTF: unsafe extern "C" fn(u32) = prom_printf;

struct Prom;

impl ostype::board::Console for Prom {
    fn say(&mut self, text: &'static [u8]) {
        unsafe { (read_volatile(&PRINTF))(text.as_ptr() as u32) }
    }
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.start")]
pub extern "C" fn os_type_hook() {
    ostype::early_check(&mut ostype::board::Ip22::new(Prom, ostype::board::indigo2()));
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
