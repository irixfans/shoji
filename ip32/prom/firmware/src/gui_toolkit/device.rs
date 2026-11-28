//! What the toolkit asks of the display driver: set the colour, fill a rectangle, move the pen,
//! blit a 1-bit bitmap, place the pointer. The calls go through the driver's operation table.

/// A bitmap handed to the driver's blit operation: rows of big-endian halfwords, bottom row
/// first, most significant bit leftmost. `x` and `y` shift the pen position, `stride` is the row
/// length in halfwords.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blit {
    pub data: usize,
    pub width: u16,
    pub height: u16,
    pub x: i16,
    pub y: i16,
    pub advance: u16,
    pub reserved: u16,
    pub stride: u16,
}

impl Blit {
    /// A bitmap drawn as is: `width` by `height` pixels at the pen.
    pub fn plain(data: usize, width: i32, height: i32) -> Blit {
        Blit { data, width: width as u16, height: height as u16, x: 0, y: 0, advance: 0, reserved: 0, stride: ((width + 15) >> 4) as u16 }
    }
}

/// The drawing calls, in the order the stock routines make them.
pub trait Pen {
    fn colour(&mut self, index: u32);
    /// Fill the rectangle `(x0, y0)` to `(x1, y1)`; a line is a rectangle one pixel thick.
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32);
    fn move_to(&mut self, x: i32, y: i32);
    fn blit(&mut self, bitmap: &Blit);
}

/// Offsets of the driver's operations in its table.
pub const OP_COLOUR: u32 = 4;
pub const OP_FILL: u32 = 0xc;
pub const OP_MOVE: u32 = 0x14;
pub const OP_BLIT: u32 = 0x18;
pub const OP_CURSOR: u32 = 0x24;

#[cfg(target_arch = "mips")]
pub use target::{OnDevice, Screen};

#[cfg(target_arch = "mips")]
mod target {
    use super::*;
    use crate::rt::Global;

    /// The driver's operation table and handle (copied from the device record by `init`).
    pub static OPS: Global<u32> = Global::new(0);
    pub static HANDLE: Global<u32> = Global::new(0);

    type Op2 = unsafe extern "C" fn(u32, u32);
    type Op3 = unsafe extern "C" fn(u32, u32, u32);
    type Op5 = unsafe extern "C" fn(u32, u32, u32, u32, u32);

    /// Calls the driver's operations on the screen (the operation table `init` copied).
    pub struct Screen;

    /// Calls the operations of a device record's own table and handle.
    pub struct OnDevice(pub u32);

    fn call_colour(ops: u32, handle: u32, index: u32) {
        unsafe { core::mem::transmute::<usize, Op2>(super::super::mem::ld(ops + OP_COLOUR) as usize)(handle, index) }
    }
    fn call_fill(ops: u32, handle: u32, x0: i32, y0: i32, x1: i32, y1: i32) {
        unsafe {
            core::mem::transmute::<usize, Op5>(super::super::mem::ld(ops + OP_FILL) as usize)(handle, x0 as u32, y0 as u32, x1 as u32, y1 as u32)
        }
    }
    fn call_move(ops: u32, handle: u32, x: i32, y: i32) {
        unsafe { core::mem::transmute::<usize, Op3>(super::super::mem::ld(ops + OP_MOVE) as usize)(handle, x as u32, y as u32) }
    }
    fn call_blit(ops: u32, handle: u32, bitmap: &Blit) {
        unsafe {
            core::mem::transmute::<usize, Op2>(super::super::mem::ld(ops + OP_BLIT) as usize)(handle, bitmap as *const Blit as usize as u32)
        }
    }

    impl Pen for Screen {
        fn colour(&mut self, index: u32) {
            call_colour(*OPS.get(), *HANDLE.get(), index)
        }
        fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
            call_fill(*OPS.get(), *HANDLE.get(), x0, y0, x1, y1)
        }
        fn move_to(&mut self, x: i32, y: i32) {
            call_move(*OPS.get(), *HANDLE.get(), x, y)
        }
        fn blit(&mut self, bitmap: &Blit) {
            call_blit(*OPS.get(), *HANDLE.get(), bitmap)
        }
    }

    impl Pen for OnDevice {
        fn colour(&mut self, index: u32) {
            call_colour(super::super::mem::ld(self.0), super::super::mem::ld(self.0 + 4), index)
        }
        fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
            call_fill(super::super::mem::ld(self.0), super::super::mem::ld(self.0 + 4), x0, y0, x1, y1)
        }
        fn move_to(&mut self, x: i32, y: i32) {
            call_move(super::super::mem::ld(self.0), super::super::mem::ld(self.0 + 4), x, y)
        }
        fn blit(&mut self, bitmap: &Blit) {
            call_blit(super::super::mem::ld(self.0), super::super::mem::ld(self.0 + 4), bitmap)
        }
    }

    /// Place the hardware pointer.
    pub fn place_cursor(x: u32, y: u32) {
        unsafe { core::mem::transmute::<usize, Op3>(super::super::mem::ld(*OPS.get() + OP_CURSOR) as usize)(*HANDLE.get(), x, y) }
    }
}

#[cfg(target_arch = "mips")]
pub use target::{place_cursor, HANDLE, OPS};

/// A pen that writes down what it is asked to draw.
#[cfg(test)]
#[derive(Default)]
pub struct Recorder(pub std::vec::Vec<std::string::String>);

#[cfg(test)]
impl Pen for Recorder {
    fn colour(&mut self, index: u32) {
        self.0.push(std::format!("c {index}"));
    }
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.0.push(std::format!("f {x0} {y0} {x1} {y1}"));
    }
    fn move_to(&mut self, x: i32, y: i32) {
        self.0.push(std::format!("m {x} {y}"));
    }
    fn blit(&mut self, b: &Blit) {
        self.0.push(std::format!("b {:#x} {} {} {} {} {} {}", b.data, b.width, b.height, b.x, b.y, b.advance, b.stride));
    }
}
