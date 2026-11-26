#![no_std]
#![no_main]

use ip35prom as _;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
