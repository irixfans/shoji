//! The words that place a GL window on the pipe: the clip, read-clip and bank packets, the display ID that carries the window's buffer
//! select, and the swap sequence (kona `platforms/ir/window-packets.md`, `swap-and-retrace-completion.md` and `command-table.md`
//! section 7.4; read from the 6.5.30m kernel and firmware, no hardware). All of it is the IRIX senders' words; what the pipe does with the
//! mode byte's bits is unknown there.
use crate::tokens as tk;
use kona_defs::token as t;

/// The widest and tallest padded window the X server's margin rule allows (kona `opengl.md`, `RRM_VALIDATECLIP`).
const PAD_W: i64 = 3840;
const PAD_H: i64 = 2184;
/// The padded area's size the rule aims at: 2^23 pixels, kept as the 2^21 of its square-root form.
const AREA_TERM: u64 = 1 << 21;

/// A GL window on the screen, in pixels from the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

fn isqrt(n: u64) -> u64 {
    let (mut lo, mut hi) = (0u64, 1 << 32);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if mid * mid <= n {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// The guard margin per side the X server gives a window of `w` by `h`: c = trunc(sqrt(s^2 - w*h/4 + 2^21) - s - 1) with s = (w + h) / 4,
/// cut back to the 3840 by 2184 box when the padded width or height passes 3840 (established arithmetic, use in the pipe inferred).
/// Returns the margin of x and of y.
pub fn margin(w: u32, h: u32) -> (u32, u32) {
    let (w, h) = (w as i64, h as i64);
    // 16 (s^2 - w*h/4 + 2^21) = (w - h)^2 + 2^25, so sqrt(...) - s - 1 = (sqrt((w - h)^2 + 2^25) - (w + h) - 4) / 4
    let d = ((w - h) * (w - h)) as u64 + 16 * AREA_TERM;
    let c = ((isqrt(d) as i64 - (w + h) - 4) / 4).max(0);
    let (cx, cy) = if w + 2 * c > PAD_W {
        ((PAD_W - w) / 2, (PAD_H - h) / 2)
    } else if h + 2 * c > PAD_W {
        ((PAD_H - w) / 2, (PAD_W - h) / 2)
    } else {
        (c, c)
    };
    (cx.max(0) as u32, cy.max(0) as u32)
}

/// What a window's packets are made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// The visible window, clipped to the screen.
    pub rect: Rect,
    /// The screen's height: the clip's origin is the window's bottom-left corner.
    pub screen_h: u32,
    /// The window id the clip carries (its display ID).
    pub wid: u32,
    /// Another window covers part of it.
    pub obscured: bool,
}

/// `VALIDATE_CLIP`'s eleven words: origin (x, then y from the bottom), sizes with the margin in the high halves, piece 0, the plane offset,
/// the window id and whether the clip is more than the window's rectangle. The plane offset is 0: the GLX window private that carries
/// one is the X server's.
pub fn clip(p: &Place) -> [u32; 11] {
    let r = p.rect;
    let (cx, cy) = margin(r.w, r.h);
    let yorg = p.screen_h as i32 - r.y - r.h as i32;
    [r.x as u32, yorg as u32, r.w | cx << 16, r.h | cy << 16, r.x as u32, yorg as u32, r.w, r.h, 0, p.wid, p.obscured as u32]
}

/// `VALIDATE_READCLIP`'s three words: the read drawable's origin and plane offset. A window that is its own read drawable shares the
/// draw clip's.
pub fn read_clip(p: &Place) -> [u32; 3] {
    let c = clip(p);
    [c[0], c[1], c[8]]
}

/// The display-ID window id: the firmware turns it into an id and a mask for the clip register. Ids 1 to 0x3e select themselves, 0x3f
/// and up are the reserved and group ranges that this driver does not allocate.
pub const FIRST_DID: u32 = 13;
pub const LAST_DID: u32 = 0x3e;

/// The mode byte of one of our windows' display IDs: 24-bit RGB (bits 4:2 clear), with bit 0 the back buffer on display. The kernel owns
/// bits 1:0 and rewrites bit 0 at each swap (kona `command-table.md` section 7.4).
pub const fn mode_byte(bank: u32) -> u32 {
    bank & 1
}

/// `DISPMODE` for a swap, or for the first load of an ID: no drawable word (no swap-table update), the ID, the mode byte.
pub fn dispmode(did: u32, bank: u32) -> [u32; 4] {
    tk::dispmode(did, mode_byte(bank))
}

/// `VALIDATE_BANK`'s two words: the draw and read side's displayed bank, 0 or 1, the swap parity.
pub const fn bank(draw: u32, read: u32) -> [u32; 2] {
    [draw & 1, read & 1]
}

/// One packet of a swap, in the order `KONAschedswapbuf` sends them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swap {
    pub bank: [u32; 2],
    pub nop: [u32; 1],
    pub mode: [u32; 3],
    pub seqid: [u32; 1],
}

/// The swap of a window whose buffers flip to `new_bank` on ID `did`, waiting for tag `seq` (a plain double-buffered swap: no swap group,
/// no network, mode other than 1, kona `swap-and-retrace-completion.md`). The library sends no token itself.
pub fn swap(did: u32, new_bank: u32, seq: u32) -> Swap {
    let d = dispmode(did, new_bank);
    Swap { bank: bank(new_bank, new_bank), nop: [0], mode: [d[1], d[2], d[3]], seqid: [seq] }
}

/// The `(token, payload)` pairs of a [`Swap`], each a privileged packet.
pub fn swap_packets(s: &Swap) -> [(u32, &[u32]); 4] {
    [(t::DISPLAY_BANK_SET_UP, &s.bank), (t::DISTRIBUTOR_NO_OP_PADDING_WORD, &s.nop), (tk::DISPMODE, &s.mode), (t::PUBLISH_RETRACE_SEQUENCE_NUMBER, &s.seqid)]
}

/// Whether `HH_SEQID` has reached tag `seq`: the kernel completes a record when its tag is not above the register (unsigned compare).
pub const fn reached(seqid: u32, seq: u32) -> bool {
    seq <= seqid
}

/// The display IDs of the windows, handed out in the range this driver owns.
pub struct Dids {
    used: u64,
}

impl Dids {
    pub const fn new() -> Self {
        Dids { used: 0 }
    }

    pub fn alloc(&mut self) -> Option<u32> {
        let id = (FIRST_DID..=LAST_DID).find(|&i| self.used >> i & 1 == 0)?;
        self.used |= 1 << id;
        Some(id)
    }

    pub fn free(&mut self, id: u32) {
        if (FIRST_DID..=LAST_DID).contains(&id) {
            self.used &= !(1 << id);
        }
    }
}

impl Default for Dids {
    fn default() -> Self {
        Self::new()
    }
}

/// The packets that paint display ID `did` over `r`, as the X server paints a window's ID: clip and position, the ID-plane graphics context
/// and one box (kona `display-id-painting.md`). X tokens: the desktop's context must be the one running.
pub fn paint(did: u32, r: &Rect, screen_w: u32, screen_h: u32, out: &mut [u32; 6 + 5 + 14 + 3]) {
    let (x1, y1) = (r.x + r.w as i32, r.y + r.h as i32);
    let parts: [&[u32]; 4] = [&tk::loadclip(r.x, r.y, x1, y1), &tk::loadpos(screen_w, screen_h), &tk::paint_gc(did), &tk::fill_box(r.x, r.y, x1, y1)];
    let mut n = 0;
    for p in parts {
        out[n..n + p.len()].copy_from_slice(p);
        n += p.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: Place = Place { rect: Rect { x: 0, y: 0, w: 1280, h: 1024 }, screen_h: 1024, wid: 0, obscured: false };

    #[test]
    fn the_margin_of_a_full_screen_window_is_the_pages_worked_example() {
        assert_eq!(margin(1280, 1024), (872, 872));
        let c = clip(&FULL);
        assert_eq!((c[2], c[3]), (0x0368_0500, 0x0368_0400), "the page's computed words 3 and 4");
    }

    #[test]
    fn the_margin_formula_matches_the_float_arithmetic_it_integerises() {
        for (w, h) in [(1u32, 1u32), (100, 100), (640, 480), (1280, 1024), (1000, 3000), (3000, 1000), (3840, 100), (200, 4000)] {
            let (fw, fh) = (w as f64, h as f64);
            let s = (fw + fh) / 4.0;
            let c = (s * s - fw * fh / 4.0 + 2097152.0).sqrt() - s - 1.0;
            let c = c.trunc() as i64;
            let want = if fw as i64 + 2 * c > 3840 {
                ((3840 - w as i64) / 2, (2184 - h as i64) / 2)
            } else if h as i64 + 2 * c > 3840 {
                ((2184 - w as i64) / 2, (3840 - h as i64) / 2)
            } else {
                (c, c)
            };
            assert_eq!(margin(w, h), (want.0.max(0) as u32, want.1.max(0) as u32), "{w} x {h}");
        }
    }

    #[test]
    fn a_window_that_would_pad_past_the_box_is_cut_back_to_it() {
        // 3000 wide: c is 190, 3000 + 380 stays inside; 3700 wide: c would carry it past 3840
        assert_eq!(margin(3700, 100), ((3840 - 3700) / 2, (2184 - 100) / 2));
        assert_eq!(margin(100, 3700), ((2184 - 100) / 2, (3840 - 3700) / 2));
    }

    #[test]
    fn the_clip_is_origin_from_the_bottom_sizes_with_margins_piece_zero_and_the_id() {
        let p = Place { rect: Rect { x: 100, y: 50, w: 400, h: 300 }, screen_h: 1024, wid: 13, obscured: true };
        let c = clip(&p);
        let (m, _) = margin(400, 300);
        assert_eq!(c[..2], [100, 1024 - 50 - 300]);
        assert_eq!((c[2], c[3]), (400 | m << 16, 300 | m << 16));
        assert_eq!(c[4..8], [100, 674, 400, 300], "piece 0 is the window");
        assert_eq!(c[8..], [0, 13, 1], "no plane offset, the window id, obscured");
        assert_eq!(read_clip(&p), [100, 674, 0]);
    }

    #[test]
    fn a_window_that_is_the_screen_is_not_obscured_and_starts_at_the_bottom_left() {
        let c = clip(&FULL);
        assert_eq!((c[0], c[1], c[10]), (0, 0, 0));
    }

    #[test]
    fn the_swap_is_the_four_packets_in_the_kernels_order() {
        let s = swap(14, 1, 7);
        let p = swap_packets(&s);
        assert_eq!(p[0], (0x1f4, &[1u32, 1][..]), "bank, both sides after the flip");
        assert_eq!(p[1], (0x172, &[0u32][..]));
        assert_eq!(p[2], (0x1e6, &[0u32, 14, 1][..]), "no drawable word, the display ID and the mode byte with the shown buffer");
        assert_eq!(p[3], (0x1e7, &[7u32][..]));
    }

    #[test]
    fn the_bank_alternates_with_each_swap() {
        assert_eq!(mode_byte(0), 0);
        assert_eq!(mode_byte(1), 1);
        assert_eq!(mode_byte(2), 0, "only the parity is kept");
        assert_eq!(bank(3, 2), [1, 0]);
    }

    #[test]
    fn a_tag_is_reached_when_it_is_not_above_the_register() {
        assert!(reached(5, 5));
        assert!(reached(9, 5));
        assert!(!reached(4, 5));
        assert!(reached(0, 0), "tag 0 completes on any pipe");
    }

    #[test]
    fn display_ids_are_handed_out_in_our_range_and_taken_back() {
        let mut d = Dids::new();
        assert_eq!(d.alloc(), Some(FIRST_DID));
        assert_eq!(d.alloc(), Some(FIRST_DID + 1));
        d.free(FIRST_DID);
        assert_eq!(d.alloc(), Some(FIRST_DID));
        d.free(5);
        for _ in FIRST_DID + 2..=LAST_DID {
            assert!(d.alloc().is_some());
        }
        assert_eq!(d.alloc(), None);
        assert_eq!(LAST_DID, 62, "the painted ID's six bits stop at 62");
    }

    #[test]
    fn painting_an_id_is_the_four_packet_prefix_over_the_windows_rectangle() {
        let mut out = [0; 6 + 5 + 14 + 3];
        paint(14, &Rect { x: 10, y: 20, w: 30, h: 40 }, 1280, 1024, &mut out);
        assert_eq!(out[..6], [0x12b, 1, 10, 20, 40, 60]);
        assert_eq!(out[6..11], [0x12a, 0, 0, 1280, 1024]);
        assert_eq!(out[11..25], tk::paint_gc(14));
        assert_eq!(out[25..], tk::fill_box(10, 20, 40, 60));
    }
}
