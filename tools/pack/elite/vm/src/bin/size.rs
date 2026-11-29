//! Links the interpreter and its entry shim the way a PROM would, so that `llvm-size` counts every byte it reaches.
#![no_std]
#![no_main]

use elitevm::Image;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

// Stand-ins for what the packer puts next to the bytecode. Mutable so that nothing is folded into the interpreter.
#[unsafe(no_mangle)]
static mut elite_image: Image = Image { code: core::ptr::null(), len: 0, shapes: core::ptr::null(), calls: core::ptr::null(), native: 0 };
#[unsafe(no_mangle)]
static mut elite_stack_end: u64 = 0;
