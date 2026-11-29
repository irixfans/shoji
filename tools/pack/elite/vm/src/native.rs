//! The interpreter on the PROM: memory is the machine's, native calls are plain calls, and a stub at each converted
//! function's old address jumps to `elite_enter` with the function's bytecode offset in t0.
use crate::{Host, Image, run};
use core::arch::naked_asm;

pub struct Native;

impl Host for Native {
    unsafe fn rd(&mut self, a: u64, n: u32) -> u64 {
        unsafe {
            match n {
                1 => *(a as *const u8) as u64,
                2 => u16::from_be((a as *const u16).read_unaligned()) as u64,
                4 => u32::from_be((a as *const u32).read_unaligned()) as u64,
                _ => u64::from_be((a as *const u64).read_unaligned()),
            }
        }
    }

    unsafe fn wr(&mut self, a: u64, n: u32, v: u64) {
        unsafe {
            match n {
                1 => *(a as *mut u8) = v as u8,
                2 => (a as *mut u16).write_unaligned((v as u16).to_be()),
                4 => (a as *mut u32).write_unaligned((v as u32).to_be()),
                _ => (a as *mut u64).write_unaligned(v.to_be()),
            }
        }
    }

    unsafe fn call(&mut self, f: u64, a: [u64; 8], sp: u64) -> u64 {
        unsafe {
            elite_sp = sp;
            let f: extern "C" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> u64 = core::mem::transmute(f);
            f(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7])
        }
    }
}

unsafe extern "C" {
    /// Placed by the packer next to the bytecode.
    static elite_image: Image;
    static elite_stack_end: u64;
}
/// The cold code's stack pointer while it is out in native code, 0 when no `run` is active.
#[unsafe(no_mangle)]
static mut elite_sp: u64 = 0;

#[unsafe(no_mangle)]
unsafe extern "C" fn elite_enter_rs(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64, off: u64) -> u64 {
    unsafe {
        let outer = elite_sp;
        let r = run(&mut Native, &elite_image, off as u32, [a0, a1, a2, a3, a4, a5, a6, a7], if outer == 0 { elite_stack_end } else { outer });
        elite_sp = outer;
        r
    }
}

/// A stub is `lui t0,hi; j elite_enter; ori t0,t0,lo`. n64 passes the ninth argument on the stack.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn elite_enter() {
    naked_asm!(
        ".set noreorder",
        "daddiu $29,$29,-32",
        "sd $31,16($29)",
        "sd $12,0($29)",
        "jal {rs}",
        "nop",
        "ld $31,16($29)",
        "jr $31",
        "daddiu $29,$29,32",
        rs = sym elite_enter_rs,
    )
}
