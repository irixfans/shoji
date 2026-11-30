//! A line goes to the PROM's console and to the second 16550. The PROM and the kernel debugger
//! leave COM2 alone (observed), so the log survives the PROM redrawing its screen.
use core::fmt;

use crate::arc;

const COM2: u16 = 0x2f8;

unsafe fn outb(port: u16, v: u8) {
    unsafe { core::arch::asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack)) }
}

unsafe fn inb(port: u16) -> u8 {
    let v;
    unsafe { core::arch::asm!("in al, dx", out("al") v, in("dx") port, options(nomem, nostack)) }
    v
}

pub struct Log {
    /// False sends the lines to COM2 only, for long dumps the console's 25 rows cannot hold.
    pub console: bool,
}

impl Log {
    /// 115200 8N1, FIFOs on, interrupts off.
    pub fn new() -> Self {
        unsafe {
            outb(COM2 + 1, 0);
            outb(COM2 + 3, 0x80);
            outb(COM2, 1);
            outb(COM2 + 1, 0);
            outb(COM2 + 3, 3);
            outb(COM2 + 2, 0xc7);
            outb(COM2 + 4, 3);
        }
        Log { console: true }
    }
}

impl fmt::Write for Log {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            unsafe {
                while inb(COM2 + 5) & 0x20 == 0 {}
                outb(COM2, b);
            }
        }
        if self.console { arc::Console(arc::STDOUT).write_str(s) } else { Ok(()) }
    }
}
