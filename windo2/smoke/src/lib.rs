//! windo2 smoke driver: DriverEntry calls a function that faults, and NT must unwind through
//! it with the generated .pdata and resume at a recovery label. The registry says how it went.
#![no_std]
#![feature(asm_experimental_arch)]

use core::arch::global_asm;
use core::ffi::c_void;
use core::panic::PanicInfo;

type NtStatus = i32;
const RTL_REGISTRY_ABSOLUTE: u32 = 0;
const REG_SZ: u32 = 1;
/// EXCEPTION_UNWINDING | EXCEPTION_EXIT_UNWIND: the handler is called again while unwinding.
const UNWIND_FLAGS: u32 = 0x2 | 0x4;
const EXCEPTION_CONTINUE_SEARCH: u32 = 1;
const SENTINEL: u32 = 0x5a5a_1234;

extern "C" {
    fn DbgPrint(fmt: *const u8, ...) -> u32;
    fn RtlWriteRegistryValue(rel: u32, path: *const u16, name: *const u16, ty: u32, data: *const c_void, len: u32) -> NtStatus;
    fn RtlUnwind(target_frame: *mut c_void, target_ip: *mut c_void, record: *mut ExceptionRecord, return_value: *mut c_void);
    /// Address of the recovery label in DriverEntry.
    static w2_recover_ip: *mut c_void;
}

/// A NUL-terminated UTF-16 string from an ASCII literal, at compile time.
macro_rules! wstr {
    ($s:expr) => {{
        const B: &[u8] = concat!($s, "\0").as_bytes();
        static W: [u16; B.len()] = {
            let mut out = [0u16; B.len()];
            let mut i = 0;
            while i < B.len() {
                out[i] = B[i] as u16;
                i += 1;
            }
            out
        };
        &W
    }};
}

static KEY: &[u16] = wstr!("\\Registry\\Machine\\System\\CurrentControlSet\\Services\\w2smoke");
static MARKER: &[u16] = wstr!("Marker");
static EXCEPTION: &[u16] = wstr!("Exception");
static RAN: &[u16] = wstr!("driver ran");
static OK: &[u16] = wstr!("unwound, s1 restored");
static BAD: &[u16] = wstr!("unwound, s1 lost");

fn write(name: &[u16], value: &[u16]) {
    unsafe {
        RtlWriteRegistryValue(RTL_REGISTRY_ABSOLUTE, KEY.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), core::mem::size_of_val(value) as u32);
    }
}

#[repr(C)]
pub struct ExceptionRecord {
    code: u32,
    flags: u32,
    record: *mut ExceptionRecord,
    address: *mut c_void,
}

#[no_mangle]
pub extern "C" fn w2_note_start() {
    unsafe { DbgPrint(b"w2smoke: DriverEntry\n\0".as_ptr()) };
    write(MARKER, RAN);
}

/// Reached after the unwind; `s1` is what DriverEntry's callee-saved register holds then.
#[no_mangle]
pub extern "C" fn w2_note_recovered(s1: u32) {
    write(EXCEPTION, if s1 == SENTINEL { OK } else { BAD });
}

/// DriverEntry's exception handler: on the first pass unwind to the recovery label.
#[no_mangle]
pub unsafe extern "C" fn w2_handler(rec: *mut ExceptionRecord, frame: *mut c_void, _ctx: *mut c_void, _dispatch: *mut c_void) -> u32 {
    if (*rec).flags & UNWIND_FLAGS != 0 {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    RtlUnwind(frame, w2_recover_ip, rec, core::ptr::null_mut());
    EXCEPTION_CONTINUE_SEARCH
}

global_asm!(
    ".set push",
    ".set noreorder",
    ".text",
    ".globl DriverEntry",
    "DriverEntry:",
    "  addiu $29, $29, -32",
    "  sw $31, 28($29)",
    "  sw $16, 24($29)",
    "  sw $17, 20($29)",
    "  lui $17, 0x5a5a",
    "  ori $17, $17, 0x1234",
    "  jal w2_note_start",
    "  nop",
    "  jal w2_faulting",
    "  move $4, $0",
    "  b 2f",
    "  move $2, $0",
    ".Lrecover:",
    "  jal w2_note_recovered",
    "  move $4, $17",
    "  move $2, $0",
    "2:",
    "  lw $17, 20($29)",
    "  lw $16, 24($29)",
    "  lw $31, 28($29)",
    "  jr $31",
    "  addiu $29, $29, 32",
    // The function that faults: clobbers $17, which unwinding must restore.
    ".globl w2_faulting",
    "w2_faulting:",
    "  addiu $29, $29, -24",
    "  sw $31, 20($29)",
    "  sw $17, 16($29)",
    "  li $17, 0xdead",
    "  lw $2, 0($4)",
    "  nop",
    "  lw $17, 16($29)",
    "  lw $31, 20($29)",
    "  jr $31",
    "  addiu $29, $29, 24",
    // one record per function with a handler: function, handler, handler data
    ".section .rdata,\"dr\"",
    ".globl w2_recover_ip",
    "w2_recover_ip:",
    "  .word .Lrecover",
    ".section .w2seh,\"dr\"",
    "  .word DriverEntry",
    "  .word w2_handler",
    "  .word 0",
    ".set pop",
);

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
