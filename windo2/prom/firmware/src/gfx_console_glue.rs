//! Glue between the keyboard and mouse code and the graphical console: mouse packets to pointer moves,
//! the pointer's idle poll and open, and switching the display on for the power-on message.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

/// The pointer device's descriptor, and the packet being collected (index, bytes, and the skip
/// flag that drops the byte after a packet whose sign bits disagree).
static POINTER_FD: Global<u32> = Global::new(0);
static MOUSE: Global<Mouse> = Global::new(Mouse::new());

/// A mouse packet's bytes: flags (buttons in bits 0 to 2, the sign of each axis in bits 4 and 5),
/// then the horizontal and vertical movement.
#[derive(Clone, Copy)]
pub struct Mouse {
    index: u32,
    skip: u32,
    packet: [u8; 3],
}

/// A completed packet's meaning for the toolkit: horizontal and vertical movement (doubled, with
/// vertical up) and the button bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub dx: i32,
    pub dy: i32,
    pub buttons: u32,
}

impl Mouse {
    pub const fn new() -> Self {
        Mouse { index: 0, skip: 0, packet: [0; 3] }
    }

    /// 0x810200f0: take one byte. After the third, a packet whose sign bits match its flag byte
    /// is a move; otherwise the next byte is dropped to find the packet boundary again.
    pub fn push(&mut self, byte: u8) -> Option<Move> {
        if self.skip != 0 {
            self.skip = 0;
            return None;
        }
        self.packet[self.index as usize] = byte;
        self.index += 1;
        if self.index < 3 {
            return None;
        }
        self.index = 0;
        let [flags, dx, dy] = self.packet.map(|b| i32::from(b as i8));
        if flags & 0x30 != ((dy & 0x80) >> 2 | (dx & 0x80) >> 3) {
            self.skip = 1;
            return None;
        }
        Some(Move { dx: dx << 1, dy: (-dy) << 1, buttons: (((flags & 1) << 2) | ((flags & 6) >> 1)) as u32 ^ 7 })
    }
}

/// 0x810200f0: feed a byte from the mouse.
#[cfg(target_arch = "mips")]
pub fn gfx_console_glue_fn_0200f0(byte: u32) {
    if let Some(m) = MOUSE.get().push(byte as u8) {
        crate::gui_toolkit::gui_toolkit_fn_03d148(m.dx as u32, m.dy as u32, m.buttons);
    }
}

/// 0x810201a4: poll the pointer device: a driver that wants idle calls gets one.
#[cfg(target_arch = "mips")]
pub fn gfx_console_glue_fn_0201a4() {
    use crate::hw::{r32, w32};
    const ENTRY_FLAGS: u32 = 0x2c;
    const ENTRY_DRIVER: u32 = 0x30;
    const ENTRY_COMPONENT: u32 = 0x34;
    const WANTS_IDLE: u32 = 0x80;
    const OP_IDLE: u32 = 7;
    let entry = crate::arcs_io::get_file_entry(*POINTER_FD.get());
    if entry != 0 && r32(entry + ENTRY_FLAGS) & WANTS_IDLE != 0 {
        w32(entry, OP_IDLE);
        let f: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(r32(entry + ENTRY_DRIVER) as usize) };
        f(r32(entry + ENTRY_COMPONENT), entry);
    }
}

/// 0x810201f4: when the console is a display, open the pointer and give the toolkit its range:
/// five eighths of the width and three eighths of the height, in character cells.
#[cfg(target_arch = "mips")]
pub fn gfx_console_glue_fn_0201f4() {
    let before = *POINTER_FD.get();
    if crate::arcs_io::console_query_ioctl(1) == 0 {
        return;
    }
    let name = crate::config_ip32::console_name_pointer();
    let error = crate::arcs_io::open(name as usize as u32, 0, POINTER_FD.as_ptr() as usize as u32);
    if error == 0 && before == 0 {
        let width = crate::gui_toolkit::gui_toolkit_fn_03d4f4() as i32;
        let height = crate::gui_toolkit::gui_toolkit_fn_03d4e4() as i32;
        crate::gui_toolkit::gui_toolkit_fn_03cbd0(((width >> 3) * 5) as u32, ((height >> 3) * 3) as u32);
    }
}

/// 0x81020290: switch the display on for the toolkit: make it the current display, set the text
/// mode, draw the banner, and mark the display as graphics.
#[cfg(target_arch = "mips")]
pub fn gfx_console_glue_fn_020290() -> u32 {
    use crate::gfx_terminal::{Hw, MODE_TEXT_GUI, Target, off};
    let d = crate::gfx_terminal::display_address();
    crate::gui_toolkit::gui_toolkit_fn_03caa0(d);
    crate::gfx_terminal::select_mode(&mut Target, d, MODE_TEXT_GUI);
    crate::gui_toolkit::gui_toolkit_fn_048a10();
    crate::hw::w8(d + off::MODE, 3);
    let mut hw = Target;
    let handle = hw.r32(d + off::HANDLE);
    hw.ops(d, crate::gfx_terminal::OP_INIT, &[handle, 0]);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = include_str!("../tests/gfx_misc_stock.txt");

    #[test]
    fn mouse_packets_match_the_stock_routine() {
        let mut n = 0;
        for line in STOCK.lines().filter(|l| l.starts_with("mouse ")) {
            let (bytes, moves) = line[6..].split_once(" -> ").unwrap();
            let want: Vec<Move> = moves
                .split("; ")
                .filter(|m| *m != "none")
                .map(|m| {
                    let w: Vec<u32> = m.split(' ').map(|x| u32::from_str_radix(x, 16).unwrap()).collect();
                    Move { dx: w[0] as i32, dy: w[1] as i32, buttons: w[2] }
                })
                .collect();
            let mut mouse = Mouse::new();
            let got: Vec<Move> = bytes
                .split(' ')
                .filter_map(|b| mouse.push(u8::from_str_radix(b, 16).unwrap()))
                .collect();
            assert_eq!(got, want, "{line}");
            n += 1;
        }
        assert_eq!(n, 12);
    }
}
