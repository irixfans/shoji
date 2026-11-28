//! The Rust half of the IA-64 C ABI test: the same types and functions as abi.c. Rust calls C
//! (ids 0..87), `c_run` calls Rust back (ids 200 and up), and the EFI entry prints the failures.
#![no_std]
#![allow(unused_assignments)]

use core::ffi::c_void;

#[repr(C)]
pub struct TextOutput {
    reset: unsafe extern "C" fn(*mut TextOutput, bool) -> usize,
    output_string: unsafe extern "C" fn(*mut TextOutput, *const u16) -> usize,
}

/// The EFI 1.10 system table, up to the console output protocol.
#[repr(C)]
pub struct SystemTable {
    header: [u64; 3],
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: *mut c_void,
    con_in: *mut c_void,
    console_out_handle: *mut c_void,
    con_out: *mut TextOutput,
}

static mut CHECKS: u32 = 0;
static mut FAILED: [u16; 64] = [0; 64];
static mut NFAILED: usize = 0;

#[unsafe(no_mangle)]
pub extern "C" fn abi_check(id: i32, ok: i32) {
    unsafe {
        CHECKS += 1;
        if ok == 0 && NFAILED < 64 {
            FAILED[NFAILED] = id as u16;
            NFAILED += 1;
        }
    }
}

static mut SYSTEM_TABLE: *const SystemTable = core::ptr::null();

/// Prints through the console output protocol, in pieces that fit a NUL-terminated UCS-2 buffer
fn say(s: &str) {
    let st = unsafe { &*SYSTEM_TABLE };
    let mut buf = [0u16; 64];
    for chunk in s.as_bytes().chunks(63) {
        for (d, c) in buf.iter_mut().zip(chunk) {
            *d = *c as u16;
        }
        buf[chunk.len()] = 0;
        unsafe { ((*st.con_out).output_string)(st.con_out, buf.as_ptr()) };
    }
}

fn say_num(mut n: u64) {
    let mut buf = [0u8; 20];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    say(core::str::from_utf8(&buf[i..]).unwrap_or("?"));
}

fn check(id: i32, ok: bool) {
    abi_check(id, ok as i32);
}

fn expect(n: i64, seed: i64) -> i64 {
    (0..n).map(|i| (i + 1) * (seed + i)).sum()
}

unsafe extern "C" {
    fn c_va_sum(n: i32, ...) -> i64;
    fn c_run();
}

macro_rules! agg {
    ($(#[$m:meta])* $T:ident { $($f:ident: $t:ty),+ }, $idx:expr,
     $mk:ident $sum:ident $mix:ident $many:ident, $cmk:ident $csum:ident $cmix:ident $cmany:ident,
     $run:ident) => {
        $(#[$m])*
        #[repr(C)]
        #[derive(Clone, Copy)]
        pub struct $T { $($f: $t),+ }

        #[unsafe(no_mangle)]
        pub extern "C" fn $mk(seed: i64) -> $T {
            let mut i = 0;
            $T { $($f: { let r = (seed + i) as $t; i += 1; r }),+ }
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn $sum(v: $T) -> i64 {
            let w = [$(v.$f as i64),+];
            w.iter().enumerate().map(|(i, x)| (i as i64 + 1) * x).sum()
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn $mix(a: i64, b: i8, v: $T, d: f64, s: i16, w: $T, f: f32) -> i64 {
            a + b as i64 + 3 * $sum(v) + d as i64 + s as i64 + 5 * $sum(w) + f as i64
        }
        #[unsafe(no_mangle)]
        pub extern "C" fn $many(
            a1: i64, a2: i64, a3: i64, a4: i64, a5: i64, a6: i64, x: $T, y: $T, a7: i64,
        ) -> i64 {
            a1 + 2 * a2 + 3 * a3 + 4 * a4 + 5 * a5 + 6 * a6 + 7 * $sum(x) + 11 * $sum(y) + 13 * a7
        }

        unsafe extern "C" {
            fn $cmk(seed: i64) -> $T;
            fn $csum(v: $T) -> i64;
            fn $cmix(a: i64, b: i8, v: $T, d: f64, s: i16, w: $T, f: f32) -> i64;
            fn $cmany(
                a1: i64, a2: i64, a3: i64, a4: i64, a5: i64, a6: i64, x: $T, y: $T, a7: i64,
            ) -> i64;
        }

        fn $run() {
            let n = [$(stringify!($f)),+].len() as i64;
            let id = 4 * $idx;
            let (v, w) = (unsafe { $cmk(7) }, $mk(5));
            let (want, want5) = (expect(n, 7), expect(n, 5));
            check(id, $sum(v) == want);
            check(id + 1, unsafe { $csum(w) } == want5);
            check(id + 2, unsafe { $cmix(3, -4, v, 9.0, -6, w, 11.0) }
                == 3 - 4 + 3 * want + 9 - 6 + 5 * want5 + 11);
            check(id + 3, unsafe { $cmany(1, 2, 3, 4, 5, 6, v, w, 8) }
                == 1 + 4 + 9 + 16 + 25 + 36 + 7 * want + 11 * want5 + 13 * 8);
        }
    };
}

agg!(S1 { a: i8 }, 0, r_mk_S1 r_sum_S1 r_mix_S1 r_many_S1, c_mk_S1 c_sum_S1 c_mix_S1 c_many_S1, run_s1);
agg!(S3 { a: i8, b: i8, c: i8 }, 1, r_mk_S3 r_sum_S3 r_mix_S3 r_many_S3, c_mk_S3 c_sum_S3 c_mix_S3 c_many_S3, run_s3);
agg!(S12 { a: i32, b: i32, c: i32 }, 2, r_mk_S12 r_sum_S12 r_mix_S12 r_many_S12, c_mk_S12 c_sum_S12 c_mix_S12 c_many_S12, run_s12);
agg!(S16 { a: i64, b: i64 }, 3, r_mk_S16 r_sum_S16 r_mix_S16 r_many_S16, c_mk_S16 c_sum_S16 c_mix_S16 c_many_S16, run_s16);
agg!(S24 { a: i64, b: i64, c: i64 }, 4, r_mk_S24 r_sum_S24 r_mix_S24 r_many_S24, c_mk_S24 c_sum_S24 c_mix_S24 c_many_S24, run_s24);
agg!(S32 { a: i64, b: i64, c: i64, d: i64 }, 5, r_mk_S32 r_sum_S32 r_mix_S32 r_many_S32, c_mk_S32 c_sum_S32 c_mix_S32 c_many_S32, run_s32);
agg!(S40 { a: i64, b: i64, c: i64, d: i64, e: i64 }, 6, r_mk_S40 r_sum_S40 r_mix_S40 r_many_S40, c_mk_S40 c_sum_S40 c_mix_S40 c_many_S40, run_s40);
agg!(#[repr(align(16))] A16 { a: i64 }, 7, r_mk_A16 r_sum_A16 r_mix_A16 r_many_A16, c_mk_A16 c_sum_A16 c_mix_A16 c_many_A16, run_a16);
agg!(#[repr(align(16))] A32 { a: i64, b: i64, c: i64 }, 8, r_mk_A32 r_sum_A32 r_mix_A32 r_many_A32, c_mk_A32 c_sum_A32 c_mix_A32 c_many_A32, run_a32);
agg!(MX { a: f32, b: f64 }, 9, r_mk_MX r_sum_MX r_mix_MX r_many_MX, c_mk_MX c_sum_MX c_mix_MX c_many_MX, run_mx);
agg!(IF { a: i32, b: f32 }, 10, r_mk_IF r_sum_IF r_mix_IF r_many_IF, c_mk_IF c_sum_IF c_mix_IF c_many_IF, run_if);
agg!(CD { a: i8, b: f64 }, 11, r_mk_CD r_sum_CD r_mix_CD r_many_CD, c_mk_CD c_sum_CD c_mix_CD c_many_CD, run_cd);
agg!(F1 { a: f32 }, 12, r_mk_F1 r_sum_F1 r_mix_F1 r_many_F1, c_mk_F1 c_sum_F1 c_mix_F1 c_many_F1, run_f1);
agg!(F2 { a: f32, b: f32 }, 13, r_mk_F2 r_sum_F2 r_mix_F2 r_many_F2, c_mk_F2 c_sum_F2 c_mix_F2 c_many_F2, run_f2);
agg!(F3 { a: f32, b: f32, c: f32 }, 14, r_mk_F3 r_sum_F3 r_mix_F3 r_many_F3, c_mk_F3 c_sum_F3 c_mix_F3 c_many_F3, run_f3);
agg!(F8 { a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32, h: f32 }, 15, r_mk_F8 r_sum_F8 r_mix_F8 r_many_F8, c_mk_F8 c_sum_F8 c_mix_F8 c_many_F8, run_f8);
agg!(F9 { a: f32, b: f32, c: f32, d: f32, e: f32, f: f32, g: f32, h: f32, i: f32 }, 16, r_mk_F9 r_sum_F9 r_mix_F9 r_many_F9, c_mk_F9 c_sum_F9 c_mix_F9 c_many_F9, run_f9);
agg!(D1 { a: f64 }, 17, r_mk_D1 r_sum_D1 r_mix_D1 r_many_D1, c_mk_D1 c_sum_D1 c_mix_D1 c_many_D1, run_d1);
agg!(D2 { a: f64, b: f64 }, 18, r_mk_D2 r_sum_D2 r_mix_D2 r_many_D2, c_mk_D2 c_sum_D2 c_mix_D2 c_many_D2, run_d2);
agg!(D4 { a: f64, b: f64, c: f64, d: f64 }, 19, r_mk_D4 r_sum_D4 r_mix_D4 r_many_D4, c_mk_D4 c_sum_D4 c_mix_D4 c_many_D4, run_d4);
agg!(D8 { a: f64, b: f64, c: f64, d: f64, e: f64, f: f64, g: f64, h: f64 }, 20, r_mk_D8 r_sum_D8 r_mix_D8 r_many_D8, c_mk_D8 c_sum_D8 c_mix_D8 c_many_D8, run_d8);
agg!(D9 { a: f64, b: f64, c: f64, d: f64, e: f64, f: f64, g: f64, h: f64, i: f64 }, 21, r_mk_D9 r_sum_D9 r_mix_D9 r_many_D9, c_mk_D9 c_sum_D9 c_mix_D9 c_many_D9, run_d9);

fn run_all() {
    run_s1(); run_s3(); run_s12(); run_s16(); run_s24(); run_s32(); run_s40(); run_a16();
    run_a32(); run_mx(); run_if(); run_cd(); run_f1(); run_f2(); run_f3(); run_f8(); run_f9();
    run_d1(); run_d2(); run_d4(); run_d8(); run_d9();
    // named int, then an i64, an f64 and an i32 per round: 10*1 + 2*2 + 3*3 + 20*2 + 4*3 + 5*4 = 95
    check(90, unsafe { c_va_sum(2, 10i64, 2.0f64, 3i32, 20i64, 4.0f64, 5i32) } == 95);
    unsafe { c_run() };
}

#[unsafe(no_mangle)]
pub extern "C" fn _entry(_image: *mut c_void, st: *const SystemTable) -> usize {
    unsafe { SYSTEM_TABLE = st };
    run_all();
    let (checks, nfailed, failed) = unsafe { (CHECKS, NFAILED, FAILED) };
    // SGI's console dropped the end of some lines on QEMU; this order and these pieces printed whole
    for id in &failed[..nfailed] {
        say("failed check ");
        say_num(*id as u64);
    }
    say("ia64 abi: ");
    say_num(checks as u64);
    say(" checks, ");
    say_num(nfailed as u64);
    say(" failed\r\n");
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
