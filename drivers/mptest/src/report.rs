//! The report's lines, built in a buffer on the stack (the program has no `.bss`).

pub struct Report {
    pub b: [u8; 1024],
    pub n: usize,
}

impl Report {
    pub fn new() -> Report {
        Report { b: [0; 1024], n: 0 }
    }
    pub fn text(&mut self, s: &[u8]) -> &mut Report {
        for &c in s {
            if let Some(slot) = self.b.get_mut(self.n) {
                *slot = c;
                self.n += 1;
            }
        }
        self
    }
    pub fn hex(&mut self, v: u32) -> &mut Report {
        for i in (0..8).rev() {
            self.text(&[b"0123456789abcdef"[(v >> (4 * i) & 15) as usize]]);
        }
        self
    }
    pub fn dec(&mut self, mut v: u32) -> &mut Report {
        let mut d = [0u8; 10];
        let mut i = d.len();
        loop {
            i -= 1;
            d[i] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.text(d.get(i..).unwrap_or(&[]))
    }
    pub fn line(&mut self) {
        self.text(b"\r\n");
    }
    pub fn bytes(&self) -> &[u8] {
        self.b.get(..self.n).unwrap_or(&[])
    }
}

/// The line for one processor's phase: the thread's affinity call, its work, the processor's share of the window and the interrupt counts of
/// both processors over it.
pub fn phase(r: &mut Report, cpu: u32, affinity_ok: bool, blocks: u32, sum: u32, user_ms: u32, span_ms: u32, share_ok: bool, irq: [u32; 2]) {
    r.text(b"MPTEST: cpu ").dec(cpu).text(if affinity_ok { b" affinity ok" } else { b" affinity failed" });
    r.text(b" blocks ").dec(blocks).text(b" sum ").hex(sum).text(b" user_ms ").dec(user_ms).text(b" span_ms ").dec(span_ms);
    r.text(if share_ok { b" share ok" } else { b" share low" }).text(b" irq ").dec(irq[0]).text(b" ").dec(irq[1]);
    r.line();
}

/// The line for the disk phase: how many reads the thread made and both processors' interrupt counts over them.
pub fn device(r: &mut Report, done: u32, ok: bool, irq: [u32; 2]) {
    r.text(b"MPTEST: disk reads ").dec(done).text(if ok { b" device ok" } else { b" device low" });
    r.text(b" irq ").dec(irq[0]).text(b" ").dec(irq[1]);
    r.line();
}

/// The line for the sum an unpinned thread computes for the same block count: it must equal the pinned thread's.
pub fn reference(r: &mut Report, cpu: u32, sum: u32, expected: u32) {
    r.text(b"MPTEST: cpu ").dec(cpu).text(b" reference sum ").hex(sum).text(if sum == expected { b" same" } else { b" differs" });
    r.line();
}
