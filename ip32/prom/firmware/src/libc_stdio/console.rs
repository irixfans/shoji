//! The console side of SGI's stdio: the per-CPU line buffer behind printf, character output with
//! tab and newline handling, the line editor, the terminal control strings and the cursor notices.

#![allow(unused_unsafe)]

use core::ffi::VaList;
use core::mem::MaybeUninit;
use core::ptr;

use super::format::{self, Args, RawArgs};
use crate::rt::Global;

/// ARCS file ids of the console.
const CONSOLE_IN: u32 = 0;
const CONSOLE_OUT: u32 = 1;

const BELL: u32 = 7;
const BACKSPACE: u32 = 8;
const TAB: u32 = 9;
const NEWLINE: u32 = 10;
const CARRIAGE_RETURN: u32 = 13;

/// One CPU's stdio state, 128 bytes: the line buffer's write pointer, its start, its size, the
/// bytes written to the console by the current call, the cursor column and the sprintf write pointer.
#[repr(C)]
struct StdioState {
    cur: u32,
    start: u32,
    size: u32,
    total: u32,
    column: i32,
    sprintf_out: u32,
    unused: [u32; 26],
}

const _: () = assert!(core::mem::size_of::<StdioState>() == 128);

static FIRST_CPU_STATE: Global<StdioState> = Global::new(StdioState {
    cur: 0,
    start: 0,
    size: 0,
    total: 0,
    column: 0,
    sprintf_out: 0,
    unused: [0; 26],
});

/// The state array, one entry per CPU: the first CPU's static entry until `libsc_init_cpu_state` allocates.
static CPU_STATES: Global<*mut StdioState> = Global::new(&raw const FIRST_CPU_STATE as *mut StdioState);

/// Set by `open_console` once the console descriptors work and cleared by `init_firmware_services`;
/// until then output takes the raw route when the firmware runs from RAM.
pub static STDIO_DESCRIPTORS_OPEN: Global<u32> = Global::new(0);
/// A character sink installed by `set_print_state_word`; `printf_console_buffered_b` uses it in place of the console.
static PRINT_SINK: Global<u32> = Global::new(0);
/// The context `jump_to_saved_context` returns to; its owner saves it with `setjmp`.
pub static SAVED_CONTEXT: Global<[u32; 13]> = Global::new([0; 13]);

/// Progress spinner: calls per step, the step so far, the calls since the last step.
static SPINNER_INTERVAL: Global<u32> = Global::new(0);
static SPINNER_PHASE: Global<i32> = Global::new(0);
static SPINNER_CALLS: Global<u32> = Global::new(0);
// 0x8105fa20
const SPINNER_CHARS: [u8; 4] = *b"|/-\\";

/// 1 centres printed lines in 80 columns; otherwise lines are indented by the margin.
static CENTER_MODE: Global<u32> = Global::new(0);
static LEFT_MARGIN: Global<i32> = Global::new(0);

// 0x81053610, 0x81053620, 0x81053628, 0x8105362c, 0x81053634
const SPINNER_CELL: &[u8] = b"   \0";
const REPRINT_FORMAT: &[u8] = b"^R\n%s%s\0";
const PROMPT: &[u8] = b"? \0";
const KILL_FORMAT: &[u8] = b"^U\n%s\0";
// 0x810537f0 to 0x81053810
const CLEAR_SCREEN: &[u8] = b"\x1b[2J\x1b[H\0";
const HIDE_CURSOR: &[u8] = b"\x1b[25l\0";
const SHOW_CURSOR: &[u8] = b"\x1b[25h\0";
const ATTRIBUTE_ON: &[u8] = b"\x1b[33h\0";
const ATTRIBUTE_OFF: &[u8] = b"\x1b[32h\0";
// 0x81053678 to 0x81053688: how putc_control_chars shows backspace, formfeed, newline, return and tab
const SHOWN_BACKSPACE: &[u8] = b"\\b\0";
const SHOWN_FORMFEED: &[u8] = b"\\f\0";
const SHOWN_NEWLINE: &[u8] = b"\\n\0";
const SHOWN_RETURN: &[u8] = b"\\r\0";
const SHOWN_TAB: &[u8] = b"\\t\0";
// 0x81053ca0
const NO_PRIVATE_AREA: &[u8] = b"libsc private area neither init'd nor malloc'd.\0";

impl Args for VaList<'_> {
    fn word(&mut self) -> u32 {
        unsafe { self.next_arg::<u32>() }
    }

    fn dword(&mut self) -> u64 {
        unsafe { self.next_arg::<u64>() }
    }
}

fn cpu_index() -> usize {
    if *STDIO_DESCRIPTORS_OPEN.get() == 0 {
        0
    } else {
        crate::panic_libsc_misc::current_cpu_number() as usize
    }
}

fn state() -> *mut StdioState {
    unsafe { (*CPU_STATES.get()).add(cpu_index()) }
}

fn address_of(p: *mut u8) -> u32 {
    p.expose_provenance() as u32
}

fn pointer_at(a: u32) -> *mut u8 {
    ptr::with_exposed_provenance_mut(a as usize)
}

/// A printable character, space included, for column counting and line editing.
fn is_printable(c: i32) -> bool {
    (0x20..=0x7e).contains(&c) || (0xa0..=0xff).contains(&c)
}

/// Output goes through the ARCS write and the line buffer only when the firmware did not start from
/// RAM or the console descriptors are open.
fn buffered_route() -> bool {
    *crate::start::FIRST_START.get() == 0 || *STDIO_DESCRIPTORS_OPEN.get() != 0
}

fn arcs_write(fd: u32, data: *const u8, len: u32, written: &mut u32) -> u32 {
    unsafe { crate::arcs_io::Write(fd, data, len, written as *mut u32) }
}

fn arcs_read_byte(fd: u32) -> i32 {
    let mut byte = 0u8;
    let mut count = 0u32;
    let status = unsafe { crate::arcs_io::Read(fd, &mut byte as *mut u8, 1, &mut count as *mut u32) };
    if status != 0 || count != 1 { -1 } else { i32::from(byte) }
}

fn is_terminal(fd: u32) -> bool {
    crate::arcs_io::console_query_ioctl(fd) != 0
}

/// Writes one character through the descriptor-1 write, expanding tabs and putting a return before a
/// newline; -1 when the write fails (the character then goes out the raw route).
pub fn putchar_console(c: u32) -> i32 {
    let st = state();
    let byte = c as u8;
    if byte == TAB as u8 {
        loop {
            if putchar_console(0x20) != 0x20 {
                return -1;
            }
            if unsafe { (*st).column } & 7 == 0 {
                break;
            }
        }
        return i32::from(byte);
    }
    if byte == NEWLINE as u8 {
        if putchar_console(CARRIAGE_RETURN) != CARRIAGE_RETURN as i32 {
            return -1;
        }
        unsafe { (*st).column = 0 };
    } else if is_printable(i32::from(byte)) {
        unsafe { (*st).column += 1 };
    }
    if buffered_route() {
        let mut written = 0;
        if arcs_write(CONSOLE_OUT, &byte, 1, &mut written) == 0 && written == 1 {
            return i32::from(byte);
        }
        crate::console_raw_output::putc_raw_console(u32::from(byte));
        -1
    } else {
        crate::console_raw_output::putc_raw_console(u32::from(byte));
        i32::from(byte)
    }
}

/// Writes the line buffer to the console and empties it. 0 when it all went, -1 when the write fell
/// short: the bytes then go out the raw route.
pub fn console_write_buffered() -> i32 {
    let st = state();
    let (cur, start) = unsafe { ((*st).cur, (*st).start) };
    if cur == start {
        return 0;
    }
    let len = cur - start;
    let mut written = 0;
    let result;
    if arcs_write(CONSOLE_OUT, pointer_at(start), len, &mut written) == 0 && written == len {
        unsafe { (*state()).total += written };
        result = 0;
    } else {
        result = -1;
        let mut p = start;
        while p != cur {
            crate::console_raw_output::putc_raw_console(u32::from(unsafe { *pointer_at(p) }));
            p += 1;
        }
    }
    unsafe { (*state()).cur = (*state()).start };
    result
}

/// Adds one character to the line buffer: a tab becomes spaces, a newline becomes newline then
/// return, and the buffer is written out at a newline or when ten bytes from full.
pub fn console_flush_line(c: u32) {
    if !buffered_route() {
        putchar_console(c);
        return;
    }
    let st = state();
    let mut flush = false;
    if c == TAB {
        // SGI tests the column before counting the space, so a tab stops one column past the stop.
        loop {
            put_buffered(0x20);
            let column = unsafe { (*st).column };
            unsafe { (*st).column = column + 1 };
            if column & 7 == 0 {
                break;
            }
        }
    } else if c == NEWLINE {
        put_buffered(NEWLINE as u8);
        put_buffered(CARRIAGE_RETURN as u8);
        unsafe { (*st).column = 0 };
        flush = true;
    } else {
        if is_printable(c as i32) {
            unsafe { (*st).column += 1 };
        }
        put_buffered(c as u8);
    }
    let (cur, start, size) = unsafe { ((*st).cur, (*st).start, (*st).size) };
    if !(cur < size.wrapping_add(start).wrapping_sub(10)) || flush {
        console_write_buffered();
    }
}

fn put_buffered(byte: u8) {
    let st = state();
    unsafe {
        *pointer_at((*st).cur) = byte;
        (*st).cur += 1;
    }
}

/// Points the line buffer at `buf` and empties it.
fn begin_buffer(buf: &mut MaybeUninit<[u8; 128]>) {
    let st = state();
    let at = address_of(buf.as_mut_ptr().cast());
    unsafe {
        (*st).size = 128;
        (*st).cur = at;
        (*st).start = at;
    }
}

fn finish_buffer() -> i32 {
    if console_write_buffered() == -1 { -1 } else { unsafe { (*state()).total as i32 } }
}

/// Writes a string to the console through the line buffer: 0, or -1 if the write failed.
pub fn puts_console(s: *const u8) -> i32 {
    let mut buf = MaybeUninit::<[u8; 128]>::uninit();
    begin_buffer(&mut buf);
    unsafe { format::putstring_callback(&mut |c| console_flush_line(u32::from(c)), s) };
    if console_write_buffered() == -1 { -1 } else { 0 }
}

/// printf to the console: the count of bytes written, or -1.
pub unsafe extern "C" fn printf_console(fmt: *const u8, mut args: ...) -> i32 {
    unsafe { printf_to_console(fmt, &mut args, |c| console_flush_line(u32::from(c))) }
}

/// printf to the console with the arguments read from the memory `ap` points at.
pub fn printf_console_buffered(fmt: *const u8, ap: *const u32) -> i32 {
    let mut args = unsafe { RawArgs::new(ap) };
    unsafe { printf_to_console(fmt, &mut args, |c| console_flush_line(u32::from(c))) }
}

/// printf to the console, or to the sink `set_print_state_word` installed.
pub unsafe extern "C" fn printf_console_buffered_b(fmt: *const u8, mut args: ...) -> i32 {
    let sink = *PRINT_SINK.get();
    if sink == 0 {
        unsafe { printf_to_console(fmt, &mut args, |c| console_flush_line(u32::from(c))) }
    } else {
        let sink: extern "C" fn(u32) = unsafe { core::mem::transmute(sink as usize) };
        unsafe { printf_to_console(fmt, &mut args, |c| sink(u32::from(c))) }
    }
}

unsafe fn printf_to_console(fmt: *const u8, args: &mut dyn Args, mut sink: impl FnMut(u8)) -> i32 {
    let mut buf = MaybeUninit::<[u8; 128]>::uninit();
    begin_buffer(&mut buf);
    unsafe { (*state()).total = 0 };
    unsafe { format::format_engine(&mut sink, fmt, args) };
    finish_buffer()
}

pub fn set_print_state_word(sink: u32) {
    *PRINT_SINK.get() = sink;
}

/// Stores one byte at the sprintf write pointer and moves it on.
pub fn sprintf_putc(c: u32) {
    let st = state();
    unsafe {
        *pointer_at((*st).sprintf_out) = c as u8;
        (*st).sprintf_out += 1;
    }
}

unsafe fn format_into(dest: *mut u8, fmt: *const u8, args: &mut dyn Args) {
    unsafe { (*state()).sprintf_out = address_of(dest) };
    unsafe { format::format_engine(&mut |c| sprintf_putc(u32::from(c)), fmt, args) };
    sprintf_putc(0);
}

/// sprintf: the length of the result.
pub unsafe extern "C" fn sprintf(dest: *mut u8, fmt: *const u8, mut args: ...) -> i32 {
    unsafe { format_into(dest, fmt, &mut args) };
    crate::libc_string_mem::strlen_046cc4(dest) as i32
}

/// sprintf with the arguments read from the memory `ap` points at. SGI's returns the length of the
/// string at the write pointer, which is past the terminator, so the value is not the result's length.
pub fn vsprintf_like(dest: *mut u8, fmt: *const u8, ap: *const u32) -> i32 {
    let mut args = unsafe { RawArgs::new(ap) };
    unsafe { format_into(dest, fmt, &mut args) };
    let end = unsafe { (*state()).sprintf_out };
    crate::libc_string_mem::strlen_046cc4(pointer_at(end)) as i32
}

/// Sets how far in the lines printed by `print_padded_line` start, and ends centring.
pub fn set_output_column(column: u32) {
    *LEFT_MARGIN.get() = column as i32;
    *CENTER_MODE.get() = 0;
}

pub fn set_center_mode_on() {
    *CENTER_MODE.get() = 1;
}

pub fn set_center_mode_off() {
    *CENTER_MODE.get() = 0;
}

/// Clears a terminal console and homes the cursor.
pub fn clear_text_screen() {
    if is_terminal(CONSOLE_OUT) {
        puts_console(CLEAR_SCREEN.as_ptr());
    }
    set_output_column(0);
}

pub fn terminal_hide_cursor() {
    if is_terminal(CONSOLE_OUT) {
        puts_console(HIDE_CURSOR.as_ptr());
    }
}

pub fn terminal_show_cursor() {
    if is_terminal(CONSOLE_OUT) {
        puts_console(SHOW_CURSOR.as_ptr());
    }
}

pub fn terminal_attribute_on() {
    if is_terminal(CONSOLE_OUT) {
        puts_console(ATTRIBUTE_ON.as_ptr());
    }
    set_output_column(0);
}

pub fn terminal_attribute_off() {
    if is_terminal(CONSOLE_OUT) {
        puts_console(ATTRIBUTE_OFF.as_ptr());
    }
    set_output_column(0);
}

/// Prints one line: centred in 80 columns in centre mode, otherwise after the left margin. The line
/// carries no newline.
pub fn print_padded_line(s: *const u8) {
    let len = crate::libc_string_mem::strlen_046cc4(s) as i32;
    if len == 0 {
        return;
    }
    if *CENTER_MODE.get() == 1 {
        for _ in 0..(80 - len) / 2 {
            putchar_console(0x20);
        }
    } else {
        for _ in 0..*LEFT_MARGIN.get() {
            putchar_console(0x20);
        }
    }
    puts_console(s);
}

/// printf for the text menus: formats into a 128-byte buffer, then prints each line through
/// `print_padded_line`, ending the lines that had a newline with one.
pub unsafe extern "C" fn printf_with_newline_handling(fmt: *const u8, mut args: ...) {
    let mut text = MaybeUninit::<[u8; 128]>::uninit();
    let base: *mut u8 = text.as_mut_ptr().cast();
    unsafe { format_into(base, fmt, &mut args) };
    let mut start = base;
    let mut p = base;
    while unsafe { *p } != 0 {
        if unsafe { *p } == b'\n' {
            unsafe { *p = 0 };
            print_padded_line(start);
            putchar_console(NEWLINE);
            start = unsafe { p.add(1) };
        }
        p = unsafe { p.add(1) };
    }
    if unsafe { *start } != 0 {
        print_padded_line(start);
    }
}

/// Starts the progress spinner: it advances every `interval` ticks.
pub fn progress_spinner_start(interval: u32) {
    *SPINNER_PHASE.get() = 0;
    *SPINNER_INTERVAL.get() = interval;
    *SPINNER_CALLS.get() = 0;
    unsafe { printf_console(SPINNER_CELL.as_ptr()) };
}

pub fn progress_spinner_tick() {
    let calls = SPINNER_CALLS.get();
    *calls += 1;
    if *SPINNER_INTERVAL.get() == *calls {
        putchar_console(BACKSPACE);
        let phase = *SPINNER_PHASE.get();
        *SPINNER_PHASE.get() = phase + 1;
        putchar_console(u32::from(SPINNER_CHARS[(phase & 3) as usize]));
        *calls = 0;
    }
}

pub fn progress_spinner_clear() {
    putchar_console(BACKSPACE);
    putchar_console(BACKSPACE);
    putchar_console(BACKSPACE);
    *SPINNER_PHASE.get() = 0;
}

/// Reads one byte from descriptor `fd`; -1 on a failed or short read.
pub fn getc_from_descriptor(fd: u32) -> i32 {
    arcs_read_byte(fd)
}

pub fn getchar_console() -> i32 {
    arcs_read_byte(CONSOLE_IN)
}

/// Shows a control character the way it was typed: itself when printable, else a backslash escape.
pub fn putc_control_chars(c: u32) {
    let b = c & 0xff;
    if is_printable(b as i32) {
        putchar_console(b);
        return;
    }
    match b {
        8 => puts_console(SHOWN_BACKSPACE.as_ptr()),
        9 => puts_console(SHOWN_TAB.as_ptr()),
        10 => puts_console(SHOWN_NEWLINE.as_ptr()),
        12 => puts_console(SHOWN_FORMFEED.as_ptr()),
        13 => puts_console(SHOWN_RETURN.as_ptr()),
        _ => {
            putchar_console(0x5c);
            putchar_console(((b & 0xc0) >> 6) + 0x30);
            putchar_console(((b & 0x38) >> 3) + 0x30);
            putchar_console((b & 7) + 0x30);
            0
        }
    };
}

/// Reads a line of up to `size - 3` characters from `fd` with echo; backspace and delete erase, ^R
/// reprints, ^U kills, ^V quotes. Returns `buf` at a newline, a return or the end of a non-empty line.
pub fn line_editor(buf: *mut u8, size: u32, fd: u32) -> *mut u8 {
    let limit = unsafe { buf.add(size as usize).sub(3) };
    let mut p = buf;
    loop {
        let c = getc_from_descriptor(fd);
        let mut done = false;
        match c {
            -1 | 4 | 10 | 13 => {
                if (c == -1 || c == 4) && p == buf {
                    unsafe { *buf = 0 };
                } else {
                    putchar_console(NEWLINE);
                    done = true;
                    unsafe { *p = 0 };
                }
            }
            8 | 127 => {
                if buf < p {
                    if unsafe { *p.sub(1) } == TAB as u8 {
                        p = unsafe { p.sub(1) };
                        unsafe { *p = 0 };
                        unsafe { printf_console(REPRINT_FORMAT.as_ptr(), PROMPT.as_ptr(), buf) };
                    } else {
                        p = unsafe { p.sub(1) };
                        unsafe { *p = 0 };
                        putchar_console(BACKSPACE);
                        putchar_console(0x20);
                        putchar_console(BACKSPACE);
                    }
                }
            }
            18 => {
                unsafe { *p = 0 };
                unsafe { printf_console(REPRINT_FORMAT.as_ptr(), PROMPT.as_ptr(), buf) };
            }
            9 => {
                unsafe { *p = TAB as u8 };
                putchar_console(TAB);
                p = unsafe { p.add(1) };
            }
            21 => {
                if buf < p {
                    unsafe { printf_console(KILL_FORMAT.as_ptr(), PROMPT.as_ptr()) };
                    p = buf;
                }
            }
            22 => {
                let quoted = getc_from_descriptor(fd);
                if p < limit {
                    unsafe { *p = quoted as u8 };
                    p = unsafe { p.add(1) };
                    putc_control_chars(quoted as u32);
                } else {
                    putchar_console(BELL);
                }
            }
            _ => {
                if is_printable(c) && p < limit {
                    unsafe { *p = c as u8 };
                    putchar_console(c as u32);
                    p = unsafe { p.add(1) };
                } else {
                    putchar_console(BELL);
                }
            }
        }
        if done {
            return buf;
        }
    }
}

/// Reads a line of up to 128 bytes from the console.
pub fn gets_console(buf: *mut u8) -> *mut u8 {
    unsafe { line_editor(buf, 128, CONSOLE_IN) }
}

/// The console mode switch's calls on the real firmware.
struct Display;

impl crate::console_mode::ModeConsole for Display {
    fn is_terminal(&mut self) -> bool {
        is_terminal(CONSOLE_OUT)
    }

    /// The registers go to `MODE_JUMP`, whose return address is then the stub that jumps to `RESUME_TARGET`.
    fn save_context(&mut self) {
        crate::libc_setjmp::setjmp(crate::console_mode::MODE_JUMP.as_ptr().cast());
        crate::console_mode::MODE_JUMP.get()[0] = crate::text_prompts_target::text_prompts_resume as *const () as usize as u32;
    }

    fn set_caption(&mut self, text: Option<&[u8]>) {
        let at = text.map_or(0, |t| address_of(t.as_ptr().cast_mut()));
        crate::arcs_io::device_ioctl(CONSOLE_OUT, crate::gfx_crm_driver::IOCTL_SET_CAPTION, at);
    }

    fn set_jump_buffer(&mut self) {
        let at = address_of(crate::console_mode::MODE_JUMP.as_ptr().cast());
        crate::arcs_io::device_ioctl(CONSOLE_OUT, crate::gfx_crm_driver::IOCTL_SET_JUMP_BUFFER, at);
    }

    fn write(&mut self, text: &[u8]) {
        arcs_write(CONSOLE_OUT, text.as_ptr(), text.len() as u32, &mut 0);
    }
}

/// Puts a console that is the display into mode `mode` and has the console window's button return
/// to `resume`; see `console_mode::switch`.
pub fn console_mode_switch(resume: u32, mode: u32, quiet: u32) {
    crate::console_mode::switch(&mut Display, resume, mode, quiet);
}

/// Returns to the context saved in `SAVED_CONTEXT`, as if its `setjmp` returned 1.
pub fn jump_to_saved_context(_a: u32, _b: u32) -> ! {
    crate::libc_setjmp::longjmp(SAVED_CONTEXT.as_ptr().cast(), 1);
    #[allow(unreachable_code)]
    crate::unreached("jump_to_saved_context")
}

/// The processor nodes at and below `node`.
pub fn count_cpu_nodes(node: u32) -> u32 {
    let class = crate::be::Be::be(unsafe { *(node as usize as *const u32) });
    let kind = crate::be::Be::be(unsafe { *((node + 4) as usize as *const u32) });
    let mut count = u32::from(class == 1 && kind == 1);
    let mut child = crate::config_tree_core::GetChild(node);
    while child != 0 {
        count += count_cpu_nodes(child);
        child = crate::config_tree_core::GetPeer(child);
    }
    count
}

pub fn count_cpus_in_tree() -> u32 {
    count_cpu_nodes(crate::config_tree_core::GetChild(0))
}

/// Allocates the per-CPU state array when there is more than one CPU; one CPU keeps the static entry.
pub fn libsc_init_cpu_state() {
    let cpus = count_cpus_in_tree();
    if cpus >= 2 {
        let array = unsafe { crate::malloc_heap::malloc(cpus << 7) } as usize as *mut StdioState;
        *CPU_STATES.get() = array;
    }
    if CPU_STATES.get().is_null() {
        unsafe { crate::panic_libsc_misc::panic(NO_PRIVATE_AREA.as_ptr(), &[]) };
    }
}

/// Nothing in the firmware calls this setter or its getter below; kept for the 64-bit `%I` switch.
pub fn unlisted_code_0454bc(long_size: u32) {
    *format::LONG_IS_64.get() = u32::from(long_size == 8);
}

pub fn long_size() -> u32 {
    if *format::LONG_IS_64.get() != 0 { 8 } else { 4 }
}
