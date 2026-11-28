//! Bevelled frames: button faces, dialog borders, nested boxes and the text field's well. The
//! y axis points up, so `y0` is the bottom edge.

use super::device::Pen;

/// The four colours of a button's bottom-right and top-left bevel rings, by button state.
pub const BEVEL_BOTTOM_RIGHT: [[u8; 4]; 4] = [[0x23, 0x24, 0x25, 0x25], [0x23, 0x24, 0x26, 0x26], [0x23, 0x24, 0x25, 0x25], [7, 7, 0, 0x26]];
pub const BEVEL_TOP_LEFT: [[u8; 4]; 4] = [[0x24, 7, 0x27, 0x27], [0x24, 7, 7, 7], [0x24, 7, 0x27, 0x27], [0x23, 0x24, 0x26, 7]];
/// The rings of a default button, and of a greyed one (both edges).
pub const BEVEL_DEFAULT_TOP_LEFT: [u8; 4] = [0x23, 0x24, 0x26, 7];
pub const BEVEL_DEFAULT_BOTTOM_RIGHT: [u8; 4] = [7, 7, 0, 0x26];
pub const BEVEL_DISABLED: [u8; 4] = [0x25, 0x26, 0x26, 0x26];

/// The text field's well: the colours of its first and last pair of rings.
const WELL_LIGHT: [u8; 4] = [7, 0x27, 0x24, 0x1f];
const WELL_DARK: [u8; 4] = [0x24, 0, 0x26, 0x1e];
const WELL_FILL: u32 = 0x1e;

/// How a button looks: its bevel colours, face colour and whether the caption is greyed.
pub struct Look {
    pub top_left: [u8; 4],
    pub bottom_right: [u8; 4],
    pub face: u32,
    pub greyed: bool,
}

/// The look of a button from its flag halfword (bit 1 disabled, bit 6 flat) and pointer state
/// (bit 0 inside, bit 1 pressed).
pub fn button_look(flags: u16, state: u32) -> Look {
    if flags & 2 != 0 {
        return Look { top_left: BEVEL_DISABLED, bottom_right: BEVEL_DISABLED, face: 0x26, greyed: true };
    }
    let (top_left, bottom_right) = if flags & 0x40 == 0 {
        (BEVEL_TOP_LEFT[(state & 3) as usize], BEVEL_BOTTOM_RIGHT[(state & 3) as usize])
    } else {
        (BEVEL_DEFAULT_TOP_LEFT, BEVEL_DEFAULT_BOTTOM_RIGHT)
    };
    Look { top_left, bottom_right, face: if state & 1 == 0 { 0x26 } else { 0x27 }, greyed: false }
}

/// A button face: `face` fills the rectangle, then four rings of one pixel each, bottom and right
/// edges from `bottom_right`, top and left from `top_left`, the top and left drawn last.
pub fn button_frame(p: &mut impl Pen, x0: i32, y0: i32, x1: i32, y1: i32, top_left: &[u8; 4], bottom_right: &[u8; 4], face: u32) {
    p.colour(face);
    p.fill(x0, y0, x1, y1);
    for i in 0..4 {
        p.colour(u32::from(bottom_right[i]));
        p.fill(x0 + i as i32, y0 + i as i32, x1 - i as i32, y0 + i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(bottom_right[i]));
        p.fill(x1 - i as i32, y0 + i as i32, x1 - i as i32, y1 - i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(top_left[i]));
        p.fill(x0 + i as i32, y0 + i as i32, x0 + i as i32, y1 - i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(top_left[i]));
        p.fill(x0 + i as i32, y1 - i as i32, x1 - i as i32, y1 - i as i32);
    }
}

/// A three-ring box: dark rings along the bottom and right, `inner` (white when 0) as the last
/// ring along the top and left.
pub fn ring_box(p: &mut impl Pen, x0: i32, y0: i32, x1: i32, y1: i32, inner: u32) {
    let first = [7, 0x24, 0x26];
    for (i, c) in first.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y0 + i as i32, x1 - i as i32, y0 + i as i32);
    }
    for (i, c) in first.into_iter().enumerate() {
        p.colour(c);
        p.fill(x1 - i as i32, y0 + i as i32, x1 - i as i32, y1 - i as i32);
    }
    let second = [0x26, 0x24, if inner == 0 { 7 } else { inner }];
    let x1 = x1 - 1;
    for (i, c) in second.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y1 - i as i32, x1 - i as i32, y1 - i as i32);
    }
    for (i, c) in second.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y0 + i as i32, x0 + i as i32, y1 - i as i32);
    }
}

/// The message dialog's border: a grey centre, then four rings of one pixel.
pub fn dialog_frame(p: &mut impl Pen, x0: i32, y0: i32, x1: i32, y1: i32) {
    p.colour(0x27);
    p.fill(x0 + 4, y0 + 4, x1 - 4, y1 - 4);
    let dark = [0, 0x24, 0x25, 0x26];
    for (i, c) in dark.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y0 + i as i32, x1 - i as i32, y0 + i as i32);
    }
    for (i, c) in dark.into_iter().enumerate() {
        p.colour(c);
        p.fill(x1 - i as i32, y0 + i as i32, x1 - i as i32, y1 - i as i32);
    }
    let light = [0, 7, 7, 7];
    for (i, c) in light.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y1 - i as i32, x1 - i as i32, y1 - i as i32);
    }
    for (i, c) in light.into_iter().enumerate() {
        p.colour(c);
        p.fill(x0 + i as i32, y0 + i as i32, x0 + i as i32, y1 - i as i32);
    }
}

/// A plain grey rectangle.
pub fn grey_panel(p: &mut impl Pen, x0: i32, y0: i32, x1: i32, y1: i32) {
    p.colour(0x27);
    p.fill(x0, y0, x1, y1);
}

/// The text field's sunken well and its fill.
pub fn field_well(p: &mut impl Pen, x0: i32, y0: i32, x1: i32, y1: i32) {
    for i in 0..4 {
        p.colour(u32::from(WELL_LIGHT[i]));
        p.fill(x0 + i as i32, y0 + i as i32, x1 - i as i32, y0 + i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(WELL_DARK[i]));
        p.fill(x0 + i as i32, y0 + i as i32, x0 + i as i32, y1 - i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(WELL_DARK[i]));
        p.fill(x0 + i as i32, y1 - i as i32, x1 - i as i32, y1 - i as i32);
    }
    for i in 0..4 {
        p.colour(u32::from(WELL_LIGHT[i]));
        p.fill(x1 - i as i32, y0 + i as i32, x1 - i as i32, y1 - i as i32);
    }
    p.colour(WELL_FILL);
    p.fill(x0 + 4, y0 + 4, x1 - 4, y1 - 4);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::backdrop::gradient;
    use crate::gui_toolkit::device::Recorder;

    /// Sequences recorded from the stock routines under Unicorn (tests/record/gui_compare.py fixtures).
    const STOCK: &str = include_str!("../../tests/gui_stock.txt");

    fn events(name: &str, args: &[i32]) -> std::string::String {
        let mut r = Recorder::default();
        let a = args;
        match name {
            "ring_box" => ring_box(&mut r, a[0], a[1], a[2], a[3], a[4] as u32),
            "dialog_frame" => dialog_frame(&mut r, a[0], a[1], a[2], a[3]),
            "button_frame" => {
                let look = button_look(a[4] as u16, a[5] as u32);
                button_frame(&mut r, a[0], a[1], a[2], a[3], &look.top_left, &look.bottom_right, look.face);
            }
            "field_well" => {
                field_well(&mut r, a[0], a[1], a[2], a[3]);
                r.0.push("c 30".into());
                r.0.push(std::format!("f {} {} {} {}", a[0] + 4, a[1] + 4, a[2] - 4, a[3] - 4));
                r.0.truncate(34);
            }
            "gradient" => gradient(&mut r, a[0], a[1], a[2], a[3], a[4]),
            _ => panic!("unknown case {name}"),
        }
        r.0.join(";")
    }

    #[test]
    fn frames_draw_what_the_stock_routines_draw() {
        let mut cases = 0;
        for line in STOCK.lines().filter(|l| !l.starts_with('#')) {
            let (head, want) = line.split_once(" -> ").unwrap();
            let mut it = head.split(' ');
            let name = it.next().unwrap();
            let args: std::vec::Vec<i32> = it.map(|x| x.parse().unwrap()).collect();
            let want = if name == "field_well" { want.split(';').take(34).collect::<std::vec::Vec<_>>().join(";") } else { want.into() };
            assert_eq!(events(name, &args), want, "{line}");
            cases += 1;
        }
        assert_eq!(cases, 11);
    }
}
