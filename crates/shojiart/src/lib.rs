//! Boot art drawn by code for every PROM, over a canvas that only fills rectangles. Palette
//! entries and fills are the O2 GBE console's 8-bit indexed model; other consoles map onto it.
#![cfg_attr(not(any(test, feature = "host")), no_std)]

pub mod badge;
#[allow(dead_code)] // the generated file also carries the test constants
mod badge_data;
pub mod canvas;
pub mod cells;
pub mod cube;
pub mod flag;
pub mod glint;
#[cfg(any(test, feature = "host"))]
pub mod host;
pub mod raster;

pub use canvas::Canvas;

/// Checks every mark has to pass, shared by the cube's and the flag's tests.
#[cfg(test)]
pub(crate) mod marktest {
    use crate::host::MemCanvas;
    use crate::{Canvas, badge};

    type Mark = fn(&mut MemCanvas, i32, i32);

    /// Colour indices a mark may use: the O2 console's free entries (11-13 are the badge's).
    fn free(i: u8) -> bool {
        matches!(i, 15..=19 | 33 | 34 | 40..=47 | 59..=95)
    }

    /// Draw `mark` alone in a canvas exactly its size: nothing is clipped, only its own free
    /// colours are used, and it fills nearly the box's height.
    pub fn checked(mark: Mark, width: i32, height: i32, palette: &[(u8, u8, u8, u8)]) -> MemCanvas {
        let mut cv = MemCanvas::new(width as usize, height as usize);
        mark(&mut cv, 0, height);
        assert_eq!(cv.clipped(), 0, "a fill left the canvas");
        let used = cv.colours_used();
        assert!(used.iter().all(|&i| free(i) && palette.iter().any(|p| p.0 == i)), "{used:?}");
        let rows = (0..height).filter(|&y| (0..width).any(|x| cv.pixel(x, y) != 0)).count() as i32;
        assert!(rows >= height - 8, "{rows} rows lit");
        cv
    }

    /// The mark and the wordmark, drawn apart on the same screen, share no pixel and sit `GAP` apart.
    pub fn apart(mark: Mark, width: i32) {
        let l = badge::place(150, 200, 1280, 1024, width).expect("fits");
        assert_eq!((l.x, l.word_x, l.width), (150, 150 + width + badge::GAP, width + badge::GAP + badge::WIDTH));
        let (mut a, mut b) = (MemCanvas::new(1280, 1024), MemCanvas::new(1280, 1024));
        a.colour(1);
        mark(&mut a, l.x, l.top);
        badge::draw_wordmark(&mut b, l.word_x, l.top);
        let cols = |cv: &MemCanvas| -> (i32, i32) {
            let xs: std::vec::Vec<i32> = (0..1280).filter(|&x| (0..1024).any(|y| cv.pixel(x, y) != 0)).collect();
            (xs[0], xs[xs.len() - 1])
        };
        let (m, w) = (cols(&a), cols(&b));
        assert!(m.1 < w.0, "mark {m:?} wordmark {w:?}");
        assert!((0..1280).all(|x| (0..1024).all(|y| a.pixel(x, y) == 0 || b.pixel(x, y) == 0)));
        assert!(m.0 >= l.x && w.1 < l.x + l.width);
    }

    /// On a screen too short or narrow for the lockup nothing is placed.
    pub fn small_screen(width: i32) {
        assert!(badge::place(150, 200, 1280, 150, width).is_none());
        assert!(badge::place(150, 200, 150 + width + badge::GAP + badge::WIDTH + 4, 1024, width).is_none());
    }
}
