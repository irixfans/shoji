//! The Win32 program: one pinned thread a processor, then the same work again on the other processor.

use core::ffi::c_void;
use core::hint::black_box;
use core::ptr::{null, null_mut, read_volatile, write_volatile};

use crate::perf::{record, Cpu};
use crate::report::{phase, reference, Report};
use crate::work::{block, run, share_ok, MS};

type Handle = *mut c_void;

extern "system" {
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn WriteFile(h: Handle, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn FlushFileBuffers(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetSystemInfo(info: *mut [u32; 9]);
    fn GetCurrentThread() -> Handle;
    fn SetThreadAffinityMask(thread: Handle, mask: u32) -> u32;
    fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
    fn CreateThread(security: *const c_void, stack: u32, entry: extern "system" fn(*mut c_void) -> u32, param: *mut c_void, flags: u32, id: *mut u32) -> Handle;
    fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    fn NtQuerySystemTime(time: *mut i64) -> i32;
    fn NtQuerySystemInformation(class: u32, buf: *mut u8, len: u32, ret: *mut u32) -> i32;
}

const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;
const THREAD_PRIORITY_HIGHEST: i32 = 2;
const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: u32 = 8;
const INFINITE: u32 = u32::MAX;
/// How long each processor's pinned thread runs: 300 clock ticks at 10 ms, enough for the share to mean something.
const SPAN: i64 = 3000 * MS;
/// Processors the Octane has.
const CPUS: u32 = 2;

/// What a pinned thread is asked and what it answers; on the main thread's stack, read after the thread is waited for.
#[repr(C)]
struct Job {
    mask: u32,
    /// 0: run until `span` has passed and count the blocks. Otherwise: run exactly this many.
    blocks: u32,
    sum: u32,
    pinned: u32,
}

fn now() -> i64 {
    let mut t = 0i64;
    unsafe { NtQuerySystemTime(&mut t) };
    t
}

extern "system" fn worker(p: *mut c_void) -> u32 {
    unsafe {
        let job = p as *mut Job;
        let mask = read_volatile(&(*job).mask);
        write_volatile(&mut (*job).pinned, SetThreadAffinityMask(GetCurrentThread(), mask));
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let fixed = read_volatile(&(*job).blocks);
        let (mut x, mut sum, mut n) = (1u32, 0u32, 0u32);
        if fixed == 0 {
            let t0 = now();
            while now() - t0 < SPAN {
                (x, sum) = block(x, sum);
                n += 1;
            }
        } else {
            while n < fixed {
                (x, sum) = block(x, sum);
                n += 1;
            }
        }
        black_box(x);
        write_volatile(&mut (*job).blocks, n);
        write_volatile(&mut (*job).sum, sum);
    }
    0
}

/// Runs `job` on a new thread and waits for it. False when no thread could be made.
unsafe fn on_thread(job: &mut Job) -> bool {
    let h = CreateThread(null(), 0, worker, job as *mut Job as *mut c_void, 0, null_mut());
    if h.is_null() {
        return false;
    }
    WaitForSingleObject(h, INFINITE);
    CloseHandle(h);
    true
}

unsafe fn counters(cpus: usize) -> [Cpu; 2] {
    let mut buf = [0u8; 256];
    let mut len = 0u32;
    let mut out = [Cpu::default(); 2];
    if NtQuerySystemInformation(SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION, buf.as_mut_ptr(), buf.len() as u32, &mut len) >= 0 {
        for (i, o) in out.iter_mut().enumerate().take(cpus) {
            *o = record(&buf, len as usize, cpus, i).unwrap_or_default();
        }
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon finish and the shell's own painting settle first
    Sleep(10_000);
    let mut r = Report::new();
    let mut info = [0u32; 9];
    GetSystemInfo(&mut info);
    let cpus = info[5];
    r.text(b"MPTEST: processors ").dec(cpus).line();
    for cpu in 0..cpus.min(CPUS) {
        let before = counters(cpus as usize);
        let t0 = now();
        let mut job = Job { mask: 1 << cpu, blocks: 0, sum: 0, pinned: 0 };
        let made = on_thread(&mut job);
        let t1 = now();
        let after = counters(cpus as usize);
        let user = after[cpu as usize].user - before[cpu as usize].user;
        let irq = [after[0].interrupts.wrapping_sub(before[0].interrupts), after[1].interrupts.wrapping_sub(before[1].interrupts)];
        let ok = made && job.pinned != 0;
        phase(&mut r, cpu, ok, job.blocks, job.sum, (user / MS) as u32, ((t1 - t0) / MS) as u32, ok && share_ok(user, t1 - t0), irq);
        reference(&mut r, cpu, run(job.blocks), job.sum);
    }
    r.text(b"MPTEST: done").line();
    let f = CreateFileA(b"D:\\MPTEST.TXT\0".as_ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut());
    let mut w = 0u32;
    WriteFile(f, r.b.as_ptr(), r.n as u32, &mut w, null_mut());
    FlushFileBuffers(f);
    CloseHandle(f);
    Sleep(600_000);
    ExitProcess(0)
}

// No C runtime is linked: the compiler's block fills and copies call these.
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = c as u8;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = *src.add(i);
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
