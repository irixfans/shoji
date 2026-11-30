//! The chrome glint: the wordmark's palette entries and the mark's highlight entries run toward
//! white in a sweep while the PROM waits. A palette cycle, not a fill sweep: a few writes a frame,
//! no mask walker, no stored frames.

use crate::Canvas;
use crate::badge::PALETTE;

/// A frame is 2^22 ticks of the PROM's 66.6665 MHz timer, about 63 ms.
pub const FRAME_SHIFT: u32 = 22;
/// Frames per cycle: the sweep takes the first 18 and the badge rests for the other 46.
const CYCLE: u32 = 64;
/// The frame at which the mark's highlight entries are brightest: the sweep starts on the mark.
const MARK_PEAK: u32 = 3;
/// The frame at which each wordmark entry (11, 12, 13: top chrome band, horizon, swoosh) is brightest.
const PEAKS: [u32; 3] = [7, 11, 15];
/// Brightness steps either side of a peak; at the peak the entry is white.
const STEPS: u32 = 3;

fn level(frame: u32, peak: u32) -> u32 {
    STEPS.saturating_sub((frame % CYCLE).abs_diff(peak))
}

fn lift(base: u8, level: u32) -> u8 {
    (u32::from(base) + (255 - u32::from(base)) * level / STEPS) as u8
}

fn paint<C: Canvas>(c: &mut C, mark: &[(u8, u8, u8, u8)], was: u32, now: u32) {
    let word = PALETTE.iter().zip(PEAKS);
    for (&(idx, r, g, b), peak) in word.chain(mark.iter().zip([MARK_PEAK; 4])) {
        let l = level(now, peak);
        if l | level(was, peak) != 0 {
            c.set_palette(idx, lift(r, l), lift(g, l), lift(b, l));
        }
    }
}

/// Bring the palette to the frame `ticks` falls in, if that is not the frame `last` holds. `mark`
/// is the mark's highlight entries (at most four). Does nothing, and returns false, when the badge
/// was not `drawn` or the frame is unchanged.
pub fn step<C: Canvas>(c: &mut C, mark: &[(u8, u8, u8, u8)], last: &mut u32, ticks: u32, drawn: bool) -> bool {
    let now = ticks >> FRAME_SHIFT;
    if !drawn || now == *last {
        return false;
    }
    paint(c, mark, *last, now);
    *last = now;
    true
}

/// Put every entry back as drawn, for a wait that ends mid-sweep.
pub fn rest<C: Canvas>(c: &mut C, mark: &[(u8, u8, u8, u8)], last: &mut u32) {
    paint(c, mark, *last, 0);
    *last = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cube, flag};

    /// The mark each test runs under, one per byte order.
    const MARKS: [&[(u8, u8, u8, u8)]; 2] = [&cube::GLINT, &flag::GLINT];

    struct Pal {
        pal: [[u8; 3]; 96],
        writes: u32,
    }
    impl Pal {
        fn new(mark: &[(u8, u8, u8, u8)]) -> Self {
            let mut pal = [[0; 3]; 96];
            for &(i, r, g, b) in PALETTE.iter().chain(mark) {
                pal[i as usize] = [r, g, b];
            }
            Pal { pal, writes: 0 }
        }
    }
    impl Canvas for Pal {
        fn size(&self) -> (i32, i32) {
            (0, 0)
        }
        fn colour(&mut self, _: u8) {}
        fn fill(&mut self, _: i32, _: i32, _: i32, _: i32) {}
        fn set_palette(&mut self, i: u8, r: u8, g: u8, b: u8) {
            self.pal[i as usize] = [r, g, b];
            self.writes += 1;
        }
    }

    fn at(frame: u32) -> u32 {
        frame << FRAME_SHIFT
    }

    #[test]
    fn the_sweep_repeats_every_cycle() {
        for mark in MARKS {
            let (mut c, mut last) = (Pal::new(mark), 0);
            let mut seen = std::vec::Vec::new();
            for f in 1..=3 * CYCLE {
                step(&mut c, mark, &mut last, at(f), true);
                seen.push(c.pal);
            }
            for f in 0..2 * CYCLE as usize {
                assert_eq!(seen[f], seen[f + CYCLE as usize], "frame {}", f + 1);
            }
            assert!(seen.iter().any(|p| *p != Pal::new(mark).pal), "the sweep lights something");
        }
    }

    #[test]
    fn nothing_is_written_inside_a_frame_or_with_the_badge_undrawn() {
        for mark in MARKS {
            let (mut c, mut last) = (Pal::new(mark), 0);
            for t in [at(4), at(4) + 1, at(5) - 1, at(5)] {
                let wrote = c.writes;
                let changed = step(&mut c, mark, &mut last, t, true);
                assert_eq!(changed, c.writes != wrote);
            }
            let (writes, held) = (c.writes, last);
            assert!(!step(&mut c, mark, &mut last, at(9), false));
            assert!(!step(&mut c, mark, &mut last, at(5), true));
            assert_eq!((c.writes, last), (writes, held));
            for f in 1..CYCLE {
                let mut one = Pal::new(mark);
                step(&mut one, mark, &mut (f - 1), at(f), true);
                assert!(one.writes <= 8, "frame {f}");
            }
        }
    }

    #[test]
    fn a_full_cycle_leaves_the_palette_as_found() {
        for mark in MARKS {
            let (mut c, mut last) = (Pal::new(mark), 0);
            for f in 1..=CYCLE {
                step(&mut c, mark, &mut last, at(f), true);
            }
            assert_eq!(c.pal, Pal::new(mark).pal);
        }
    }

    #[test]
    fn skipped_frames_and_rest_restore_the_palette() {
        for mark in MARKS {
            let (mut c, mut last) = (Pal::new(mark), 0);
            step(&mut c, mark, &mut last, at(5), true);
            assert_ne!(c.pal, Pal::new(mark).pal);
            step(&mut c, mark, &mut last, at(40), true);
            assert_eq!(c.pal, Pal::new(mark).pal);
            step(&mut c, mark, &mut last, at(7), true);
            rest(&mut c, mark, &mut last);
            assert_eq!((c.pal, last), (Pal::new(mark).pal, 0));
        }
    }

    #[test]
    fn each_entry_is_white_at_its_peak() {
        for mark in MARKS {
            let (mut c, mut last) = (Pal::new(mark), 0);
            step(&mut c, mark, &mut last, at(PEAKS[0]), true);
            assert_eq!(c.pal[PALETTE[0].0 as usize], [255, 255, 255]);
            step(&mut c, mark, &mut last, at(MARK_PEAK), true);
            for &(i, ..) in mark {
                assert_eq!(c.pal[i as usize], [255, 255, 255], "entry {i}");
            }
        }
    }

    #[test]
    fn an_entry_ramps_up_to_its_peak_and_down_in_equal_thirds() {
        let (idx, r, g, b) = PALETTE[0];
        let lifted = |l: u32| [lift(r, l), lift(g, l), lift(b, l)];
        let mut c = Pal::new(&cube::GLINT);
        let mut last = 0;
        let mut seen = std::vec::Vec::new();
        for f in PEAKS[0] - STEPS..=PEAKS[0] + STEPS {
            step(&mut c, &cube::GLINT, &mut last, at(f), true);
            seen.push(c.pal[idx as usize]);
        }
        assert_eq!(seen, [0, 1, 2, 3, 2, 1, 0].map(lifted));
        assert_eq!(lifted(0), [r, g, b]);
        assert_eq!(lifted(STEPS), [255; 3]);
    }

    #[test]
    fn the_mark_entries_are_the_highlights_the_marks_draw_with() {
        let ids = |m: &[(u8, u8, u8, u8)]| m.iter().map(|e| e.0).collect::<std::vec::Vec<_>>();
        assert_eq!(ids(&cube::GLINT), [16, 17, 18, 19]);
        assert_eq!(ids(&flag::GLINT), [61, 64, 67, 70]);
    }
}
