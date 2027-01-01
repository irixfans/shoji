/// The flash's first instruction, in our image our own first stage.
const RESET: usize = 0xbfc0_0000;

/// # Safety
/// It starts the PROM again.
#[no_mangle]
pub unsafe extern "C" fn restart_prom() {
    let reset: unsafe extern "C" fn(i32, i32) = core::mem::transmute(RESET);
    reset(7, 0);
}
