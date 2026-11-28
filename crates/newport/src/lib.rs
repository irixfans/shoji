//! Newport graphics in 8-bit colour-index mode: bring the display up and load the palette. The display chips behind it
//! are [`rex3`] (the host interface), [`vc2`], [`xmap9`] and [`cmap`]; [`config`] reads the
//! display node's configuration data; [`display`] is the HAL's boot text head, [`gdi`] the display driver DLL's and [`refresh`]
//! the shadow-buffer push for clients that draw into memory.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod cmap;
pub mod config;
pub mod display;
pub mod gdi;
pub mod refresh;
pub mod rex3;
pub mod vc2;
pub mod xmap9;

use mmio::Block;
use crate::rex3::{dcb, drawmode1 as dm1, reg, Rex3, Timeout};

pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 1024;
/// The window offset REX3 wants so that (0, 0) is the screen's upper left.
pub const XYWIN_BIAS: u32 = 4096 << 16 | 4096;
/// With this TOPSCAN, frame-buffer row 0 is the top scan line.
pub const TOPSCAN_ROW0: u32 = 0x3ff;

/// Host pixel writes: colour index, 8 bits drawn, 8 bits per host pixel and one
/// pixel per word (RWPACKED stays off), copy replaces.
pub const HOST_DRAWMODE1: u32 =
    dm1::PLANES_RGB_CI | dm1::DRAW_DEPTH_8 | dm1::HOST_DEPTH_8 | dm1::COMPARE_ALL | dm1::LOGICOP_SRC;

/// Why the display did not come up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetModeError {
    Timeout,
    /// The XMAP9 read-back did not say which byte lanes REX3 uses: no guess is made.
    Lanes,
}

impl From<Timeout> for SetModeError {
    fn from(_: Timeout) -> Self {
        SetModeError::Timeout
    }
}

pub struct Newport<B: Block> {
    pub rex: Rex3<B>,
}

impl<B: Block> Newport<B> {
    pub fn new(b: B) -> Self {
        Newport { rex: Rex3::new(b) }
    }

    /// 1280x1024, 8-bit colour index. The timing tables stay the firmware's. Finds the lane rule first, because
    /// every display-bus write after it depends on it.
    pub fn set_mode(&mut self) -> Result<(), SetModeError> {
        let r = &mut self.rex;
        r.wait_graphics_idle()?;
        r.wait_backend_idle()?;
        r.lanes = xmap9::probe_lanes(r)?.ok_or(SetModeError::Lanes)?;
        vc2::enable_video(r);
        r.set(reg::CLIPMODE, rex3::CLIPMODE_OFF);
        xmap9::write_reg(r, dcb::XMAP_ALL, xmap9::crs::CURSOR_CMAP_MSB, 0);
        for entry in 0..xmap9::ENTRIES {
            xmap9::write_mode(r, entry, xmap9::MODE_CI8)?;
        }
        xmap9::write_reg(r, dcb::XMAP_ALL, xmap9::crs::MODE_ADDR, 0);
        r.set(reg::XYWIN, XYWIN_BIAS);
        r.set(reg::TOPSCAN, TOPSCAN_ROW0);
        r.set(reg::WRMASK, 0xffff_ffff);
        r.set(reg::DRAWMODE1, HOST_DRAWMODE1);
        Ok(r.wait_backend_idle()?)
    }

    /// Load `rgb` into colour-map entries starting at `first`.
    pub fn load_palette<I: IntoIterator<Item = [u8; 3]>>(&mut self, first: u16, rgb: I) -> Result<(), Timeout> {
        for (i, c) in rgb.into_iter().enumerate() {
            cmap::set_entry(&mut self.rex, first + i as u16, c)?;
        }
        Ok(())
    }

    /// Back to the 16 text colours the boot console draws with.
    pub fn restore_console_palette(&mut self) -> Result<(), Timeout> {
        self.load_palette(0, CONSOLE_PALETTE)
    }
}

/// The standard 16-colour text palette.
pub const CONSOLE_PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00], [0xaa, 0x00, 0x00], [0x00, 0xaa, 0x00], [0xaa, 0xaa, 0x00],
    [0x00, 0x00, 0xaa], [0xaa, 0x00, 0xaa], [0x00, 0xaa, 0xaa], [0xaa, 0xaa, 0xaa],
    [0x55, 0x55, 0x55], [0xff, 0x55, 0x55], [0x55, 0xff, 0x55], [0xff, 0xff, 0x55],
    [0x55, 0x55, 0xff], [0xff, 0x55, 0xff], [0x55, 0xff, 0xff], [0xff, 0xff, 0xff],
];
