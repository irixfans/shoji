//! `cargo run -p shojiart --features host --example wordmark OUT.png [SCALE]`: the wordmark on the menu's background.
use shojiart::{Canvas, badge, host::MemCanvas};

fn main() {
    let mut a = std::env::args().skip(1);
    let out = a.next().expect("usage: wordmark OUT.png [SCALE]");
    let scale = a.next().map_or(4, |s| s.parse().expect("SCALE is a number"));
    let mut c = MemCanvas::new(256, 160);
    c.colour(9);
    c.fill(0, 0, 256, 160);
    badge::install_palette(&mut c);
    badge::draw_wordmark(&mut c, 10, 106);
    c.write_png(&mut std::fs::File::create(out).expect("create"), scale).expect("write");
}
