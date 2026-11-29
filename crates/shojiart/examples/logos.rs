//! `cargo run -p shojiart --features host --example logos OUT.png [SCALE]`: the cube lockup over the flag lockup on the menu's background.
use shojiart::{Canvas, badge, cube, flag, host::MemCanvas};

fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().expect("usage: logos OUT.png [SCALE]");
    let scale = a.next().map_or(4, |s| s.parse().expect("SCALE is a number"));
    let mut c = MemCanvas::new(320, 300);
    c.colour(9);
    c.fill(0, 0, 320, 300);
    for (i, r, g, b) in badge::PALETTE.into_iter().chain(cube::PALETTE).chain(flag::PALETTE) {
        c.set_palette(i, r, g, b);
    }
    // text_y is the "WELCOME TO" row, 44 above a lockup's top
    let l = badge::place(10, 284, 320, 300, cube::WIDTH).expect("fits");
    badge::draw_lockup(&mut c, &l, cube::draw);
    let l = badge::place(10, 134, 320, 300, flag::WIDTH).expect("fits");
    badge::draw_lockup(&mut c, &l, flag::draw);
    c.write_png(&mut std::fs::File::create(out).expect("create"), scale).expect("write");
}
