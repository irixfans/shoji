//! `cargo bench -p gl-core`: milliseconds a frame for each scene, the median of several timed runs; `-- --hashes`
//! prints the frame hashes the host tests pin.
mod scenes;

use gl_core::Gl;
use std::time::Instant;

fn main() {
    if std::env::args().any(|a| a == "--hashes") {
        for s in scenes::SCENES {
            let mut g = Gl::new(s.w, s.h, "bench", "bench");
            (s.draw)(&mut g);
            println!("{}: {:#018x}", s.name, scenes::frame_hash(&g));
        }
        let h: Vec<String> = (0..scenes::FUZZ_VARIANTS)
            .map(|v| {
                let mut g = scenes::fuzz(v);
                let (st, e) = (g.take_stats(), g.get_error());
                eprintln!("fuzz {v}: {st:?} error {e:#x}");
                format!("{:#018x}", scenes::frame_hash(&g))
            })
            .collect();
        println!("fuzz: [{}]", h.join(", "));
        return;
    }
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    println!("{:8} {:>10} {:>10} {:>9} {:>9} {:>10}", "scene", "ms/frame", "min", "tris", "frags", "Mfrag/s");
    for s in scenes::SCENES.iter().filter(|s| filter.as_deref().is_none_or(|f| s.name.contains(f))) {
        let mut g = Gl::new(s.w, s.h, "bench", "bench");
        (s.draw)(&mut g);
        g.take_stats();
        (s.draw)(&mut g);
        let st = g.take_stats();
        // frames per timed run: about 100 ms
        let t = Instant::now();
        (s.draw)(&mut g);
        let one = t.elapsed().as_secs_f64().max(1e-6);
        let n = ((0.1 / one) as u32).clamp(1, 2000);
        let mut runs: Vec<f64> = (0..15)
            .map(|_| {
                let t = Instant::now();
                for _ in 0..n {
                    (s.draw)(&mut g);
                }
                t.elapsed().as_secs_f64() * 1000.0 / n as f64
            })
            .collect();
        runs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = runs[runs.len() / 2];
        println!("{:8} {:10.3} {:10.3} {:9} {:9} {:10.1}", s.name, med, runs[0], st.triangles, st.fragments, st.fragments as f64 / med / 1000.0);
    }
}
