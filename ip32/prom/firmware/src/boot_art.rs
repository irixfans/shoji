//! The boot-art lockup on the graphical menu, drawn by `shojiart` through the firmware's pen: the
//! cube then the wordmark on the big-endian firmware, the flag then the wordmark on the little-endian.
//! Behind the `boot-art` feature.

use crate::gui_toolkit::device::Pen;
use crate::rt::Global;
use shojiart::{Canvas, badge};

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
        let mut pen = Recorder { cv: MemCanvas::new(1280, 150) };
        let blank = pen.cv.hash();
        draw(&mut pen, 150, 200, 1280, 150);
        assert_eq!(pen.cv.hash(), blank);
    }
}
