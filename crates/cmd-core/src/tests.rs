use crate::*;
use mmio::rec::{Op, Recorder};
use mmio::Io;
use std::boxed::Box;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::vec;
use std::vec::Vec;

const STATUS: u64 = 0x100;
const PORT: u64 = 0x200;
const DEPTH: u32 = 63;

/// A FIFO board on a recorder: drains at a fixed rate on the recorder's virtual clock, overflows when
/// overfilled and can be cut at the start of a chosen bus operation.
struct Board {
    rec: Recorder,
    level: u32,
    ns_per_word: u64,
    last_ns: u64,
    carry_ns: u64,
    overflows: u32,
    stream: Vec<u32>,
    ops_seen: usize,
    cut_at: Option<usize>,
}

struct Cut;

impl Board {
    fn new(ns_per_word: u64) -> Self {
        Board { rec: Recorder::new(), level: 0, ns_per_word, last_ns: 0, carry_ns: 0, overflows: 0, stream: Vec::new(), ops_seen: 0, cut_at: None }
    }

    fn stuck(level: u32) -> Self {
        Board { level, ..Board::new(u64::MAX) }
    }

    fn drain(&mut self) {
        let dt = self.rec.now_ns - self.last_ns;
        self.last_ns = self.rec.now_ns;
        if self.ns_per_word == u64::MAX {
            return;
        }
        let t = dt + self.carry_ns;
        self.level = self.level.saturating_sub((t / self.ns_per_word) as u32);
        self.carry_ns = t % self.ns_per_word;
    }

    fn begin_op(&mut self) {
        if self.cut_at == Some(self.ops_seen) {
            resume_unwind(Box::new(Cut));
        }
        self.ops_seen += 1;
    }
}

impl Io for Board {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.begin_op();
        let v = self.rec.io_read(pa, bytes);
        self.drain();
        assert_eq!(pa, STATUS);
        let _ = v;
        (DEPTH - self.level) as u64
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.begin_op();
        self.rec.io_write(pa, bytes, v);
        self.drain();
        self.level += 1;
        if self.level > DEPTH {
            self.overflows += 1;
            self.level = DEPTH;
        }
        self.stream.push(v as u32);
    }

    fn sync(&mut self) {
        self.begin_op();
        self.rec.sync();
    }
}

impl Stall for Board {
    fn stall_us(&mut self, us: u32) {
        self.rec.stall_us(us);
    }
}

impl Stall for Recorder {
    fn stall_us(&mut self, us: u32) {
        self.now_ns += us as u64 * 1000;
    }
}

struct Status;

impl Flow for Status {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        b.io_read(STATUS, 4) as u32
    }
}

/// A command's first word carries its length in bits 31:24; a zero length starts no command.
struct Top8;

impl Framer for Top8 {
    fn len(&self, first: u32) -> u32 {
        first >> 24
    }
}

fn writer(limit: u32, sync: SyncPolicy) -> Writer<Status, Top8, PassThrough> {
    Writer { flow: Status, framer: Top8, lane: PassThrough, port: PORT, burst_limit: limit, wait: Wait { polls: 50, stall_us: 20 }, bound_us: 0, sync }
}

/// Commands of the given lengths, each word after the first numbered so a lost or moved word shows.
fn commands(lens: &[u32]) -> Vec<u32> {
    let mut v = Vec::new();
    for (i, &n) in lens.iter().enumerate() {
        v.push(n << 24 | i as u32);
        for j in 1..n {
            v.push(0x1000_0000 | (i as u32) << 8 | j);
        }
    }
    v
}

const LENS: [u32; 24] = [1, 13, 2, 7, 1, 1, 13, 5, 3, 13, 2, 2, 9, 1, 13, 4, 6, 1, 13, 13, 8, 2, 11, 1];

fn is_status_read(o: &Op) -> bool {
    matches!(o, Op::IoRead { pa: STATUS, .. })
}

/// The status flow that remembers what it returned.
struct Spy(Vec<u32>);

impl Flow for Spy {
    fn free<B: Io>(&mut self, b: &mut B) -> u32 {
        let f = Status.free(b);
        self.0.push(f);
        f
    }
}

#[test]
fn never_exceeds_the_flow_count() {
    let words = commands(&LENS);
    for ns_per_word in [500, 2_000, 50_000] {
        let mut b = Board::new(ns_per_word);
        let mut a = Accounting::new();
        let mut w = Writer { flow: Spy(Vec::new()), framer: Top8, lane: PassThrough, port: PORT, burst_limit: 1024, wait: Wait { polls: 50, stall_us: 20 }, bound_us: 0, sync: SyncPolicy::PerBurst };
        w.send(&mut b, &mut a, &words).unwrap();
        assert_eq!(b.overflows, 0);
        assert_eq!(b.stream, words);
        assert_eq!((a.sent, a.owed, a.burst_open, a.dead), (words.len() as u64, 0, 0, 0));
        // Each burst follows the last status read that had room for its first command.
        let mut frees = w.flow.0.iter();
        let mut free = 0;
        let mut burst = 0;
        for o in &b.rec.ops {
            match *o {
                Op::IoRead { .. } => {
                    free = *frees.next().unwrap();
                    burst = 0;
                }
                Op::IoWrite { .. } => {
                    burst += 1;
                    assert!(burst <= free, "burst of {burst} after a free count of {free}");
                }
                _ => {}
            }
        }
    }
}

#[test]
fn the_board_overflows_without_polling() {
    let words = commands(&LENS);
    let mut b = Board::new(2_000);
    for &w in &words {
        b.io_write(PORT, 4, w as u64);
    }
    assert!(b.overflows > 0);
}

#[test]
fn never_splits_a_command() {
    let words = commands(&LENS);
    for limit in [13, 14, 20, 63, 1024] {
        let mut b = Board::new(30_000);
        let mut a = Accounting::new();
        writer(limit, SyncPolicy::PerBurst).send(&mut b, &mut a, &words).unwrap();
        assert_eq!(b.overflows, 0);
        let mut groups: Vec<Vec<u32>> = vec![vec![]];
        for o in &b.rec.ops {
            if is_status_read(o) {
                groups.push(vec![]);
            } else if let Op::IoWrite { v, .. } = *o {
                groups.last_mut().unwrap().push(v as u32);
            }
        }
        for g in groups {
            assert!(g.len() as u32 <= limit.min(DEPTH));
            let mut at = 0;
            while at < g.len() {
                at += Top8.len(g[at]) as usize;
            }
            assert_eq!(at, g.len(), "a burst ended inside a command (limit {limit})");
        }
    }
}

#[test]
fn gives_up_in_bounded_time() {
    let words = commands(&[3]);
    let mut b = Board::stuck(DEPTH);
    let mut a = Accounting::new();
    let mut w = writer(1024, SyncPolicy::PerBurst);
    assert_eq!(w.send(&mut b, &mut a, &words), Err(Error::Timeout));
    assert!(a.is_dead());
    let polls = b.rec.ops.iter().filter(|o| is_status_read(o)).count() as u32;
    assert_eq!(polls, w.wait.polls);
    assert_eq!(b.rec.io_writes().len(), 0);
    let ns = (w.wait.polls as u64 - 1) * w.wait.stall_us as u64 * 1000 + w.wait.polls as u64 * b.rec.step_ns;
    assert_eq!(b.rec.now_ns, ns);

    let before = b.rec.ops.len();
    assert_eq!(w.send(&mut b, &mut a, &words), Err(Error::Dead));
    assert_eq!(w.pad(&mut b, &mut a), Err(Error::Dead));
    assert_eq!(b.rec.ops.len(), before);
}

#[test]
fn a_long_wait_counts_its_stalls_when_the_caller_has_no_clock() {
    let mut b = Board::stuck(DEPTH);
    let mut w = writer(1024, SyncPolicy::PerBurst);
    w.bound_us = 10_000;
    assert_eq!(w.send(&mut b, &mut Accounting::new(), &commands(&[3])), Err(Error::Timeout));
    // 50 polls, then one every 20 us stall until 10 ms of stalls have passed, then a last one
    let polls = b.rec.ops.iter().filter(|o| is_status_read(o)).count() as u32;
    assert_eq!(polls, 50 + 10_000 / 20 + 1);
}

/// A clock that is at 0 when the long wait starts and far past any bound at its next look, as a descheduled host's is.
struct Jump {
    reads: u32,
    looks: u32,
}

impl Stall for Jump {
    fn stall_us(&mut self, _us: u32) {}
    fn now_us(&mut self) -> Option<u64> {
        self.looks += 1;
        Some(if self.looks == 1 { 0 } else { 1_000_000_000 })
    }
}

#[test]
fn a_long_wait_whose_clock_jumps_past_the_bound_still_takes_room_that_came() {
    let mut b = Jump { reads: 0, looks: 0 };
    let wait = Wait { polls: 2, stall_us: 1 };
    // room appears on the fourth read: two short polls, one in the long phase, and the last one after the bound
    let got = wait.run_for(&mut b, 100, |b| {
        b.reads += 1;
        (b.reads == 4).then_some(b.reads)
    });
    assert_eq!(got, Ok(4));
}

#[test]
fn times_out_mid_run_and_keeps_the_accounting() {
    // The board takes the first 63 words and then stops: the first poll that has no room times out.
    let words = commands(&[13, 13, 13, 13, 13, 13]);
    let mut b = Board::stuck(0);
    let mut a = Accounting::new();
    assert_eq!(writer(1024, SyncPolicy::PerBurst).send(&mut b, &mut a, &words), Err(Error::Timeout));
    assert_eq!(b.overflows, 0);
    assert_eq!(a.sent, 52);
    assert_eq!((a.owed, a.burst_open, a.dead), (0, 0, 1));
}

#[test]
fn a_run_that_is_not_closed_touches_nothing() {
    let mut b = Board::new(1_000);
    let mut a = Accounting::new();
    let mut w = writer(8, SyncPolicy::PerBurst);
    let mut words = commands(&[2, 3]);
    words.pop();
    assert_eq!(w.send(&mut b, &mut a, &words), Err(Error::Truncated(2)));
    assert_eq!(w.send(&mut b, &mut a, &[0, 1]), Err(Error::BadCommand(0)));
    assert_eq!(w.send(&mut b, &mut a, &commands(&[9])), Err(Error::TooLong(0)));
    assert!(b.rec.ops.is_empty());
    assert_eq!(a, Accounting::new());
}

#[test]
fn refuses_a_run_while_a_command_is_open() {
    let mut b = Board::new(1_000);
    let mut a = Accounting { owed: 2, ..Accounting::new() };
    assert_eq!(writer(8, SyncPolicy::PerBurst).send(&mut b, &mut a, &commands(&[1])), Err(Error::Open));
    assert!(b.rec.ops.is_empty());
}

/// What the accounting must say after `stored` words of `words` reached the board.
fn expected(words: &[u32], stored: usize) -> (u32, u32) {
    let mut at = 0;
    let mut first = 0;
    while at < words.len() {
        let n = Top8.len(words[at]) as usize;
        if stored <= at {
            break;
        }
        first = words[at];
        if stored < at + n {
            return (first, (at + n - stored) as u32);
        }
        at += n;
    }
    (first, 0)
}

#[test]
fn accounting_is_exact_at_every_cut() {
    let words = commands(&LENS);
    for sync in [SyncPolicy::PerBurst, SyncPolicy::PerWord] {
        for limit in [13, 20, 1024] {
            let total = {
                let mut b = Board::new(25_000);
                writer(limit, sync).send(&mut b, &mut Accounting::new(), &words).unwrap();
                b.ops_seen
            };
            for k in 0..total {
                let mut b = Board::new(25_000);
                b.cut_at = Some(k);
                let mut a = Accounting::new();
                let mut w = writer(limit, sync);
                let r = catch_unwind(AssertUnwindSafe(|| w.send(&mut b, &mut a, &words)));
                assert!(r.is_err(), "cut {k} did not cut");
                let (first, owed) = expected(&words, b.stream.len());
                assert_eq!(a.sent, b.stream.len() as u64, "sent at cut {k}");
                assert_eq!((a.first, a.owed), (first, owed), "open command at cut {k}");
                if sync == SyncPolicy::PerBurst {
                    let last = b.rec.ops.last();
                    let open = matches!(last, Some(Op::IoWrite { .. }));
                    assert_eq!(a.burst_open == 1, open, "burst at cut {k}");
                }

                // Padding what is owed ends the stream on a command boundary and no later.
                b.cut_at = None;
                w.pad(&mut b, &mut a).unwrap();
                assert_eq!(b.overflows, 0);
                assert_eq!((a.owed, a.burst_open), (0, 0));
                let mut at = 0;
                while at < b.stream.len() {
                    at += Top8.len(b.stream[at]) as usize;
                }
                assert_eq!(at, b.stream.len(), "padded stream at cut {k}");
                assert_eq!(b.stream.len(), b.stream.len().min(words.len()));
                let n = b.stream.len() - owed as usize;
                assert_eq!(b.stream[..n], words[..n]);
                assert!(b.stream[n..].iter().all(|&w| w == 0));
            }
        }
    }
}

#[test]
fn pad_of_a_closed_command_does_nothing() {
    let mut b = Board::new(1_000);
    let mut a = Accounting::new();
    writer(8, SyncPolicy::PerBurst).pad(&mut b, &mut a).unwrap();
    assert!(b.rec.ops.is_empty());
}

#[test]
fn a_cut_command_stores_its_first_words_and_stays_open() {
    let mut b = Board::new(1_000);
    let mut a = Accounting::new();
    let mut w = writer(8, SyncPolicy::PerBurst);
    w.send_cut(&mut b, &mut a, &commands(&[5])[..2]).unwrap();
    assert_eq!(b.stream, commands(&[5])[..2]);
    assert_eq!((a.owed, a.first, a.burst_open), (3, 5 << 24, 0));
    assert_eq!(w.send(&mut b, &mut a, &commands(&[1])), Err(Error::Open));
    // a whole command, or no word at all, is not a cut
    assert_eq!(w.send_cut(&mut b, &mut Accounting::new(), &commands(&[2])), Err(Error::BadCommand(0)));
    assert_eq!(w.send_cut(&mut b, &mut Accounting::new(), &[]), Err(Error::Truncated(0)));
}

#[test]
fn sync_policy_counts() {
    let words = commands(&LENS);
    let syncs = |b: &Board| b.rec.ops.iter().filter(|o| matches!(o, Op::Sync)).count();
    let mut b = Board::new(25_000);
    writer(1024, SyncPolicy::PerWord).send(&mut b, &mut Accounting::new(), &words).unwrap();
    assert_eq!(syncs(&b), words.len());
    let mut b = Board::new(25_000);
    writer(1024, SyncPolicy::PerBurst).send(&mut b, &mut Accounting::new(), &words).unwrap();
    let mut bursts = 0;
    let mut prev_write = false;
    for o in &b.rec.ops {
        let w = matches!(o, Op::IoWrite { .. });
        bursts += (w && !prev_write) as usize;
        prev_write = w;
    }
    assert_eq!(syncs(&b), bursts);
}

#[test]
fn lane_rule_picks_the_address() {
    let mut b = Board::new(1_000);
    let mut a = Accounting::new();
    let mut w = Writer { flow: Status, framer: Top8, lane: AddrXor4, port: PORT, burst_limit: 8, wait: Wait { polls: 4, stall_us: 1 }, bound_us: 0, sync: SyncPolicy::PerBurst };
    w.send(&mut b, &mut a, &commands(&[1])).unwrap();
    assert_eq!(b.rec.io_writes(), vec![(PORT ^ 4, 4, 0x0100_0000)]);
}

#[test]
fn wait_reg_returns_the_value_that_matched() {
    let mut r = Recorder::new();
    r.queue(STATUS, 0);
    r.queue(STATUS, 0);
    r.queue(STATUS, 0x8001);
    let wait = Wait { polls: 5, stall_us: 10 };
    assert_eq!(wait_reg(&mut r, STATUS, 4, 0x8000, 0x8000, wait), Ok(0x8001));
    assert_eq!(r.io_reads().len(), 3);
    assert_eq!(r.now_ns, 2 * 10_000 + 3 * r.step_ns);
}

#[test]
fn wait_reg_gives_up_after_exactly_the_polls() {
    let mut r = Recorder::new();
    let wait = Wait { polls: 5, stall_us: 10 };
    assert_eq!(wait_reg(&mut r, STATUS, 4, 1, 1, wait), Err(Timeout));
    assert_eq!(r.io_reads().len(), 5);
    assert_eq!(r.now_ns, 4 * 10_000 + 5 * r.step_ns);
    let none = Wait { polls: 0, stall_us: 10 };
    assert_eq!(wait_reg(&mut r, STATUS, 4, 1, 1, none), Err(Timeout));
    assert_eq!(r.io_reads().len(), 5);
}
