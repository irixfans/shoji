//! The way back to IRIX from NT, the HAL's part (every IP35 board whose stage built the service): which processors to stop and the register steps either
//! side of the stage's flash rewrite. The rewrite runs from the stage's layer, which sits in firmware-permanent memory.
use crate::cache::Geometry;
use crate::platform::Platform;
use crate::{bootvars, clock, reset};
use arcfw::env::Env;
use bedrock::pi;
use core::sync::atomic::{AtomicU32, Ordering};
use mmio::Backend;

/// A processor interface's CPU enable for slot A (slot B eight bytes on); clearing it halts that processor (software
/// expectation, the stock PROM does it to a failed partner; QEMU leaves the line unconnected).
const CPU_ENABLE_A: u64 = 0x50;
/// The Network Interface's reset enable, which the stock PROM's and IRIX's restart store before the port reset.
const NI_RESET_ENABLE: u64 = bedrock::NI + 0x10;
const RESET_ENABLE: u64 = 1;

/// The stage's service runs only on NT processor 0 (the Bedrock's PI_CPU_NUM 0). `plan` says what the caller of
/// `HalReturnToFirmware` does about the other processors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Only processor 0 runs: nothing to stop.
    Alone,
    /// Processor 0 stops the other started processors, then runs the service itself.
    StopOthers,
    /// Any other processor hands the rest to processor 0's interprocessor interrupt and spins.
    HandOver,
}

/// `started` has bit n set for each NT processor n above 0 that the HAL has started (a caller that is not 0 was started).
pub fn plan(me: u8, started: u8) -> Plan {
    match (me, started) {
        (0, 0) => Plan::Alone,
        (0, _) => Plan::StopOthers,
        _ => Plan::HandOver,
    }
}

/// What the caller does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The other processor is stopped or absent: run the service here.
    RunHere,
    /// Processor 0 took the rest over: spin, it resets the node.
    Spin,
    Refuse(&'static str),
}

pub const OTHER_STUCK: &str = "the other processor did not stop";
pub const BOOT_STUCK: &str = "the boot processor did not take over";

const IDLE: u32 = 0;
const ASKED: u32 = 1;
const TAKEN: u32 = 2;

/// What the processors share: bit n of `stop` asks NT processor n to stop, `stopped` is its answer. `handover` is settled
/// by compare-exchange, so a timeout and a late take cannot both win; `from` is the processor that asked.
pub struct Switch {
    stop: AtomicU32,
    stopped: AtomicU32,
    handover: AtomicU32,
    from: AtomicU32,
}

pub static SWITCH: Switch = Switch::new();

impl Switch {
    pub const fn new() -> Switch {
        Switch { stop: AtomicU32::new(0), stopped: AtomicU32::new(0), handover: AtomicU32::new(IDLE), from: AtomicU32::new(0) }
    }

    /// Asks NT processor `cpu` to stop; the caller then raises an interprocessor interrupt for it.
    pub fn request_stop(&self, cpu: u8) {
        self.stop.fetch_or(1 << cpu, Ordering::SeqCst);
    }

    pub fn stopped(&self, cpu: u8) -> bool {
        self.stopped.load(Ordering::SeqCst) >> cpu & 1 != 0
    }

    /// Called with each interprocessor interrupt: if `cpu` was asked to stop, it says so and the caller must spin.
    pub fn answer_stop(&self, cpu: u8) -> bool {
        let asked = self.stop.load(Ordering::SeqCst) >> cpu & 1 != 0;
        if asked {
            self.stopped.fetch_or(1 << cpu, Ordering::SeqCst);
        }
        asked
    }

    /// The NT processor that handed over, which spins in its own call and needs no stop request.
    pub fn handed_over_by(&self) -> u8 {
        self.from.load(Ordering::SeqCst) as u8
    }

    /// Processor 0 in its interprocessor interrupt: whether it is to run the rest of the return.
    pub fn take_handover(&self) -> bool {
        self.handover.compare_exchange(ASKED, TAKEN, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// Processor 1 after the wait ran out: true if the request is withdrawn, false if processor 0 had already taken it.
    fn withdraw_handover(&self) -> bool {
        self.handover.compare_exchange(ASKED, IDLE, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }
}

impl Default for Switch {
    fn default() -> Self {
        Self::new()
    }
}

/// Called with each interprocessor interrupt a processor takes: if it was asked to stop it says so and never returns.
pub fn stop_if_asked(cpu: u8) {
    if SWITCH.answer_stop(cpu) {
        loop {
            core::hint::spin_loop();
        }
    }
}

/// Called from each processor's interprocessor interrupt: whether this is processor 0 and another handed the return over.
pub fn take_handover(cpu: u8) -> bool {
    cpu == 0 && SWITCH.take_handover()
}

/// RT counter ticks (1.25 MHz) the other processor gets to answer: one second.
pub const STOP_WAIT: u64 = 1_250_000;

/// Polls `done` for up to `limit` RT ticks; whether it came true.
pub fn wait_for<B: Backend>(b: &mut B, limit: u64, mut done: impl FnMut() -> bool) -> bool {
    let t0 = clock::rt_count(b);
    while !done() {
        if clock::rt_count(b).wrapping_sub(t0) > limit {
            return false;
        }
    }
    true
}

/// Asks each NT processor in `mask` (bit n for processor n) to stop and waits, within `STOP_WAIT`, for all of them to say so.
/// `ipi(n)` raises processor n's interprocessor interrupt.
pub fn stop_others<B: Backend>(b: &mut B, sw: &Switch, mask: u8, mut ipi: impl FnMut(u8)) -> bool {
    for n in (0..8u8).filter(|&n| mask >> n & 1 != 0) {
        sw.request_stop(n);
        ipi(n);
    }
    wait_for(b, STOP_WAIT, || (0..8u8).filter(|&n| mask >> n & 1 != 0).all(|n| sw.stopped(n)))
}

/// Processor 0 after a handover: stops every started processor but itself and the one that handed over.
pub fn stop_rest<B: Backend>(b: &mut B, sw: &Switch, started: u8, ipi: impl FnMut(u8)) -> bool {
    stop_others(b, sw, started & !1 & !(1 << sw.handed_over_by()), ipi)
}

/// Run at HIGH level by NT processor `me`: stops the other started processors from processor 0, or hands the rest from
/// any other processor to processor 0. `started` is as for `plan`; `ipi(n)` raises NT processor n's interprocessor interrupt.
pub fn begin<B: Backend>(b: &mut B, sw: &Switch, me: u8, started: u8, mut ipi: impl FnMut(u8)) -> Step {
    match plan(me, started) {
        Plan::Alone => Step::RunHere,
        Plan::StopOthers => {
            if stop_others(b, sw, started, ipi) { Step::RunHere } else { Step::Refuse(OTHER_STUCK) }
        }
        Plan::HandOver => {
            sw.from.store(me as u32, Ordering::SeqCst);
            sw.handover.store(ASKED, Ordering::SeqCst);
            ipi(0);
            let taken = wait_for(b, STOP_WAIT, || sw.handover.load(Ordering::SeqCst) == TAKEN);
            if taken || !sw.withdraw_handover() { Step::Spin } else { Step::Refuse(BOOT_STUCK) }
        }
    }
}

/// A refusal: says why and puts OSMODE back to nt so the next restart is NT's own.
pub fn refuse(page: &mut [u8], env: &mut Env, mut say: impl FnMut(&str), why: &str) {
    say("HAL: return to IRIX refused: ");
    say(why);
    say("\n");
    bootvars::set(page, env, b"OSMODE", b"nt");
}

fn slot_reg(nasid: u8, position: u8, reg: u64) -> u64 {
    bedrock::named(nasid, position >> 1, reg + 8 * u64::from(position & 1))
}

/// The positions (bit n for position n) other than `me` that have a processor fitted.
pub fn others<B: Backend>(b: &mut B, nasid: u8, me: u8) -> u8 {
    (0..4u8)
        .filter(|&n| n != me && bedrock::bedrock64(b, slot_reg(nasid, n, pi::CPU_PRESENT_A)) & 1 != 0)
        .fold(0, |m, n| m | 1 << n)
}

/// Clears the enable of each position in `mask` and reads it back. If one stays set, every one cleared is set again and the
/// position that stayed is the error.
pub fn park<B: Backend>(b: &mut B, nasid: u8, mask: u8) -> Result<(), u8> {
    for n in (0..4u8).filter(|&n| mask >> n & 1 != 0) {
        bedrock::set_bedrock64(b, slot_reg(nasid, n, CPU_ENABLE_A), 0);
        if bedrock::bedrock64(b, slot_reg(nasid, n, CPU_ENABLE_A)) & 1 != 0 {
            unpark(b, nasid, mask);
            return Err(n);
        }
    }
    Ok(())
}

/// Whether a cleared enable survives the node reset is unknown, so none is left clear.
pub fn unpark<B: Backend>(b: &mut B, nasid: u8, mask: u8) {
    for n in (0..4u8).filter(|&n| mask >> n & 1 != 0) {
        bedrock::set_bedrock64(b, slot_reg(nasid, n, CPU_ENABLE_A), 1);
    }
}

/// The service's first argument: the way back to IRIX, or one variable for the stage's flash log (`devarc/src/ip35_irix.rs`).
pub const SERVICE_SWITCH: u32 = 0;
pub const SERVICE_LOG: u32 = 1;

/// The stage's service, if it built one: the block's entry word, which is zero when the stage has no way back. The flash
/// layout is the family's one 6.210 image, so no board is excluded here; a part or stock copy the service does not
/// recognise is refused by the service itself, before it erases anything.
pub fn service_entry(words: Option<bootvars::StageWords>) -> Option<u32> {
    words.map(|w| w.irix_entry).filter(|&e| e != 0)
}

/// Every head back to big-endian system mode, which the stage cleared for NT; the stock PROM's I/O discovery stops on a
/// head that is not. An XBridge board has two heads at two widgets; a PIC board has two heads on each PIC (the second PIC's
/// are buses 2 and 3). The HAL's console is gone after this.
pub fn restore_heads<B: Backend>(b: &mut B, p: &Platform) {
    if p.board.is_pic() {
        // the sense of Control bit 9 is inferred (the PROM sets it, the SN2 PROM clears it), as `pic::Head::bring_up` assumes
        // the second PIC too: the stock PROM attaches every crossbar port alike (inferred, chips 09a0bfb1; run by `tezro-return`)
        for head in (0..p.buses()).filter_map(|bus| p.pics().head(bus)) {
            let control = head.read(b, pic::CONTROL);
            head.write(b, pic::CONTROL, control | pic::CONTROL_SYS_END);
        }
        return;
    }
    for widget in [p.bridge_widget, p.io_widget] {
        let control = bridge::bridge32(b, widget, bridge::CONTROL);
        bridge::set_bridge32(b, widget, bridge::CONTROL, control | bridge::CONTROL_SYS_END);
    }
}

/// The stage's reset into the stock PROM: the reset enable, then the local reset after the cache write-back.
pub fn reset_into_prom<B: Backend>(b: &mut B, g: &Geometry) {
    bedrock::set_bedrock64(b, NI_RESET_ENABLE, RESET_ENABLE);
    reset::local_reset(b, g);
}

/// Why the stage's service refused, by its status code (devarc `ip35_irix.rs` keeps the same list).
pub fn refusal(code: u32) -> &'static str {
    match code {
        1 => "the flash did not answer as it should",
        2 => "the flash is not the part the stock PROM accepts",
        3 => "sector 0 or the payload is not the stock image",
        4 => "the mode word already says big-endian",
        5 => "the dual-order block is not in sector 0",
        6 => "the stub in the flash is not the shim's",
        7 => "no valid stock copy of sector 0 in the flash tail",
        _ => "refused",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::{Op, Recorder};
    use std::string::String;
    use std::vec;

    fn present(r: &mut Recorder, n: u8) {
        r.regs.insert(slot_reg(0, n, pi::CPU_PRESENT_A), 1u64.swap_bytes());
    }

    #[test]
    fn the_other_processors_are_the_fitted_positions_but_this_one() {
        let mut r = Recorder::new();
        (0..3).for_each(|n| present(&mut r, n));
        assert_eq!(others(&mut r, 0, 0), 0b0110);
        assert_eq!(others(&mut r, 0, 2), 0b0011);
    }

    #[test]
    fn parking_clears_each_enable_through_the_node_named_window_and_reads_it_back() {
        let mut r = Recorder::new();
        assert_eq!(park(&mut r, 0, 0b0110), Ok(()));
        let at = |n: u8| slot_reg(0, n, CPU_ENABLE_A);
        assert_eq!(r.io_writes(), [(at(1), 8, 0), (at(2), 8, 0)]);
        assert_eq!(r.io_reads(), [(at(1), 8), (at(2), 8)]);
        assert_eq!(at(2), bedrock::named(0, 1, CPU_ENABLE_A), "position 2 is interface 1, slot A");
        assert_eq!(at(1), bedrock::named(0, 0, CPU_ENABLE_A + 8), "position 1 is interface 0, slot B");
    }

    #[test]
    fn a_processor_that_will_not_park_puts_back_every_enable_it_cleared() {
        let mut r = Recorder::new();
        // position 2's enable reads back set whatever is written
        r.masked.insert(slot_reg(0, 2, CPU_ENABLE_A), (0, 1u64.swap_bytes()));
        assert_eq!(park(&mut r, 0, 0b0110), Err(2));
        let ones = r.io_writes().iter().filter(|w| w.2 == 1u64.swap_bytes()).map(|w| w.0).collect::<std::vec::Vec<_>>();
        assert_eq!(ones, [slot_reg(0, 1, CPU_ENABLE_A), slot_reg(0, 2, CPU_ENABLE_A)]);
    }

    #[test]
    fn the_reset_enables_the_reset_before_the_port_reset_and_after_the_cache_write_back() {
        let mut r = Recorder::new();
        reset_into_prom(&mut r, &Geometry::r10000(0));
        let writes = r.io_writes();
        assert_eq!(writes, [(0x0168_0010, 8, 1u64.swap_bytes()), (0x0168_0008, 8, 4u64.swap_bytes())]);
        let first = r.ops.iter().position(|o| matches!(o, Op::IoWrite { .. })).unwrap();
        assert!(r.ops[..first].iter().all(|o| !matches!(o, Op::IoWrite { .. })) && r.ops.iter().any(|o| matches!(o, Op::Cache { .. })));
    }

    #[test]
    fn both_heads_go_back_to_big_endian_system_mode_and_nothing_else_changes() {
        let mut r = Recorder::new();
        let p = Platform::ORIGIN300;
        for w in [p.bridge_widget, p.io_widget] {
            bridge::set_bridge32(&mut r, w, bridge::CONTROL, 0x0000_0040);
        }
        r.ops.clear();
        restore_heads(&mut r, &p);
        for w in [p.bridge_widget, p.io_widget] {
            assert_eq!(bridge::bridge32(&mut r, w, bridge::CONTROL), 0x0000_0240);
        }
    }

    fn pic_platform(words: &[u32]) -> Platform {
        Platform::parse(words).unwrap()
    }

    #[test]
    fn a_pic_boards_two_heads_go_back_to_big_endian_mode_and_nothing_else_changes() {
        let mut r = Recorder::new();
        let p = pic_platform(&[5, 6, 15, 0xa, 0, 1, 0, 1, 0x0c, 0x06]);
        let heads = [pic::Head::new(15, 0), pic::Head::new(15, 1)];
        for h in heads {
            h.write(&mut r, pic::CONTROL, 0x0000_0040);
        }
        r.ops.clear();
        restore_heads(&mut r, &p);
        for h in heads {
            assert_eq!(h.read(&mut r, pic::CONTROL), 0x0000_0240);
        }
        assert!(r.io_writes().iter().all(|w| w.0 >= bedrock::widget_base(15)), "no write outside the PIC's two heads");
    }

    #[test]
    fn a_tezros_second_pic_goes_back_too_and_no_xbridge_widget_is_touched() {
        let mut r = Recorder::new();
        let p = pic_platform(&[6, 6, 15, 0xa, 0, 2, 0, 1, 0x1a, 0, 11, 0x06, 0x02]);
        let heads = [(15, 0), (15, 1), (11, 0), (11, 1)].map(|(w, h)| pic::Head::new(w, h));
        for h in heads {
            h.write(&mut r, pic::CONTROL, 0x0000_0040);
        }
        r.ops.clear();
        restore_heads(&mut r, &p);
        for h in heads {
            assert_eq!(h.read(&mut r, pic::CONTROL), 0x0000_0240, "widget {} head {}", h.widget, h.head);
        }
        assert_eq!(r.io_writes().len(), 4, "one Control write a head");
    }

    #[test]
    fn a_pic_boards_restore_keeps_the_control_bits_it_does_not_own() {
        let mut r = Recorder::new();
        let p = pic_platform(&[5, 6, 15, 0xb, 0, 1, 0, 1, 0x0c, 0x06]);
        let h = pic::Head::new(15, 1);
        h.write(&mut r, pic::CONTROL, 0x0001_0000_0000_0000 | 0x0040_0000 | 0x30);
        restore_heads(&mut r, &p);
        assert_eq!(h.read(&mut r, pic::CONTROL), 0x0001_0000_0040_0230);
    }

    #[test]
    fn the_stages_service_is_taken_on_every_board_that_has_one() {
        use crate::bootvars::StageWords;
        let w = |e| Some(StageWords { page: (0x3000, 0x1000), irix_entry: e });
        assert_eq!(service_entry(w(0xa045_0100)), Some(0xa045_0100));
        assert_eq!(service_entry(w(0)), None, "a stage built without the way back");
        assert_eq!(service_entry(None), None, "no stage words at all");
    }

    /// A recorder whose RT counter advances 1 ms a read, so a one-second wait ends in about a thousand reads.
    fn slow_clock() -> Recorder {
        let mut r = bedrock::recorder_with_clock(90_000_000);
        r.step_ns = 1_000_000;
        r
    }

    #[test]
    fn who_stops_and_who_runs_follows_the_caller_and_the_started_processors() {
        assert_eq!(plan(0, 0), Plan::Alone, "a one-processor build never started another");
        assert_eq!(plan(0, 0b10), Plan::StopOthers);
        assert_eq!(plan(1, 0b10), Plan::HandOver);
    }

    #[test]
    fn processor_zero_stops_processor_one_and_runs_the_service_itself() {
        let (mut r, sw, mut sent) = (slow_clock(), Switch::new(), vec![]);
        let step = begin(&mut r, &sw, 0, 0b10, |n| {
            sent.push(n);
            assert!(sw.answer_stop(n), "processor {n} was asked");
        });
        assert_eq!((step, sent), (Step::RunHere, vec![1]));
        assert!(sw.stopped(1) && !sw.stopped(0) && !sw.take_handover());
    }

    #[test]
    fn processor_one_hands_over_and_processor_zero_takes_it() {
        let (mut r, sw, mut sent) = (slow_clock(), Switch::new(), vec![]);
        let step = begin(&mut r, &sw, 1, 0b10, |n| {
            sent.push(n);
            assert!(sw.take_handover(), "processor 0's interrupt takes it");
        });
        assert_eq!((step, sent), (Step::Spin, vec![0]));
        assert!(!sw.stopped(0) && !sw.stopped(1), "nobody is asked to stop: processor 1 spins in its own call");
        assert!(!sw.take_handover(), "taken once");
    }

    #[test]
    fn a_one_processor_build_sends_no_interrupt() {
        let (mut r, sw) = (slow_clock(), Switch::new());
        assert_eq!(begin(&mut r, &sw, 0, 0, |_| panic!("no one to interrupt")), Step::RunHere);
    }

    #[test]
    fn a_processor_that_never_answers_gives_a_refusal_after_the_bounded_wait() {
        let (mut r, sw) = (slow_clock(), Switch::new());
        assert_eq!(begin(&mut r, &sw, 0, 0b10, |_| {}), Step::Refuse(OTHER_STUCK));
        let waited = clock::rt_count(&mut r);
        assert!((STOP_WAIT..STOP_WAIT + 5_000).contains(&waited), "waited {waited} RT ticks");
    }

    #[test]
    fn a_handover_nobody_takes_is_withdrawn_so_processor_zero_cannot_take_it_later() {
        let (mut r, sw) = (slow_clock(), Switch::new());
        assert_eq!(begin(&mut r, &sw, 1, 0b10, |_| {}), Step::Refuse(BOOT_STUCK));
        assert!(!sw.take_handover(), "the late interrupt finds nothing to run");
    }

    #[test]
    fn a_take_that_lands_as_the_wait_ends_is_not_withdrawn() {
        let sw = Switch::new();
        sw.handover.store(ASKED, Ordering::SeqCst);
        assert!(sw.take_handover());
        assert!(!sw.withdraw_handover(), "processor 1 must then spin, not restart under the rewrite");
    }

    #[test]
    fn a_refusal_puts_osmode_back_to_nt_and_says_why() {
        let mut page = vec![0u8; 0x1000];
        let mut env = Env::new();
        bootvars::set(&mut page, &mut env, b"OSMODE", b"irix");
        assert!(bootvars::wants_irix(&mut page, &mut env));
        let (mut r, sw, mut said) = (slow_clock(), Switch::new(), String::new());
        let Step::Refuse(why) = begin(&mut r, &sw, 0, 0b10, |_| {}) else { panic!("the other processor never answers") };
        refuse(&mut page, &mut env, |t| said.push_str(t), why);
        assert!(!bootvars::wants_irix(&mut page, &mut env));
        assert_eq!(said, "HAL: return to IRIX refused: the other processor did not stop\n");
    }

    #[test]
    fn every_refusal_the_stage_reports_has_words() {
        assert!((1..8).all(|c| refusal(c) != "refused") && refusal(99) == "refused");
    }

    #[test]
    fn processor_zero_stops_all_three_others_and_waits_for_each() {
        let (mut r, sw, mut sent) = (slow_clock(), Switch::new(), vec![]);
        let step = begin(&mut r, &sw, 0, 0b1110, |n| {
            sent.push(n);
            assert!(sw.answer_stop(n));
        });
        assert_eq!((step, sent), (Step::RunHere, vec![1, 2, 3]));
        assert!((1..4).all(|n| sw.stopped(n)) && !sw.stopped(0));
    }

    #[test]
    fn one_silent_processor_of_four_refuses_the_return() {
        let (mut r, sw) = (slow_clock(), Switch::new());
        let step = begin(&mut r, &sw, 0, 0b1110, |n| {
            if n != 2 {
                sw.answer_stop(n);
            }
        });
        assert_eq!(step, Step::Refuse(OTHER_STUCK));
        assert!(sw.stopped(1) && !sw.stopped(2) && sw.stopped(3));
    }

    #[test]
    fn a_processor_that_is_not_asked_does_not_stop() {
        let sw = Switch::new();
        sw.request_stop(2);
        assert!(!sw.answer_stop(1) && !sw.answer_stop(3) && !sw.answer_stop(0));
        assert!(sw.answer_stop(2) && sw.stopped(2) && !sw.stopped(1));
    }

    #[test]
    fn a_processor_above_one_hands_over_and_processor_zero_stops_the_rest() {
        let (mut r, sw, mut sent) = (slow_clock(), Switch::new(), vec![]);
        let step = begin(&mut r, &sw, 3, 0b1110, |n| {
            sent.push(n);
            assert!(sw.take_handover());
        });
        assert_eq!((step, sent), (Step::Spin, vec![0]));
        assert_eq!(sw.handed_over_by(), 3);
        let mut sent = vec![];
        let stopped = stop_rest(&mut r, &sw, 0b1110, |n| {
            sent.push(n);
            assert!(sw.answer_stop(n));
        });
        assert!(stopped);
        assert_eq!(sent, vec![1, 2], "not itself, and not the processor that is spinning in its own call");
    }

    #[test]
    fn only_processor_zero_takes_a_handover() {
        SWITCH.handover.store(ASKED, Ordering::SeqCst);
        assert!(!take_handover(2) && !take_handover(1), "another processor's interrupt must not steal it");
        assert!(take_handover(0));
        assert!(!take_handover(0));
    }

    #[test]
    fn with_two_processors_the_handover_leaves_nothing_to_stop() {
        let (mut r, sw) = (slow_clock(), Switch::new());
        begin(&mut r, &sw, 1, 0b10, |_| {
            sw.take_handover();
        });
        assert!(stop_rest(&mut r, &sw, 0b10, |_| panic!("no one to interrupt")));
    }
}
