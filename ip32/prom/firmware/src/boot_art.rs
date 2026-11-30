//! The boot-art lockup on the graphical menu, drawn by `shojiart` through the firmware's pen: the
//! cube then the wordmark on the big-endian firmware, the flag then the wordmark on the little-endian.
//! Behind the `boot-art` feature.

use crate::gui_toolkit::device::Pen;
use crate::rt::Global;
use shojiart::{Canvas, badge, glint};

#[cfg(target_endian = "big")]
pub use shojiart::cube as mark;
#[cfg(target_endian = "little")]
pub use shojiart::flag as mark;

/// Where the lockup (mark and wordmark) was last drawn: left edge, top row, width and height in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub x: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

pub static LAST_PLACEMENT: Global<Option<Placement>> = Global::new(None);

/// The pen as a shojiart canvas. The palette is loaded with the rest of the colour map when the
/// console starts (`gfx_terminal::init_colormap`), so `set_palette` has nothing to do.
struct PenCanvas<'a, P: Pen> {
    pen: &'a mut P,
    size: (i32, i32),
}

impl<P: Pen> Canvas for PenCanvas<'_, P> {
    fn size(&self) -> (i32, i32) {
        self.size
    }
    fn colour(&mut self, idx: u8) {
        self.pen.colour(u32::from(idx));
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.pen.fill(x, y, x + w - 1, y + h - 1);
    }
    fn set_palette(&mut self, _: u8, _: u8, _: u8, _: u8) {}
}

/// The frame the glint last painted.
static LAST_FRAME: Global<u32> = Global::new(0);

/// A canvas that only takes palette writes, which is all the glint makes.
struct PaletteOnly<F>(F);

impl<F: FnMut(u8, u8, u8, u8)> Canvas for PaletteOnly<F> {
    fn size(&self) -> (i32, i32) {
        (0, 0)
    }
    fn colour(&mut self, _: u8) {}
    fn fill(&mut self, _: i32, _: i32, _: i32, _: i32) {}
    fn set_palette(&mut self, idx: u8, r: u8, g: u8, b: u8) {
        self.0(idx, r, g, b)
    }
}

/// Move the glint on to the frame `ticks()` falls in. Without a drawn lockup it returns at once,
/// without reading the clock or writing a palette entry.
pub fn glint_tick(ticks: impl FnOnce() -> u32, set: impl FnMut(u8, u8, u8, u8)) -> bool {
    LAST_PLACEMENT.get().is_some() && glint::step(&mut PaletteOnly(set), &mark::GLINT, LAST_FRAME.get(), ticks(), true)
}

/// Put the lockup's palette entries back as drawn.
pub fn glint_restore(set: impl FnMut(u8, u8, u8, u8)) {
    if LAST_PLACEMENT.get().is_some() {
        glint::rest(&mut PaletteOnly(set), &mark::GLINT, LAST_FRAME.get());
    }
}

/// CRIME's free-running timer, 66.6665 MHz, the clock `glint::FRAME_SHIFT` counts.
#[cfg(target_arch = "mips")]
const CRIME_TIMER: u32 = crate::regs::CRIME_BASE + 0x38;

/// The console driver's palette operation, as `gfx_terminal::init_colormap` calls it.
#[cfg(target_arch = "mips")]
fn set_entry(idx: u8, r: u8, g: u8, b: u8) {
    use crate::gfx_terminal::{OP_PALETTE, Hw, Target, display_address, off};
    let d = display_address();
    let handle = Target.r32(d + off::HANDLE);
    Target.ops(d, OP_PALETTE, &[handle, u32::from(idx), u32::from(r), u32::from(g), u32::from(b)]);
}

/// One poll of a wait: the glint's hook.
#[cfg(target_arch = "mips")]
pub fn glint_idle() {
    glint_tick(|| crate::hw::r64(CRIME_TIMER) as u32, set_entry);
}

/// The end of a wait.
#[cfg(target_arch = "mips")]
pub fn glint_rest() {
    glint_restore(set_entry);
}

/// Draw the lockup under the "WELCOME TO" text at `(text_x, text_y)` on a `width` by `height`
/// screen, if it fits, and record where.
pub fn draw<P: Pen>(pen: &mut P, text_x: i32, text_y: i32, width: i32, height: i32) {
    let Some(l) = badge::place(text_x, text_y, width, height, mark::WIDTH) else { return };
    badge::draw_lockup(&mut PenCanvas { pen, size: (width, height) }, &l, mark::draw);
    *LAST_PLACEMENT.get() = Some(Placement { x: l.x, top: l.top, width: l.width, height: l.height });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Blit;
    use shojiart::host::MemCanvas;
    use std::sync::Mutex;

    /// The placement and the glint's frame are statics, so the tests that touch them take turns.
    static STATICS: Mutex<()> = Mutex::new(());

    struct Recorder {
        cv: MemCanvas,
    }
    impl Pen for Recorder {
        fn colour(&mut self, i: u32) {
            self.cv.colour(i as u8);
        }
        fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
            self.cv.fill(x0, y0, x1 - x0 + 1, y1 - y0 + 1);
        }
        fn move_to(&mut self, _: i32, _: i32) {}
        fn blit(&mut self, _: &Blit) {}
    }

    #[test]
    fn the_pen_draws_what_shojiart_draws_and_the_placement_is_kept() {
        let _turn = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let mut want = MemCanvas::new(1280, 1024);
        let l = badge::place(150, 200, 1280, 1024, mark::WIDTH).unwrap();
        badge::draw_lockup(&mut want, &l, mark::draw);
        let mut pen = Recorder { cv: MemCanvas::new(1280, 1024) };
        draw(&mut pen, 150, 200, 1280, 1024);
        assert_eq!(pen.cv.hash(), want.hash());
        assert_eq!(*LAST_PLACEMENT.get(), Some(Placement { x: 150, top: 156, width: mark::WIDTH + badge::GAP + badge::WIDTH, height: badge::HEIGHT }));
    }

    #[test]
    fn a_badge_that_does_not_fit_is_not_drawn() {
        let _turn = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let mut pen = Recorder { cv: MemCanvas::new(1280, 150) };
        let blank = pen.cv.hash();
        draw(&mut pen, 150, 200, 1280, 150);
        assert_eq!(pen.cv.hash(), blank);
    }

    #[test]
    fn the_glint_moves_the_palette_once_a_frame_and_only_under_a_drawn_lockup() {
        let _turn = STATICS.lock().unwrap_or_else(|e| e.into_inner());
        let lit = |t: u32| t << glint::FRAME_SHIFT;
        *LAST_PLACEMENT.get() = None;
        *LAST_FRAME.get() = 0;
        let mut writes = Vec::new();
        assert!(!glint_tick(|| panic!("the clock is read with no lockup"), |i, r, g, b| writes.push((i, r, g, b))));
        glint_restore(|i, r, g, b| writes.push((i, r, g, b)));
        assert!(writes.is_empty());

        *LAST_PLACEMENT.get() = Some(Placement { x: 0, top: 0, width: mark::WIDTH + badge::GAP + badge::WIDTH, height: badge::HEIGHT });
        assert!(glint_tick(|| lit(3), |i, r, g, b| writes.push((i, r, g, b))));
        let ids: Vec<u8> = writes.iter().map(|w| w.0).collect();
        assert_eq!(ids, mark::GLINT.iter().map(|e| e.0).collect::<Vec<_>>());
        assert!(writes.iter().all(|w| (w.1, w.2, w.3) == (255, 255, 255)));
        writes.clear();
        assert!(!glint_tick(|| lit(3) + 99, |i, r, g, b| writes.push((i, r, g, b))));
        assert!(writes.is_empty());
        glint_restore(|i, r, g, b| writes.push((i, r, g, b)));
        assert_eq!(writes, mark::GLINT);
        assert_eq!(*LAST_FRAME.get(), 0);
        *LAST_PLACEMENT.get() = None;
    }
}
