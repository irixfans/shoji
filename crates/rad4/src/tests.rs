use std::collections::BTreeMap;
use std::vec::Vec;

use super::*;

#[derive(Default)]
struct Rec {
    /// (region, offset, value) of every store, in order.
    writes: Vec<(u8, u32, u32)>,
    bar0: BTreeMap<u32, u32>,
}

impl Bus for Rec {
    fn bar0_read(&mut self, off: u32) -> u32 {
        self.bar0.get(&off).copied().unwrap_or(0)
    }
    fn bar0_write(&mut self, off: u32, v: u32) {
        self.writes.push((0, off, v));
        self.bar0.insert(off, v);
    }
    fn bar2_write(&mut self, off: u32, v: u32) {
        self.writes.push((2, off, v));
    }
    fn bar2_read(&mut self, _: u32) -> u32 {
        0
    }
}

/// The RAMDAC registers written, as (index, value) pairs following the index and data ports like the chip does.
fn ramdac(w: &[(u8, u32, u32)]) -> Vec<(u16, u8, bool)> {
    let (mut lo, mut hi) = (0u32, 0u32);
    let mut out = Vec::new();
    for &(r, off, v) in w {
        if r != 2 {
            continue;
        }
        match off {
            bar2::RAMDAC_INDEX_LOW => lo = v,
            bar2::RAMDAC_INDEX_HIGH => hi = v,
            bar2::RAMDAC_DATA => {
                out.push(((hi << 8 | lo) as u16, v as u8, false));
                lo += 1;
            }
            bar2::RAMDAC_MULTI => {
                out.push(((hi << 8 | lo) as u16, v as u8, true));
            }
            _ => {}
        }
    }
    out
}

fn single(w: &[(u8, u32, u32)]) -> Vec<(u16, u8)> {
    ramdac(w).into_iter().filter(|x| !x.2).map(|x| (x.0, x.1)).collect()
}

#[test]
fn the_mode_table_is_the_drivers_with_a_stride_of_four_times_the_width() {
    assert_eq!(MODES.len(), 13);
    for m in MODES {
        // the horizontal total is a quarter of the width plus the blank, the vertical total the height plus the blank
        assert_eq!(m.h[0], m.width / 4 + m.h[1], "{m:?}");
        assert_eq!(m.v[0], m.height + m.v[1], "{m:?}");
        assert!(m.bytes() <= FB_LEN, "{m:?} fits 8 MiB");
    }
    assert_eq!((MODES[0].width, MODES[0].height, MODES[0].hz, MODES[0].pll), (1280, 1024, 60, [0x87, 0x0b]));
    assert_eq!(MODES[0].stride(), 5120);
    assert_eq!(MODES[11].bytes(), 8_294_400);
}

#[test]
fn the_pll_bytes_give_each_modes_pixel_clock_from_a_33_mhz_reference() {
    // RGB561: M * fref / (N * L) for range code 3, M * fref / (2 * N * L) otherwise; L 4, 2, 1, 1 for codes 0 to 3
    let want = [108_000_000u64, 130_821_428, 148_500_000, 178_200_000, 199_941_176, 186_000_000, 186_000_000, 31_968_750, 36_000_000, 64_232_142, 75_000_000, 199_941_176, 84_975_000];
    for (m, w) in MODES.iter().zip(want) {
        assert_eq!(m.pixel_clock_hz(), w, "{m:?}");
    }
}

#[test]
fn only_mode_9_has_a_clock_between_two_pll_ranges_and_it_is_not_offered() {
    let gap: Vec<usize> = (0..MODES.len()).filter(|&i| !MODES[i].clock_in_range()).collect();
    assert_eq!(gap, [9]);
    // 64.23 MHz with range code 2, which starts at 65 MHz; range code 1 ends at 64 MHz
    assert_eq!((MODES[9].width, MODES[9].height, MODES[9].pll[0] >> 6, MODES[9].pixel_clock_hz()), (1024, 768, 2, 64_232_142));
    assert!(!MODES[9].offered());
    let listed: Vec<usize> = offered().collect();
    assert_eq!(listed, [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12], "the others keep their indices");
}

#[test]
fn the_plane_mask_groups_are_colour_overlay_and_window_type() {
    assert_eq!(plane::COLOR | plane::OVERLAY | plane::WINDOW_TYPE, 0xffff_ffff);
    assert_eq!(plane::COLOR & plane::OVERLAY, 0);
    assert_eq!((plane::SCREEN, plane::OVERLAY), (0x0fff_ffff, 0x0f00_0000));
}

#[test]
fn horizontal_bank_0_enables_display_after_the_blank_and_marks_the_line_end_two_words_early() {
    let m = &MODES[0]; // T 422, B 102, S 12, E 40
    let s = DEFAULT_SYNC;
    assert_eq!(h_word(0, 101, m, s) & 8, 0);
    assert_eq!(h_word(0, 102, m, s) & 8, 8);
    assert_eq!(h_word(0, 99, m, s) & 2, 0);
    assert_eq!(h_word(0, 100, m, s) & 2, 2, "B - 2");
    assert_eq!(h_word(0, 419, m, s) & 2, 2);
    assert_eq!(h_word(0, 420, m, s) & 2, 0, "T - 2 ends it");
    for bank in 0..3 {
        assert_eq!(h_word(bank, 420, m, s) & 5, 5, "bank {bank} end of line");
        assert_eq!(h_word(bank, 419, m, s) & 5, 0);
        assert_eq!(h_word(bank, 421, m, s) & 5, 0);
    }
    assert_eq!(h_word(1, 200, m, s) & 8, 0, "only bank 0 has the display enable");
}

#[test]
fn horizontal_sync_window_is_inverted_in_banks_0_and_1_and_plain_in_bank_3() {
    let m = &MODES[0];
    let s = DEFAULT_SYNC;
    for i in [0, 11, 40, 41, 300] {
        assert_eq!(h_word(0, i, m, s) >> 6 & 1, 1, "outside the window, bank 0, word {i}");
        assert_eq!(h_word(1, i, m, s) >> 6 & 1, 1);
        assert_eq!(h_word(2, i, m, s) >> 6 & 1, 0);
    }
    for i in [12, 13, 39] {
        assert_eq!(h_word(0, i, m, s) >> 6 & 1, 0, "inside, bank 0, word {i}");
        assert_eq!(h_word(1, i, m, s) >> 6 & 1, 0);
        assert_eq!(h_word(2, i, m, s) >> 6 & 1, 1);
    }
}

#[test]
fn the_sync_output_bit_follows_type_and_polarity_five_words_late() {
    let m = &MODES[0]; // sync window 12..40, delayed 17..45
    // sync on green (2): banks 0 and 1 are high outside the delayed window and low inside; bank 3 the reverse
    let g = Sync { hp: 0, vp: 0, sel: 2 };
    assert_eq!(h_word(0, 16, m, g) >> 7 & 1, 1);
    assert_eq!(h_word(0, 17, m, g) >> 7 & 1, 0);
    assert_eq!(h_word(0, 44, m, g) >> 7 & 1, 0);
    assert_eq!(h_word(0, 45, m, g) >> 7 & 1, 1);
    assert_eq!(h_word(2, 16, m, g) >> 7 & 1, 0);
    assert_eq!(h_word(2, 17, m, g) >> 7 & 1, 1);
    // separate sync (0): positive polarity inverts, and the bank 3 level is the complement
    let sep_pos = Sync { hp: 1, vp: 0, sel: 0 };
    assert_eq!(h_word(0, 16, m, sep_pos) >> 7 & 1, 0);
    assert_eq!(h_word(0, 20, m, sep_pos) >> 7 & 1, 1);
    let sep_neg = Sync { hp: 0, vp: 0, sel: 0 };
    assert_eq!(h_word(2, 16, m, sep_neg) >> 7 & 1, 1);
    assert_eq!(h_word(2, 20, m, sep_neg) >> 7 & 1, 0);
    // type 3 with positive polarity: bit 7 follows the polarity outside the window and is never set inside
    let t3 = Sync { hp: 1, vp: 0, sel: 3 };
    assert_eq!(h_word(0, 16, m, t3) >> 7 & 1, 0, "outside: set only for polarity 0");
    assert_eq!(h_word(0, 20, m, t3) >> 7 & 1, 0, "inside: never");
}

#[test]
fn the_vertical_bank_blanks_the_lines_before_and_after_and_pulses_at_the_frame_start() {
    let m = &MODES[0]; // T 1065, B 41, S 1, E 3
    let s = DEFAULT_SYNC;
    // blank: i < B - S = 40 or i >= T - S = 1064
    assert_eq!(v_word(0, m, s) >> 6 & 1, 1);
    assert_eq!(v_word(39, m, s) >> 6 & 1, 1);
    assert_eq!(v_word(40, m, s) >> 6 & 1, 0);
    assert_eq!(v_word(1063, m, s) >> 6 & 1, 0);
    assert_eq!(v_word(1064, m, s) >> 6 & 1, 1);
    // sync pulse lines 0 to 2
    assert_eq!(v_word(2, m, s) >> 1 & 1, 1);
    assert_eq!(v_word(3, m, s) >> 1 & 1, 0);
    // the last line
    assert_eq!(v_word(1064, m, s) & 1, 1);
    assert_eq!(v_word(1063, m, s) & 1, 0);
    // vertical sync polarity: with separate sync and positive polarity the pulse is high and the rest low
    let pos = Sync { hp: 0, vp: 1, sel: 0 };
    assert_eq!(v_word(0, m, pos) >> 7 & 1, 1);
    assert_eq!(v_word(10, m, pos) >> 7 & 1, 0);
    let neg = Sync { hp: 0, vp: 0, sel: 0 };
    assert_eq!(v_word(0, m, neg) >> 7 & 1, 0);
    assert_eq!(v_word(10, m, neg) >> 7 & 1, 1);
    // composite sync holds it high on the pulse lines
    let comp = Sync { hp: 0, vp: 0, sel: 1 };
    assert_eq!(v_word(0, m, comp) >> 7 & 1, 1);
}

#[test]
fn a_mode_is_programmed_in_the_drivers_order_between_two_board_control_writes() {
    let mut r = Rec::default();
    program_mode(&mut r, &MODES[0], DEFAULT_SYNC);
    let w = &r.writes;
    assert_eq!(w[0], (2, bar2::BOARD_CONTROL, 0));
    assert_eq!(*w.last().unwrap(), (2, bar2::BOARD_CONTROL, 0x20));
    // PLL first: index 0x21 then the two bytes
    assert_eq!(&w[1..5], &[(2, bar2::RAMDAC_INDEX_LOW, 0x21), (2, bar2::RAMDAC_INDEX_HIGH, 0), (2, bar2::RAMDAC_DATA, 0x87), (2, bar2::RAMDAC_DATA, 0x0b)]);
    // then the vertical bank (1065 words), the three horizontal banks (422 each), then the sync register
    let pos = |a: u32| w.iter().position(|x| x.1 == a).unwrap();
    assert!(pos(bar2::V_BANK) < pos(bar2::H_BANK[0]) && pos(bar2::H_BANK[0]) < pos(bar2::H_BANK[1]) && pos(bar2::H_BANK[1]) < pos(bar2::H_BANK[2]));
    assert_eq!(w.iter().filter(|x| x.1 >= bar2::V_BANK && x.1 < bar2::V_BANK + 4 * 2048).count(), 1065);
    for b in bar2::H_BANK {
        assert_eq!(w.iter().filter(|x| x.1 >= b && x.1 < b + 4 * 1024).count(), 422);
    }
    assert_eq!(single(w).last(), Some(&(0x20, 0x23)), "sync on green, the default");
    let sync_at = w.iter().rposition(|x| x.1 == bar2::RAMDAC_DATA).unwrap();
    assert!(sync_at > pos(bar2::H_BANK[2]), "the sync value follows the banks");
    // the unused fourth bank is never written
    assert!(w.iter().all(|x| !(x.1 >= 0xa0_2000 && x.1 < 0xa0_3000)));
}

#[test]
fn the_general_initialisation_writes_the_configuration_registers_the_driver_does() {
    let mut r = Rec::default();
    init_ramdac(&mut r);
    let s = single(&r.writes);
    let at = |i: u16| -> Vec<u8> { s.iter().filter(|x| x.0 == i).map(|x| x.1).collect() };
    // configuration 1 to 4 are consecutive single-cycle writes
    assert_eq!(&s[..4], &[(1, 0x2c), (2, 0x19), (3, 0x41), (4, 0x45)]);
    assert_eq!(at(0x10), [0]);
    assert_eq!(at(0x30), [0x60]);
    assert_eq!(at(0x5f), [0x04]);
    assert_eq!(at(0x82), [0]);
    // the window attribute tables are 256 two-cycle entries, the gamma ramps 256 each
    // the data writes that follow setting the index to `at`, up to the next write that is not to the multi-cycle port
    let seg = |at: u16| -> Vec<u32> {
        let start = (0..r.writes.len())
            .find(|&k| r.writes[k] == (2, bar2::RAMDAC_INDEX_LOW, at as u32 & 0xff) && r.writes[k + 1] == (2, bar2::RAMDAC_INDEX_HIGH, (at >> 8) as u32))
            .unwrap();
        r.writes[start + 2..].iter().take_while(|x| x.1 == bar2::RAMDAC_MULTI).map(|x| x.2).collect()
    };
    let fb = seg(0x1000);
    assert_eq!(fb.len(), 512);
    assert!(fb.chunks(2).all(|c| c == [0x0d, 0x80]));
    let ov = seg(0x1400);
    assert_eq!(ov.len(), 512);
    assert!(ov.chunks(2).all(|c| c == [0x0c, 0x40]));
    assert_eq!(seg(0x0f00), [0x28; 16]);
    assert_eq!(seg(0x0e00), [0; 16]);
    assert_eq!(seg(0x0a11), [0, 0, 0, 255, 255, 255]);
    let g = seg(0x3400);
    assert_eq!(g.len(), 512);
    assert!(g.chunks(2).enumerate().all(|(i, c)| c == [i as u32, 0]));
    // the first gamma entry's two cycles and a mid-table one
    let gamma_start = r.writes.iter().position(|x| x.1 == bar2::RAMDAC_INDEX_HIGH && x.2 == 0x30).unwrap();
    assert_eq!(r.writes[gamma_start - 1], (2, bar2::RAMDAC_INDEX_LOW, 0));
    assert_eq!((r.writes[gamma_start + 1], r.writes[gamma_start + 2]), ((2, bar2::RAMDAC_MULTI, 0), (2, bar2::RAMDAC_MULTI, 0)));
    assert_eq!((r.writes[gamma_start + 5].2, r.writes[gamma_start + 6].2), (2, 0), "entry 2: index 2, then zero");
}

#[test]
fn the_bus_interface_gets_a_32_bit_local_bus_and_the_dma_read_command() {
    let mut r = Rec::default();
    r.bar0.insert(bar0::EEPROM_CTL, 0x0300_0001);
    init_bus(&mut r);
    assert_eq!(r.writes, [(0, 0x18, 0xf843_03c3), (0, 0x6c, 0x0300_000c)]);
}

#[test]
fn clearing_opens_the_mask_for_the_visible_area_and_leaves_the_top_byte_masked_after() {
    let mut r = Rec::default();
    clear(&mut r, &MODES[7]); // 640 x 480
    assert_eq!(r.writes.first(), Some(&(2, bar2::PLANE_MASK, 0x0fff_ffff)), "colour and overlay, not the window type nibble");
    assert_eq!(r.writes.last(), Some(&(2, bar2::PLANE_MASK, 0x00ff_ffff)));
    assert_eq!(r.writes.len() as u32, 2 + 640 * 480);
    assert!(r.writes[1..r.writes.len() - 1].iter().all(|x| x.1 < MODES[7].bytes() && x.2 == 0));
}

#[test]
fn start_runs_the_bus_ramdac_mode_and_clear_in_that_order() {
    let mut r = Rec::default();
    start(&mut r, &MODES[7], DEFAULT_SYNC);
    let first = |a: u32| r.writes.iter().position(|x| x.1 == a).unwrap();
    assert!(first(bar0::LOCAL_BUS) < first(bar2::RAMDAC_INDEX_LOW));
    assert!(first(bar2::RAMDAC_MULTI) < first(bar2::V_BANK));
    let last_mask = r.writes.iter().rposition(|x| x.1 == bar2::PLANE_MASK).unwrap();
    assert_eq!(last_mask, r.writes.len() - 1);
}

mod gdi_head {
    use super::*;
    use crate::gdi::{self, Gdi, Path};
    use gdi_core::{Chip, Mirror, Point, Rect};

    const MODE: usize = 7; // 640 x 480, stride 2560

    /// A mirror of mode 7 whose pixel (x, y) is its own index with a set top byte, so a store names the pixel it came from.
    fn pixels() -> Vec<u8> {
        (0..640 * 480u32).flat_map(|i| (i | 0xaa00_0000).to_le_bytes()).collect()
    }

    fn mirror(p: &[u8]) -> Mirror {
        // SAFETY: `p` outlives the mirror in each test
        unsafe { Mirror::new(p.as_ptr(), 2560, 640, 480, 4) }
    }

    fn stores(rects: &[Rect]) -> Vec<(u8, u32, u32)> {
        let mut w = Vec::new();
        for r in rects {
            for y in r.top..r.bottom {
                for x in r.left..r.right {
                    w.push((2, y as u32 * 2560 + 4 * x as u32, (y as u32 * 640 + x as u32) | 0xaa00_0000));
                }
            }
        }
        w
    }

    #[test]
    fn a_rectangle_is_stored_a_word_a_pixel_row_by_row_and_clipped_to_the_screen() {
        let (p, mut g) = (pixels(), Gdi::new(Rec::default(), MODE, Path::Push));
        g.push(&mirror(&p), Rect::new(10, 5, 14, 7));
        g.push(&mirror(&p), Rect::new(-5, -5, 2, 1));
        let w = g.into_bus().writes;
        assert_eq!(w, [stores(&[Rect::new(10, 5, 14, 7)]), stores(&[Rect::new(0, 0, 2, 1)])].concat());
    }

    #[test]
    fn a_split_rectangle_and_a_full_screen_push_store_the_same_pixels_as_their_parts() {
        let p = pixels();
        let parts = [Rect::new(0, 0, 3, 2), Rect::new(5, 4, 8, 5)];
        let mut g = Gdi::new(Rec::default(), MODE, Path::Push);
        g.push_many(&mirror(&p), &parts);
        assert_eq!(g.into_bus().writes, stores(&parts));
        let mut g = Gdi::new(Rec::default(), MODE, Path::Push);
        g.push_many(&mirror(&p), &[Rect::new(0, 0, 640, 480)]);
        let w = g.into_bus().writes;
        assert_eq!(w.len(), 640 * 480);
        assert_eq!(w, stores(&[Rect::new(0, 0, 640, 480)]));
    }

    #[test]
    fn the_punt_reference_touches_no_register_and_hands_every_call_back() {
        let (p, mut g) = (pixels(), Gdi::new(Rec::default(), MODE, Path::Punt));
        g.push(&mirror(&p), Rect::new(0, 0, 640, 480));
        g.push_many(&mirror(&p), &[Rect::new(1, 1, 9, 9)]);
        g.fence();
        assert!(!g.fill(Rect::new(0, 0, 8, 8), 1) && !g.copy(Point { x: 0, y: 0 }, Rect::new(8, 8, 16, 16)));
        assert!(!g.set_pointer(None, Point::default(), None) && !g.glyph_accel());
        assert_eq!(g.bus(), (0, 0));
        assert!(g.into_bus().writes.is_empty());
    }

    #[test]
    fn stores_and_loads_are_counted_apart_and_reset_together() {
        let (p, mut g) = (pixels(), Gdi::new(Rec::default(), MODE, Path::Push));
        g.push(&mirror(&p), Rect::new(0, 0, 4, 2));
        assert_eq!(g.bus(), (8, 0));
        g.read_word(0);
        g.read_word(4);
        g.read_word(8);
        assert_eq!(g.bus(), (8, 3));
        g.bus_reset();
        assert_eq!(g.bus(), (0, 0));
    }

    #[test]
    fn stop_writes_the_boot_mode_again_only_when_another_was_set_and_resets_nothing() {
        let mut want = Rec::default();
        program_mode(&mut want, &MODES[BOOT_MODE], DEFAULT_SYNC);
        open_mask(&mut want);
        let mut g = Gdi::new(Rec::default(), MODE, Path::Push);
        g.stop();
        let p = pixels();
        g.push(&mirror(&p), Rect::new(0, 1, 1, 2));
        let w = g.into_bus().writes;
        assert_eq!(w[..want.writes.len()], want.writes[..]);
        // no bus set-up, RAMDAC tables or clear, and the next push uses the boot mode's stride
        assert!(w[..want.writes.len()].iter().all(|x| x.0 == 2 && x.1 >= 0x90_0000 && x.2 != 0xffff_ffff));
        assert_eq!(&w[want.writes.len()..], &[(2, 5120, 640 | 0xaa00_0000)]);

        let mut r = Rec::default();
        assert_eq!(gdi::stop(&mut r, BOOT_MODE), BOOT_MODE);
        assert_eq!(r.writes, [(2, bar2::PLANE_MASK, 0x00ff_ffff)]);
    }
}

mod window {
    use super::*;
    use crate::gdi::{mode_index, Gdi, Path, Window};
    use gdi_core::{Chip, Mirror, Rect};
    use std::vec;

    /// A frame buffer's worth of words with sentinel values around the part a test writes.
    fn fb() -> Vec<u32> {
        vec![0x5a5a_5a5a; (FB_LEN / 4) as usize]
    }

    #[test]
    fn a_word_store_lands_at_its_offset_and_a_load_reads_it_back() {
        let mut m = fb();
        let mut w = unsafe { Window::new(m.as_mut_ptr().cast()) };
        w.bar2_write(0x1000, 0xdead_beef);
        w.bar2_write(FB_LEN - 4, 0x1234_5678);
        assert_eq!(w.bar2_read(0x1000), 0xdead_beef);
        assert_eq!(w.bar2_read(FB_LEN - 4), 0x1234_5678);
        assert_eq!(w.refused(), 0);
        drop(w);
        assert_eq!((m[0x400], m[m.len() - 1], m[0x401]), (0xdead_beef, 0x1234_5678, 0x5a5a_5a5a));
    }

    #[test]
    fn registers_and_offsets_past_the_mapping_are_refused_not_forwarded() {
        let mut m = fb();
        let mut w = unsafe { Window::new(m.as_mut_ptr().cast()) };
        // the plane mask and board control sit above the frame buffer in BAR2; BAR0 is not mapped for the DLL
        w.bar2_write(bar2::PLANE_MASK, 0);
        w.bar2_write(bar2::BOARD_CONTROL, 0);
        w.bar2_write(FB_LEN, 1);
        w.bar2_write(FB_LEN - 2, 1);
        w.bar2_write(0x1002, 1);
        w.bar0_write(bar0::LOCAL_BUS, 0);
        assert_eq!(w.bar2_read(bar2::PLANE_MASK), !0);
        assert_eq!(w.bar0_read(bar0::EEPROM_CTL), !0);
        assert_eq!(w.refused(), 8);
        drop(w);
        assert!(m.iter().all(|&x| x == 0x5a5a_5a5a));
    }

    #[test]
    fn the_head_pushes_through_the_window_and_counts_stores() {
        let (mut m, mode) = (fb(), 7); // 640 x 480
        let px: Vec<u8> = (0..640 * 480u32).flat_map(|i| (i | 0xaa00_0000).to_le_bytes()).collect();
        let mirror = unsafe { Mirror::new(px.as_ptr(), 2560, 640, 480, 4) };
        let mut g = Gdi::new(unsafe { Window::new(m.as_mut_ptr().cast()) }, mode, Path::Push);
        g.push(&mirror, Rect::new(2, 3, 4, 4));
        assert_eq!((g.bus(), g.board().refused()), ((2, 0), 0));
        drop(g);
        let at = 3 * 640 + 2;
        assert_eq!(&m[at..at + 3], &[at as u32 | 0xaa00_0000, at as u32 + 1 | 0xaa00_0000, 0x5a5a_5a5a]);
    }

    #[test]
    fn the_largest_mode_fits_the_mapping() {
        assert!(MODES.iter().all(|m| m.bytes() <= FB_LEN));
    }

    #[test]
    fn the_miniports_current_mode_must_be_one_of_ours_at_its_own_size_and_32_bits() {
        assert_eq!(mode_index(0, 1280, 1024, 32), Some(0));
        assert_eq!(mode_index(11, 1920, 1080, 32), Some(11));
        assert_eq!(mode_index(13, 1280, 1024, 32), None);
        assert_eq!(mode_index(0, 1024, 768, 32), None);
        assert_eq!(mode_index(9, 1024, 768, 32), None, "mode 9 is not offered");
        assert_eq!(mode_index(0, 1280, 1024, 16), None);
    }
}
