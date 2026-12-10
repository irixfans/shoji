//! The cache-error routine (target only). The vector is in o2hw's assembly.
//!
//! `KeSetCacheErrorRoutine` stores the routine's address OR 0xa0000000 at physical 0x400 and the cache-error vector jumps
//! there: it runs uncached with ERL set and nothing about the caches to be trusted. The stub saves the CP0 registers to the
//! uncached alias of a HAL-owned area, moves the stack into it and runs `w2_cache_error` through the same alias. NOT run:
//! QEMU models no caches, so no guest can raise it.
use crate::fault;
use crate::nt::*;
use o2hw::Mmio;

/// `WINE`: parameters are CacheErr, ErrorEPC and PRId.
const CACHE_ERROR_BUGCHECK: u32 = 0x5749_4e45;

#[repr(C, align(128))]
pub struct CacheErrArea(pub [u64; 1024]);

#[no_mangle]
pub static mut W2_CACHE_ERR_AREA: CacheErrArea = CacheErrArea([0; 1024]);

extern "C" {
    pub fn w2_cache_error_vector();
}

#[no_mangle]
pub unsafe extern "C" fn w2_cache_error(area: *const fault::CacheErrState) -> ! {
    let st = *area;
    let mut b = Mmio;
    for &c in fault::describe_cache(&st).bytes() {
        crate::kd::put_byte(&mut b, c);
    }
    bug_check(CACHE_ERROR_BUGCHECK, st.cache_err as u32, st.error_epc as u32, st.prid as u32, 0)
}

/// Routes cache errors to the HAL's routine.
pub unsafe fn install_cache_error_routine() {
    KeSetCacheErrorRoutine(w2_cache_error_vector);
}
