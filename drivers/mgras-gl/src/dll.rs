//! The ICD's hardware head: when the display driver says the host-interface microcode runs and the library's table is held, a context
//! also collects its GL command words and sends them to the board with the `TOKENS` escape. The CPU path still draws every frame (the swap
//! and the buffer-select write are not known), so the board hears the stream and the screen does not depend on it.
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::ffi::c_void;

use gdi_core::glesc::wire::{HEADER, TOKENS};
use gl_core::span::SpanRaster;
use gl_core::{CpuPath, GeomState, GeomVertex, Geometry, Gl, PixelOp};
use mgras::loader::HEAD_INFO;
use mgras::ucode::BLOCKS_BYTES;

use crate::board::{Config, Handle, TokenGeometry};
use crate::submit::{body, runs};
use crate::tables::init_tables;

extern "C" {
    fn ExtEscape(hdc: *mut c_void, esc: i32, cbin: i32, pin: *const u8, cbout: i32, pout: *mut u8) -> i32;
}

const OPENGL_CMD: i32 = 0x1100;

unsafe fn escape(hdc: *mut c_void, sub: u32, body: &[u8]) -> i32 {
    let mut b: Vec<u8> = Vec::with_capacity(HEADER + body.len());
    b.extend_from_slice(&sub.to_le_bytes());
    b.resize(HEADER, 0);
    b.extend_from_slice(body);
    ExtEscape(hdc, OPENGL_CMD, b.len() as i32, b.as_ptr(), 0, core::ptr::null_mut())
}

/// One word of the display driver's microcode state (`mgras::loader::UcodeState::word`).
unsafe fn info(hdc: *mut c_void, index: u32) -> u32 {
    escape(hdc, HEAD_INFO, &index.to_le_bytes()) as u32
}

struct Board {
    be: TokenGeometry,
    handle: Handle,
    hdc: *mut c_void,
}

impl Board {
    fn submit(&mut self) {
        let words = self.handle.take_words();
        // a stream the check refuses is dropped whole, and so is what follows a run the display driver refuses
        let Some(runs) = runs(&words) else { return };
        for r in runs {
            if unsafe { escape(self.hdc, TOKENS, &body(r)) } <= 0 {
                return;
            }
        }
    }
}

impl Geometry for Board {
    fn can(&self, st: &GeomState) -> bool {
        self.be.can(st)
    }
    fn state(&mut self, dirty: u32, st: &GeomState) {
        self.be.state(dirty, st);
    }
    fn begin(&mut self, mode: u32) {
        self.be.begin(mode);
    }
    fn vertex(&mut self, v: &GeomVertex) {
        self.be.vertex(v);
    }
    fn end(&mut self) {
        self.be.end();
    }
    fn clear(&mut self, mask: u32) {
        self.be.clear(mask);
    }
    fn pixels(&mut self, op: PixelOp) -> bool {
        self.be.pixels(op)
    }
    fn make_current(&mut self, hdc: *mut c_void, st: &GeomState) {
        self.hdc = hdc;
        self.be.make_current(hdc, st);
    }
    fn flush(&mut self) {
        self.be.flush();
        self.submit();
    }
    fn finish(&mut self) {
        self.be.finish();
        self.submit();
    }
}

/// A new context listens to the board if the microcode runs and the library's table is whole; otherwise it is the CPU path alone.
pub unsafe fn attach(hdc: *mut c_void, gl: &mut Gl<SpanRaster>) {
    let flags = info(hdc, 0);
    if flags & 3 != 3 {
        return;
    }
    let engines = info(hdc, 1);
    let dests = [info(hdc, 2), info(hdc, 3), info(hdc, 4), info(hdc, 5), info(hdc, 6)];
    let mut blocks = Vec::with_capacity(BLOCKS_BYTES);
    for i in 0..(BLOCKS_BYTES / 4) as u32 {
        blocks.extend_from_slice(&info(hdc, 7 + i).to_be_bytes());
    }
    let Ok(tables) = init_tables(dests, &blocks) else { return };
    let Ok((be, handle)) = TokenGeometry::new(Config { engines, double_buffered: true, tables }) else { return };
    gl.attach_geometry(Box::new(Board { be, handle, hdc }), CpuPath::Also);
}
