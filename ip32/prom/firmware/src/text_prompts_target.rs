//! The prompt helpers on the firmware itself: the ARCS clock and console, the stdio console, the signal and
//! jump-buffer plumbing, and the toolkit that the tab pane routines run over.

use crate::gui_toolkit::device::{Blit, Pen, Screen};
use crate::gui_toolkit::mem::*;
use crate::gui_toolkit::{code_address, widgets};
use crate::libc_setjmp::{longjmp, setjmp, JMP_BUF_WORDS};
use crate::rt::Global;
use crate::text_prompts::*;
use crate::text_prompts_panes::*;
use crate::text_prompts_regs::*;

/// Where `wait_interrupted` returns to: the registers `wait_for_key` saved.
static WAIT_JUMP: Global<[u32; JMP_BUF_WORDS]> = Global::new([0; JMP_BUF_WORDS]);
/// The address `text_prompts_resume` jumps to; the console mode switch sets it.
pub static RESUME_TARGET: Global<u32> = Global::new(0);

/// The ARCS clock and console descriptor 0.
struct Arcs;

impl KeyInput for Arcs {
    fn now(&mut self) -> u32 {
        crate::cpu_clock::GetRelativeTime()
    }
    fn ready(&mut self) -> bool {
        crate::arcs_io::GetReadStatus(CONSOLE_INPUT) == 0
    }
    fn read_byte(&mut self) -> Option<u8> {
        let (mut byte, mut count) = (0u8, 0u32);
        (crate::arcs_io::Read(CONSOLE_INPUT, &mut byte, 1, &mut count) == 0).then_some(byte)
    }
    #[cfg(feature = "boot-art")]
    fn idle(&mut self) {
        crate::boot_art::glint_idle();
    }
}

/// The stdio console, and the menu's jump buffer for leaving.
struct Console;

impl LineConsole for Console {
    fn show_cursor(&mut self) {
        crate::libc_stdio::terminal_show_cursor()
    }
    fn getchar(&mut self) -> i32 {
        crate::libc_stdio::getchar_console()
    }
    fn putchar(&mut self, c: u32) {
        crate::libc_stdio::putchar_console(c);
    }
    fn abort(&mut self) {
        longjmp(crate::menu_loop::MENU_JUMP_BUFFER.as_ptr().cast(), 1)
    }
}

/// 0x81042870: wait for a key of `yes` (answer 1) or of `no` (0), for `timeout` seconds unless that is 0
/// (answer 2 on timeout). An interrupt answers 0. The interrupt handler is installed only while it waits.
pub fn wait_for_key(timeout: u32, yes: *const u8, no: *const u8) -> u32 {
    let start = crate::cpu_clock::GetRelativeTime();
    let old = crate::signals::signal_set_handler(SIGNAL_INTERRUPT, wait_interrupted as *const () as usize as u32);
    let answer = if setjmp(WAIT_JUMP.as_ptr().cast()) != 0 { KEY_NO } else { poll_key(&mut Arcs, start, timeout, yes, no) };
    crate::signals::signal_set_handler(SIGNAL_INTERRUPT, old);
    #[cfg(feature = "boot-art")]
    crate::boot_art::glint_rest();
    answer
}

/// 0x81042a0c: the interrupt handler of `wait_for_key`.
pub extern "C" fn wait_interrupted() {
    longjmp(WAIT_JUMP.as_ptr().cast(), 1)
}

/// 0x81047090: `read_line` on the console.
pub fn read_line_console(buf: *mut u8) -> u32 {
    read_line(&mut Console, buf)
}

/// 0x810472b0: a return the toolchain left as its own function.
pub extern "C" fn unlisted_return_stub_0472b0() {}

unsafe extern "C" {
    /// 0x810472c0: the place the console mode switch makes a jump buffer resume at; it jumps on to
    /// `RESUME_TARGET`.
    pub safe fn text_prompts_resume();
}

core::arch::global_asm!(
    r#"
    .set noreorder
    .set noat
    .section .text.text_prompts_resume, "ax"
    .globl text_prompts_resume
text_prompts_resume:
    lui      $2,%hi({target})
    lw       $2,%lo({target})($2)
    jr       $2
    nop
    "#,
    target = sym RESUME_TARGET,
);

/// The firmware's heap, window list and toolkit, with the screen as the pen.
pub struct Toolkit;

impl Pen for Toolkit {
    fn colour(&mut self, index: u32) {
        Screen.colour(index)
    }
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        Screen.fill(x0, y0, x1, y1)
    }
    fn move_to(&mut self, x: i32, y: i32) {
        Screen.move_to(x, y)
    }
    fn blit(&mut self, bitmap: &Blit) {
        Screen.blit(bitmap)
    }
}

impl Panes for Toolkit {
    fn r8(&self, a: u32) -> u8 {
        ld8(a)
    }
    fn r16(&self, a: u32) -> u16 {
        ld16(a)
    }
    fn r32(&self, a: u32) -> u32 {
        ld(a)
    }
    fn w8(&mut self, a: u32, v: u8) {
        st8(a, v)
    }
    fn w16(&mut self, a: u32, v: u16) {
        st16(a, v)
    }
    fn w32(&mut self, a: u32, v: u32) {
        st(a, v)
    }
    fn alloc(&mut self, size: u32) -> u32 {
        widgets::error(size)
    }
    fn free(&mut self, p: u32) {
        widgets::free_window(p)
    }
    fn link(&mut self, w: u32) {
        widgets::link_window(w)
    }
    fn take_down(&mut self, w: u32) {
        widgets::gui_toolkit_fn_03cd04(w);
    }
    fn grey(&mut self, w: u32) {
        widgets::gui_toolkit_fn_03c7a8(w);
    }
    fn label(&mut self, text: u32, style: u32, limit: i32) {
        crate::gui_toolkit::text::gui_toolkit_fn_03f054(text, style, limit as u32);
    }
    fn pane_handler(&self) -> u32 {
        code_address(pane_handler as *const ())
    }
    fn tab_handler(&self) -> u32 {
        code_address(tab_handler as *const ())
    }
}

pub fn pane_new(x: u32, y: u32, w: u32, h: u32) -> u32 {
    new_pane(&mut Toolkit, x, y, w, h)
}

pub fn pane_add_tab(pane: u32, label: u32, select: u32) -> u32 {
    add_tab(&mut Toolkit, pane, label, select)
}

pub fn pane_clear_tabs(pane: u32) {
    clear_tabs(&mut Toolkit, pane)
}

pub fn pane_select_tab(pane: u32, index: i32) -> u32 {
    select_tab(&mut Toolkit, pane, index)
}

pub fn pane_current_tab(pane: u32) -> u32 {
    current_tab(&Toolkit, pane)
}

pub fn pane_draw(pane: u32) {
    draw_pane(&mut Toolkit, pane)
}

pub extern "C" fn pane_handler(pane: u32, event: u32) {
    pane_event(&mut Toolkit, pane, event)
}

pub extern "C" fn tab_handler(tab: u32, event: u32) {
    tab_event(&mut Toolkit, tab, event)
}
