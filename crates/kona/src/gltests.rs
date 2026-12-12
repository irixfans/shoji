//! The pipe's half of an OpenGL ICD: the GL tokens' wire lengths, the writer over them, the context switch and the sub-escapes.
use crate::attach::Pipe;
use crate::gdi::{Chip, GlFault};
use crate::glctx::{self, Addr, Bus, Op, Owner, Refused, Resume, Slot, Window};
use crate::glsub::{self, Server, Submit};
use crate::glwire::{self, Bad};
use crate::lanes::Lanes;
use crate::tokens::Mode;
use crate::wire::XFramer;
use crate::xg::{self, hip};
use cmd_core::{Framer, Stall};
use kona_defs::hip::host_gfifo_level;
use kona_defs::token as t;
use mmio::rec::Recorder;
use mmio::{Io, Lane};
use std::vec;
use std::vec::Vec;

const BASE: u64 = 0x2000_b000_000;
const CMD: u64 = BASE + xg::CMD_PAGE;
const KICK: u64 = BASE + xg::KICK;
const LEVEL: u64 = BASE + hip(host_gfifo_level::OFFSET);

struct Rec(Recorder);

impl Io for Rec {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {}
}

impl Stall for Rec {
    fn stall_us(&mut self, _us: u32) {}
}

fn chip() -> Chip<Rec> {
    let pipe = Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
    Chip::new(Rec(Recorder::new()), &pipe, Mode::Rgb24, 1280, 1024)
}

/// Every store the chip made, as (command page or kick, value).
fn stores(c: &Chip<Rec>) -> Vec<(&'static str, u32)> {
    c.io.0.io_writes().into_iter().filter(|w| w.0 == CMD || w.0 == KICK).map(|w| (if w.0 == CMD { "cmd" } else { "kick" }, w.2 as u32)).collect()
}

fn cmd(c: &Chip<Rec>) -> Vec<u32> {
    stores(c).into_iter().filter(|s| s.0 == "cmd").map(|s| s.1).collect()
}

fn f(x: f32) -> u32 {
    x.to_bits()
}

#[test]
fn the_table_is_sorted_and_the_lengths_are_the_pages() {
    assert!(glwire::payload_words(0x1).is_some());
    // begin and end are the token and a pad word
    assert_eq!(glwire::command_len(0x57), Some(2));
    assert_eq!(glwire::command_len(glwire::END), Some(2));
    assert_eq!(glwire::command_len(0xd3), Some(17), "a float matrix");
    assert_eq!(glwire::command_len(0xd4), Some(33), "a double matrix");
    assert_eq!(glwire::command_len(0x94), Some(5), "a four-component float vertex");
    assert_eq!(glwire::command_len(0x1a), Some(2), "clear");
    assert_eq!(glwire::command_len(0xe3), Some(5), "viewport");
    assert_eq!(glwire::command_len(0x1f), Some(3), "the depth clear value is one double");
    assert_eq!(glwire::command_len(0x1), Some(11), "the buffer configuration");
    for p in 0x57..=0x60 {
        assert_eq!(glwire::command_len(p), Some(2), "begin token {p:#x}");
    }
    let mut last = None;
    for t in 0..0x200 {
        if let Some(n) = glwire::payload_words(t) {
            assert!(n >= 1, "{t:#x}");
            assert!(last.is_none_or(|l| t > l));
            last = Some(t);
        }
    }
}

#[test]
fn the_tokens_agree_with_the_generated_names() {
    assert_eq!(glwire::END, t::END_OPEN_PRIMITIVE);
    assert_eq!(glwire::BEGIN_FIRST, t::BEGIN_PRIMITIVE_057);
    assert_eq!(glwire::BEGIN_LAST, t::BEGIN_PRIMITIVE_060);
    assert_eq!(0xd3, t::LOAD_MATRIX);
    assert_eq!(0x1a, t::CLEAR_SELECTED_BUFFERS);
    assert_eq!(0xc7, t::FLUSH_VERTEX_PIPELINE);
    assert_eq!(0xe3, t::SET_VIEWPORT);
}

#[test]
fn a_run_is_accepted_only_as_whole_commands_of_the_table() {
    let run = [0x5b, 0, 0x6b, f(1.0), 0, 0, f(1.0), 0x90, f(0.0), f(1.0), f(2.0), 0x71, 0];
    assert_eq!(glwire::check(&run), Ok(4));
    assert_eq!(glwire::check(&[]), Ok(0));
    assert_eq!(glwire::check(&run[..9]), Err(Bad::Cut(7)), "a vertex cut short");
    assert_eq!(glwire::check(&[0x71, 0, 0xffff, 1]), Err(Bad::Unknown(2)));
    assert_eq!(glwire::check(&[0, 0]), Err(Bad::Unknown(0)), "token 0 is the raw data word, which sends the ARM into a loop");
}

#[test]
fn a_privileged_token_is_not_in_the_table() {
    // context destroy, clean-up, image load, activate, deactivate, initialise, the pipe-memory tokens, the DMA pool, the output
    // DMA set-up and the clip packets only the kernel half sends
    for tok in [0x1f7, 0x1f8, 0x1f9, 0x1fa, 0x1fb, 0x1fc, 0x1fd, 0x1de, 0x1df, 0x1e1, 0x1e2, 0x1e3, 0x1e4, 0x1ed, 0x1f1, 0x1f2, 0x1f3, 0x1f4, 0x1ee, 0x1dd] {
        assert_eq!(glwire::command_len(tok), None, "{tok:#x}");
        assert_eq!(glwire::check(&[tok, 0, 0, 0]), Err(Bad::Unknown(0)));
    }
}

#[test]
fn a_run_is_cut_at_a_command_boundary() {
    let run = [0xd2, 0, 0x90, 1, 2, 3, 0x71, 0];
    assert_eq!(glwire::boundary(&run, 100), Ok(8));
    assert_eq!(glwire::boundary(&run, 7), Ok(6));
    assert_eq!(glwire::boundary(&run, 6), Ok(6));
    assert_eq!(glwire::boundary(&run, 5), Ok(2));
    assert_eq!(glwire::boundary(&run, 1), Err(Bad::Cut(0)), "a command longer than the chunk");
    assert_eq!(glwire::boundary(&[], 4), Ok(0));
}

#[test]
fn the_writers_framer_knows_the_gl_commands_and_the_x_ones_unchanged() {
    let fr = XFramer::default();
    assert_eq!(fr.len(0xd3), 17);
    assert_eq!(fr.len(0x1a), 2);
    assert_eq!(fr.len(t::WINDOW_SYSTEM_PIXEL_PATH_FINISH), 2);
    assert_eq!(fr.len(t::WINDOW_SYSTEM_GRAPHICS_CONTEXT_LOAD), 14);
    assert_eq!(fr.len(0x1fc), 0, "a privileged token starts no command of an ICD's run");
}

#[test]
fn a_gl_run_goes_to_the_command_page_whole_and_a_bad_one_touches_nothing() {
    let mut c = chip();
    let run = [0x5b, 0, 0x90, f(0.5), f(1.0), f(2.0), 0x71, 0];
    assert_eq!(c.gl_run(&run), Ok(3));
    assert_eq!(cmd(&c), run);
    assert_eq!((c.accounting().sent, c.accounting().owed), (8, 0));
    let before = stores(&c).len();
    assert_eq!(c.gl_run(&[0x90, 0, 0]), Err(GlFault::Bad(Bad::Cut(0))));
    assert_eq!(c.gl_run(&[0x1fc, 0]), Err(GlFault::Bad(Bad::Unknown(0))));
    assert_eq!(stores(&c).len(), before);
}

#[test]
fn a_privileged_packet_is_framed_by_the_kicks_and_counted_as_one_command() {
    let mut c = chip();
    assert!(c.privileged(t::CONTEXT_DEACTIVATE, &[3]));
    assert_eq!(stores(&c), [("kick", 0x3_0000), ("cmd", 0x1fc), ("kick", 0x1_0000), ("cmd", 3), ("kick", 0)]);
    assert_eq!((c.accounting().sent, c.accounting().owed, c.accounting().first), (2, 0, 0x1fc));
    let mut c = chip();
    assert!(c.privileged(t::WINDOW_CLIP_SET_UP, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]));
    let s = stores(&c);
    assert_eq!((s[0], s[1], s[2], s[13], s.len()), (("kick", 0x3_0000), ("cmd", 0x1f3), ("kick", 0x1_0000), ("cmd", 11), 15));
    assert_eq!(s[14], ("kick", 0));
}

#[test]
fn a_privileged_packet_waits_for_fifo_room_and_gives_up_on_a_dead_pipe() {
    let mut c = chip();
    // the FIFO holds 1023 of its 1024 words: no room for a two-word packet, ever
    c.io.0.regs.insert(LEVEL, 1023 << 1);
    c.io.0.regs.insert(LEVEL, 1023 << 1);
    assert!(!c.privileged(t::CONTEXT_DEACTIVATE, &[1]));
    assert!(stores(&c).is_empty());
    assert!(!c.privileged(t::CONTEXT_DEACTIVATE, &[1]), "dead after a poll that ran out");
}

fn slot(i: u32) -> Slot {
    Slot { index: i, save: Addr { hi: 0x10 + i, lo: 0x4000 * i }, rdata: Addr { hi: 0x20 + i, lo: 0x4000 * i + 0x2000 } }
}

fn resume() -> Resume {
    Resume { image_len: 0x800, activate: 0x1b9 }
}

fn window() -> Window {
    Window { clip: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], read_clip: [21, 22, 23], bank: [31, 32] }
}

fn sent(plan: &glctx::Plan) -> Vec<(u32, Vec<u32>)> {
    plan.ops()
        .iter()
        .map(|o| match o {
            Op::Send(p) => (p.token, p.words().to_vec()),
            Op::Wait(e) => (0xffff, vec![*e]),
        })
        .collect()
}

#[test]
fn a_new_context_is_initialised_and_given_its_return_page() {
    let mut o = Owner::<4>::default();
    assert!(o.create(1, slot(1)));
    let p = o.plan(1, &window(), None).unwrap();
    assert_eq!(
        sent(&p),
        [
            (0x1fd, vec![0x11, 0x4000, 0x1_0000]),
            (0x1f2, vec![0x21, 0x6000, 0x4000]),
            (0x1f3, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            (0x1ee, vec![21, 22, 23]),
            (0x1f4, vec![31, 32]),
        ],
        "the window's packets follow the initialisation, as KONAvalidateclip sends them outside a switch"
    );
}

#[test]
fn a_second_context_deactivates_the_first_and_waits_for_the_pipe() {
    let mut o = Owner::<4>::default();
    o.create(1, slot(1));
    o.create(2, slot(2));
    struct Log(Vec<(u32, Vec<u32>)>);
    impl Bus for Log {
        fn packet(&mut self, token: u32, payload: &[u32]) -> bool {
            self.0.push((token, payload.to_vec()));
            true
        }
        fn wait(&mut self, event: u32) -> bool {
            self.0.push((0xffff, vec![event]));
            true
        }
    }
    let mut bus = Log(vec![]);
    o.enter(&mut bus, 1, &window(), None).unwrap();
    o.enter(&mut bus, 1, &window(), None).unwrap();
    assert_eq!(o.switches, 1, "the context that runs is not switched in again");
    o.enter(&mut bus, 2, &window(), None).unwrap();
    assert_eq!(o.current(), Some(2));
    let at = bus.0.len() - 7;
    assert_eq!(bus.0[at..at + 4], [(0x1fc, vec![1]), (0xffff, vec![0x101]), (0x1fd, vec![0x12, 0x8000, 0x1_0000]), (0x1f2, vec![0x22, 0xa000, 0x4000])]);
    // back to the first, seen before: load, then the clip packets and the activate token the pipe left
    let p = o.plan(1, &window(), Some(resume())).unwrap();
    assert_eq!(
        sent(&p),
        [
            (0x1fc, vec![2]),
            (0xffff, vec![0x101]),
            (0x1f9, vec![0x800, 0x11, 0x4000, 0xeded_eded]),
            (0x1f3, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
            (0x1ee, vec![21, 22, 23]),
            (0x1f4, vec![31, 32]),
            (0x1fa, vec![0x1b9]),
        ]
    );
    assert_eq!(o.plan(1, &window(), None), Err(Refused::NoResume));
}

#[test]
fn what_the_pages_leave_unknown_is_refused() {
    let mut o = Owner::<2>::default();
    let none = Slot { index: 0, save: Addr::default(), rdata: Addr::default() };
    o.create(1, none);
    assert_eq!(o.plan(1, &window(), None), Err(Refused::NoSlot), "no pinned save area");
    assert_eq!(o.plan(9, &window(), None), Err(Refused::NoSlot), "no such context");
    o.create(2, slot(2));
    // a bus that cannot wait for the event refuses the switch and leaves the owner as it was
    let mut c = chip();
    o.enter(&mut c, 2, &window(), None).unwrap();
    o.create(3, slot(3)).then_some(()).unwrap_or(());
    assert_eq!(o.delete(2), Err(Refused::Running));
    assert_eq!(o.enter_desktop(), Err(Refused::NoDesktopContext));
    let mut o2 = Owner::<2>::default();
    o2.create(1, slot(1));
    o2.create(2, slot(2));
    o2.enter(&mut c, 1, &window(), None).unwrap();
    assert_eq!(o2.enter(&mut c, 2, &window(), None), Err(Refused::Bus), "the deactivate event cannot be waited for yet");
    assert_eq!(o2.current(), Some(1));
    assert_eq!(Owner::<2>::default().enter_desktop(), Ok(()));
}

#[test]
fn power_up_only_runs_one_context_with_no_packets() {
    let mut o = Owner::<4>::default();
    let none = Slot { index: 0, save: Addr::default(), rdata: Addr::default() };
    o.create(1, none);
    o.create(2, none);
    o.power_up_only = true;
    let mut c = chip();
    o.enter(&mut c, 1, &window(), None).unwrap();
    assert!(stores(&c).is_empty());
    assert_eq!(o.current(), Some(1));
    assert_eq!(o.enter(&mut c, 2, &window(), None), Err(Refused::NoSlot), "a second context needs a real slot");
}

fn body(ctx: u32, flags: u32, words: &[u32]) -> Vec<u8> {
    [ctx, flags, words.len() as u32].iter().chain(words).flat_map(|w| w.to_le_bytes()).collect()
}

#[test]
fn a_submit_body_is_parsed_whole_or_not_at_all() {
    let b = body(7, glsub::FLAG_FINISH, &[0x71, 0, 0xc7, 0]);
    let s = Submit::parse(&b).unwrap();
    assert_eq!((s.ctx, s.flags, s.len()), (7, 1, 4));
    let mut w = [0u32; 8];
    assert_eq!(s.copy_to(&mut w), 4);
    assert_eq!(w[..4], [0x71, 0, 0xc7, 0]);
    assert!(Submit::parse(&b[..b.len() - 1]).is_none(), "a count that disagrees with the length");
    assert!(Submit::parse(&b[..8]).is_none());
    assert!(Submit::parse(&body(1, 0, &vec![0x71; glsub::MAX_WORDS + 1])).is_none());
    assert!(Submit::parse(&body(1, 0, &[])).unwrap().is_empty());
}

#[test]
fn the_server_checks_switches_and_writes_a_run() {
    let mut srv = Server::default();
    srv.owner.power_up_only = true;
    let none = Slot { index: 0, save: Addr::default(), rdata: Addr::default() };
    let id = srv.create(none);
    assert_eq!(id, 1);
    let mut c = chip();
    let mut buf = [0u32; 64];
    let run = [0xd2, 0, 0xc7, 0];
    let b = body(id, 0, &run);
    assert_eq!(srv.submit(&mut c, &Submit::parse(&b).unwrap(), &mut buf, &window(), None), glsub::DONE);
    assert_eq!(cmd(&c), run);
    assert_eq!((srv.submits, srv.commands), (1, 2));

    // a run with a privileged token is refused whole
    let bad = body(id, 0, &[0xd2, 0, 0x1fc, 1]);
    let n = stores(&c).len();
    assert_eq!(srv.submit(&mut c, &Submit::parse(&bad).unwrap(), &mut buf, &window(), None), glsub::BAD);
    assert_eq!(stores(&c).len(), n);
    assert!(!srv.dead, "a bad run from the ICD does not give the pipe up");

    // a context whose switch the pages leave unknown is unsupported, not drawn
    let other = srv.create(none);
    let b = body(other, 0, &run);
    assert_eq!(srv.submit(&mut c, &Submit::parse(&b).unwrap(), &mut buf, &window(), None), glsub::UNSUPPORTED);
    assert_eq!(cmd(&c), run, "nothing of it was written");
}

#[test]
fn a_pipe_that_never_drains_is_given_up_and_every_later_submit_says_so() {
    let mut srv = Server::default();
    srv.owner.power_up_only = true;
    let id = srv.create(Slot { index: 0, save: Addr::default(), rdata: Addr::default() });
    let mut c = chip();
    c.io.0.regs.insert(LEVEL, 1023 << 1);
    let mut buf = [0u32; 8];
    let b = body(id, 0, &[0xd2, 0, 0xd2, 0]);
    let s = Submit::parse(&b).unwrap();
    assert_eq!(srv.submit(&mut c, &s, &mut buf, &window(), None), glsub::BAD);
    assert!(srv.dead);
    c.io.0.regs.insert(LEVEL, 0);
    assert_eq!(srv.submit(&mut c, &s, &mut buf, &window(), None), glsub::BAD);
    assert!(cmd(&c).is_empty());
}

#[test]
fn a_chip_without_the_lane_rule_still_frames_gl_words_under_its_own() {
    let pipe = Pipe { base: BASE, lanes: Lanes { lane: Lane::Xor4, sys_end: true }, revision: 0, map_entries: 0 };
    let mut c = Chip::new(Rec(Recorder::new()), &pipe, Mode::Rgb24, 1280, 1024);
    assert!(c.gl_run(&[0xd2, 0]).is_ok());
    let w = c.io.0.io_writes();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].0, BASE + Lane::Xor4.addr(xg::CMD_PAGE, 4));
}

#[test]
fn the_port_answers_create_and_submit_and_leaves_other_sub_escapes_alone() {
    let mut port = glsub::Port::default();
    let mut c = chip();
    assert_eq!(port.escape(&mut c, 0x42, &[]), None, "a span stream is the platform's");
    let id = port.escape(&mut c, glsub::CREATE, &[]).unwrap();
    assert_eq!(id, 1);
    let run = [0xd2, 0, 0xc7, 0];
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &body(id as u32, 0, &run)), Some(glsub::DONE));
    assert_eq!(cmd(&c), run);
    let torn = body(id as u32, 0, &run);
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &torn[..torn.len() - 2]), Some(glsub::BAD));
    let second = port.escape(&mut c, glsub::CREATE, &[]).unwrap();
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &body(second as u32, 0, &run)), Some(glsub::UNSUPPORTED), "no pinned memory for a second context");
    assert_eq!(cmd(&c), run);
}

#[test]
fn a_failed_submit_does_not_count_its_commands() {
    let mut srv = Server::default();
    srv.owner.power_up_only = true;
    let none = Slot { index: 0, save: Addr::default(), rdata: Addr::default() };
    let (a, b) = (srv.create(none), srv.create(none));
    let mut c = chip();
    let mut buf = [0u32; 8];
    let run = body(b, 0, &[0xd2, 0]);
    assert_eq!(srv.submit(&mut c, &Submit::parse(&run).unwrap(), &mut buf, &window(), None), glsub::DONE);
    let other = body(a, 0, &[0xd2, 0]);
    assert_eq!(srv.submit(&mut c, &Submit::parse(&other).unwrap(), &mut buf, &window(), None), glsub::UNSUPPORTED);
    assert_eq!(srv.commands, 1);
}

#[test]
fn a_deleted_context_frees_its_slot_and_the_one_the_pipe_runs_is_refused() {
    let mut port = glsub::Port::default();
    let mut c = chip();
    let run = [0xd2, 0];
    let ids: Vec<i32> = (0..glsub::CONTEXTS).map(|_| port.escape(&mut c, glsub::CREATE, &[]).unwrap()).collect();
    assert!(ids.iter().all(|&i| i > 0));
    assert_eq!(port.escape(&mut c, glsub::CREATE, &[]), Some(0), "the table is full");
    let del = |p: &mut glsub::Port, c: &mut _, id: i32| p.escape(c, glsub::DELETE, &(id as u32).to_le_bytes());
    assert_eq!(del(&mut port, &mut c, ids[3]), Some(glsub::DONE));
    assert!(port.escape(&mut c, glsub::CREATE, &[]).unwrap() > 0, "the freed slot is used again");
    // the context the pipe runs cannot be freed under it
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &body(ids[0] as u32, 0, &run)), Some(glsub::DONE));
    assert_eq!(del(&mut port, &mut c, ids[0]), Some(glsub::BAD));
    assert_eq!(port.escape(&mut c, glsub::DELETE, &[1, 0]), Some(glsub::BAD), "a short body");
}

#[test]
fn a_port_built_in_place_behaves_as_the_default_one() {
    // SAFETY: zeroed storage for a Port, which lives for the test
    let mut raw = std::boxed::Box::<core::mem::MaybeUninit<glsub::Port>>::new(core::mem::MaybeUninit::zeroed());
    unsafe { glsub::Port::init_zeroed(raw.as_mut_ptr()) };
    let port = unsafe { &mut *raw.as_mut_ptr() };
    let mut c = chip();
    let id = port.escape(&mut c, glsub::CREATE, &[]).unwrap();
    assert_eq!(id, 1);
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &body(id as u32, 0, &[0xd2, 0])), Some(glsub::DONE));
}

#[test]
fn the_chip_with_a_port_answers_the_head_sub_escapes_and_draws_as_before() {
    use gdi_core::Chip as _;
    let mut raw = std::boxed::Box::<core::mem::MaybeUninit<glsub::Port>>::new(core::mem::MaybeUninit::zeroed());
    unsafe { glsub::Port::init_zeroed(raw.as_mut_ptr()) };
    let mut g = unsafe { crate::gdi::GlChip::new(chip(), raw.as_mut_ptr()) };
    assert_eq!(g.gl_escape(0x42, &[]), None);
    let id = g.gl_escape(glsub::CREATE, &[]).unwrap();
    assert_eq!(g.gl_escape(glsub::SUBMIT, &body(id as u32, 0, &[0xd2, 0])), Some(glsub::DONE));
    assert_eq!(cmd(&g.chip), [0xd2, 0]);
    assert!(g.fill(gdi_core::Rect::new(0, 0, 2, 2), 1));
}

/// A bus that logs every packet and wait, and says yes to all of them.
#[derive(Default)]
struct Log(Vec<(u32, Vec<u32>)>);

impl Bus for Log {
    fn packet(&mut self, token: u32, payload: &[u32]) -> bool {
        self.0.push((token, payload.to_vec()));
        true
    }
    fn wait(&mut self, event: u32) -> bool {
        self.0.push((0xffff, vec![event]));
        true
    }
}

#[test]
fn the_desktop_is_a_context_of_its_own_and_a_gl_context_never_gets_its_tokens() {
    let mut o = Owner::<4>::default();
    assert!(o.create_desktop(slot(0)));
    assert!(!o.create_desktop(slot(0)), "one desktop");
    assert!(!o.create(0, slot(1)), "id 0 is the desktop's");
    o.create(1, slot(1));
    let mut bus = Log::default();
    // the desktop is initialised first and takes no window packets: its X tokens carry the clip
    o.enter(&mut bus, 0, &window(), None).unwrap();
    assert_eq!(bus.0, [(0x1fd, vec![0x10, 0, 0x1_0000]), (0x1f2, vec![0x20, 0x2000, 0x4000])]);
    bus.0.clear();
    o.enter(&mut bus, 1, &window(), None).unwrap();
    assert_eq!(bus.0[..2], [(0x1fc, vec![0]), (0xffff, vec![0x101])], "the desktop is deactivated by its slot");
    bus.0.clear();
    // back: the desktop's image is loaded and its activate token sent, with no clip or bank packets
    let p = o.plan(0, &window(), Some(resume())).unwrap();
    assert_eq!(sent(&p), [(0x1fc, vec![1]), (0xffff, vec![0x101]), (0x1f9, vec![0x800, 0x10, 0, 0xeded_eded]), (0x1fa, vec![0x1b9])]);
}

#[test]
fn a_window_that_moved_is_sent_to_the_context_that_runs_and_not_before() {
    let mut o = Owner::<4>::default();
    o.create(1, slot(1));
    let mut bus = Log::default();
    assert_eq!(o.revalidate(&mut bus, 1), Ok(false), "a context the pipe does not run is told at its switch-in");
    o.enter(&mut bus, 1, &window(), None).unwrap();
    bus.0.clear();
    assert_eq!(o.revalidate(&mut bus, 1), Ok(false), "nothing changed");
    let w = Window { clip: [9; 11], read_clip: [8; 3], bank: [1, 1] };
    assert!(o.set_window(1, w));
    assert_eq!(o.revalidate(&mut bus, 1), Ok(true));
    assert_eq!(bus.0, [(0x1f3, vec![9; 11]), (0x1ee, vec![8; 3]), (0x1f4, vec![1, 1])]);
    assert_eq!(o.revalidate(&mut bus, 1), Ok(false), "sent once");
    assert_eq!(o.revalidate(&mut bus, 7), Err(Refused::NoSlot));
}

#[test]
fn a_swap_flips_the_bank_and_sends_the_four_packets_in_order() {
    let mut o = Owner::<4>::default();
    o.create(1, slot(1));
    let mut bus = Log::default();
    assert_eq!(o.swap(&mut bus, 1, 13, 5), Err(Refused::NoSlot), "only the context that runs swaps");
    o.enter(&mut bus, 1, &window(), None).unwrap();
    bus.0.clear();
    assert_eq!(o.swap(&mut bus, 1, 13, 5), Ok(()));
    assert_eq!(bus.0, [(0x1f4, vec![1, 1]), (0x172, vec![0]), (0x1e6, vec![0, 13, 1]), (0x1e7, vec![5])]);
    assert_eq!(o.bank(1), 1);
    bus.0.clear();
    o.swap(&mut bus, 1, 13, 6).unwrap();
    assert_eq!(bus.0, [(0x1f4, vec![0, 0]), (0x172, vec![0]), (0x1e6, vec![0, 13, 0]), (0x1e7, vec![6])], "the second swap shows the first buffer again");
    assert_eq!(o.window(1).unwrap().bank, [0, 0], "a later switch-in sends the bank the swaps left");
}

#[test]
fn a_context_switched_back_reads_its_length_and_token_from_its_save_area() {
    let mut words = [0u32; 16];
    words[0] = 0x800;
    words[2] = 0x1b9;
    let mut o = Owner::<4>::default();
    o.create(1, slot(1));
    assert!(o.set_page(1, unsafe { crate::events::HostPage::new(words.as_mut_ptr() as usize, Lane::Through) }));
    assert_eq!(o.resume_of(1), None, "the pipe has not run it");
    let mut bus = Log::default();
    o.enter(&mut bus, 1, &window(), None).unwrap();
    assert_eq!(o.resume_of(1), Some(Resume { image_len: 0x800, activate: 0x1b9 }));
    assert_eq!(o.resume_of(2), None);
}

#[test]
fn an_adopted_desktop_is_running_and_is_deactivated_by_the_first_gl_context() {
    let mut words = [0u32; 16];
    words[0] = 0x900;
    words[2] = 0x1ba;
    let mut o = Owner::<4>::default();
    assert!(o.adopt_desktop(slot(0), unsafe { crate::events::HostPage::new(words.as_mut_ptr() as usize, Lane::Through) }));
    assert_eq!(o.current(), Some(0));
    assert!(o.enter(&mut Log::default(), 0, &window(), None).is_ok(), "already running: nothing to send");
    o.create(1, slot(1));
    let mut bus = Log::default();
    o.enter(&mut bus, 1, &window(), None).unwrap();
    assert_eq!(bus.0[..2], [(0x1fc, vec![0]), (0xffff, vec![0x101])]);
    bus.0.clear();
    let back = o.plan(0, &window(), o.resume_of(0)).unwrap();
    assert_eq!(sent(&back)[2], (0x1f9, vec![0x900, 0x10, 0, 0xeded_eded]), "the desktop's image, as the pipe left it");
}

/// A pipe that has the geometry-engine bit up and a context-deactivate record in the event page whenever the host looks, so a switch
/// finds the event it waits for. The retrace register stays 0: a swap's tag wait runs out, which the chip survives.
struct Live {
    rec: Recorder,
    page: *mut u32,
}

impl Io for Live {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if pa == BASE + hip(kona_defs::hip::host_intr_status::OFFSET) {
            unsafe { self.page.write(0x101) };
            return 0x20;
        }
        self.rec.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.rec.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {}
}

impl Stall for Live {
    fn stall_us(&mut self, _us: u32) {}
}

fn info(i: u32) -> crate::pool::SlotInfo {
    // the pages are never read here: a context seen again is not switched back to
    crate::pool::SlotInfo { index: i, save_hi: 0x40 + i, save_lo: 0x9000, rdata_hi: 0x1000_0050 + i, rdata_lo: 0x9000, save_va: 0, rdata_va: 0 }
}

/// A started port and its chip. The words are what the pages hold; they live as long as the test.
fn started(words: &'static mut [u32; 32]) -> (glsub::Port, Chip<Live>) {
    let pipe = Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 };
    let events = crate::events::EventPage {
        page: unsafe { crate::events::HostPage::new(words.as_mut_ptr() as usize, Lane::Through) },
        base: BASE,
        lanes: Lanes::STRAIGHT,
        wait: cmd_core::Wait { polls: 4, stall_us: 1 },
    };
    let chip = Chip::new(Live { rec: Recorder::new(), page: words.as_mut_ptr() }, &pipe, Mode::Rgb24, 1280, 1024).with_events(events);
    // the desktop's save area is the second half of the words, with an image length and an activate token in it
    words[16] = 0x800;
    words[18] = 0x1b9;
    let mut desktop = info(0);
    desktop.save_va = words[16..].as_ptr() as usize;
    let mut r = crate::pool::StartReply { started: 1, desktop, ..Default::default() };
    (1..=crate::pool::POOL).for_each(|i| r.pool[i - 1] = info(i as u32));
    let mut port = glsub::Port::default();
    assert!(unsafe { port.start(&r, Lane::Through) });
    (port, chip)
}

fn leak() -> &'static mut [u32; 32] {
    std::boxed::Box::leak(std::boxed::Box::new([0; 32]))
}

fn words_of(c: &Chip<Live>) -> Vec<u32> {
    c.io.rec.io_writes().into_iter().filter(|w| w.0 == CMD).map(|w| w.2 as u32).collect()
}

fn has(words: &[u32], seq: &[u32]) -> bool {
    words.windows(seq.len()).any(|w| w == seq)
}

fn window_body(ctx: u32, x: i32, y: i32, w: u32, h: u32, flags: u32) -> [u8; 24] {
    glsub::window_body(ctx, crate::window::Rect { x, y, w, h }, flags)
}

#[test]
fn a_window_body_is_six_little_endian_words_with_signed_corners() {
    let b = window_body(3, -5, 7, 640, 480, glsub::WINDOW_DOUBLE);
    let w: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    assert_eq!(w, [3, (-5i32) as u32, 7, 640, 480, 1]);
}

#[test]
fn a_started_port_gives_each_context_a_slot_of_the_pool_and_takes_it_back_on_delete() {
    let (mut port, mut c) = started(leak());
    let ids: Vec<i32> = (0..crate::pool::POOL).map(|_| port.escape(&mut c, glsub::CREATE, &[]).unwrap()).collect();
    assert_eq!(ids, [1, 2, 3, 4]);
    assert_eq!(port.escape(&mut c, glsub::CREATE, &[]), Some(0), "the pool is spent");
    assert_eq!(port.escape(&mut c, glsub::DELETE, &2u32.to_le_bytes()), Some(glsub::DONE));
    assert_eq!(port.escape(&mut c, glsub::CREATE, &[]), Some(5), "the freed slot is lent again");
}

#[test]
fn a_gl_context_switches_in_over_the_desktop_and_the_desktop_comes_back_for_its_x_tokens() {
    let (mut port, mut c) = started(leak());
    let id = port.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    assert_eq!(port.escape(&mut c, glsub::WINDOW, &window_body(id, 100, 200, 300, 400, glsub::WINDOW_DOUBLE)), Some(glsub::DONE));
    let w = words_of(&c);
    // the desktop is the one that runs: the window's id is painted in it, and its mode byte is loaded
    assert!(has(&w, &[crate::tokens::DISPMODE, 0, 13, 0]), "{w:x?}");
    assert_eq!(port.server.owner.current(), Some(0));
    assert_eq!(port.escape(&mut c, glsub::SUBMIT, &body(id, 0, &[0xd2, 0])), Some(glsub::DONE));
    assert_eq!(port.server.owner.current(), Some(id));
    let w = words_of(&c);
    assert!(has(&w, &[0x1fc, 0]), "the desktop's context is deactivated");
    assert!(has(&w, &[0x1fd, 0x41, 0x9000, 0x1_0000]), "the new context is initialised in its slot");
    assert!(has(&w, &[0x1f3]), "and its window is sent");
    port.ensure_desktop(&mut c);
    assert_eq!(port.server.owner.current(), Some(0), "X tokens run in the desktop's context");
    assert!(has(&words_of(&c), &[0x1fc, 1]), "the GL context is deactivated for it");
}

#[test]
fn a_swap_flips_the_bank_and_publishes_a_tag_for_the_window_that_holds_the_bounds() {
    let (mut port, mut c) = started(leak());
    let a = port.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    let b = port.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    port.escape(&mut c, glsub::WINDOW, &window_body(a, 0, 0, 640, 480, glsub::WINDOW_DOUBLE));
    port.escape(&mut c, glsub::WINDOW, &window_body(b, 100, 100, 200, 200, glsub::WINDOW_DOUBLE));
    let at = |x, y, w, h| crate::window::Rect { x, y, w, h };
    assert_eq!(port.server.context_at(at(120, 120, 100, 100)), Some(b), "the smaller window that holds them");
    assert_eq!(port.server.context_at(at(0, 0, 640, 480)), Some(a));
    assert_eq!(port.server.context_at(at(0, 0, 1280, 1024)), None);
    assert!(!port.swap_at(&mut c, at(0, 0, 1280, 1024), false));
    let before = words_of(&c).len();
    assert!(port.swap_at(&mut c, at(0, 0, 640, 480), false));
    let w = &words_of(&c)[before..];
    let did = 13;
    // validate bank (flipped), no-op, mode with the new bank, retrace tag
    assert!(has(w, &[0x1f4, 1, 1]) && has(w, &[crate::tokens::DISPMODE, 0, did, 1]) && has(w, &[0x1e7, 1]), "{w:x?}");
    assert_eq!(port.server.owner.bank(a), 1);
    assert_eq!(port.server.swaps, 1);
}

#[test]
fn a_single_buffered_window_and_a_pipe_without_firmware_send_no_swap() {
    let (mut port, mut c) = started(leak());
    let id = port.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    port.escape(&mut c, glsub::WINDOW, &window_body(id, 0, 0, 100, 100, 0));
    let n = words_of(&c).len();
    assert_eq!(port.server.swap(&mut c, id), glsub::DONE);
    assert_eq!(words_of(&c).len(), n, "nothing flips");
    let mut p = glsub::Port::default();
    let mut c = chip();
    let id = p.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    assert_eq!(p.escape(&mut c, glsub::WINDOW, &window_body(id, 0, 0, 100, 100, glsub::WINDOW_DOUBLE)), Some(glsub::DONE));
    assert_eq!(p.server.swap(&mut c, id), glsub::DONE);
    assert!(stores(&c).is_empty(), "the power-up pipe has no windows or banks");
    assert_eq!(p.escape(&mut c, glsub::WINDOW, &window_body(99, 0, 0, 1, 1, 0)), Some(glsub::BAD), "no such context");
    assert_eq!(p.escape(&mut c, glsub::WINDOW, &[0; 8]), Some(glsub::BAD), "a short body");
}

#[test]
fn a_window_off_the_screen_is_recorded_and_paints_nothing() {
    let (mut port, mut c) = started(leak());
    let id = port.escape(&mut c, glsub::CREATE, &[]).unwrap() as u32;
    let n = words_of(&c).len();
    assert_eq!(port.escape(&mut c, glsub::WINDOW, &window_body(id, 2000, 0, 100, 100, glsub::WINDOW_DOUBLE)), Some(glsub::DONE));
    assert_eq!(words_of(&c).len(), n);
    assert!(port.server.owner.window(id).is_some());
}

#[test]
fn the_chip_swaps_the_window_that_holds_the_reported_bounds_and_brings_the_desktop_back_for_its_tokens() {
    use gdi_core::{Chip as _, Owner, Rect as R};
    let (mut port, chip) = started(leak());
    let mut g = unsafe { crate::gdi::GlChip::new(chip, &mut port) };
    let id = g.gl_escape(glsub::CREATE, &[]).unwrap() as u32;
    g.gl_escape(glsub::WINDOW, &window_body(id, 10, 10, 200, 100, glsub::WINDOW_DOUBLE));
    assert!(!g.gl_swap(R::new(0, 0, 1280, 1024), false), "no window holds the whole screen");
    assert!(g.gl_swap(R::new(10, 10, 210, 110), false));
    assert_eq!(port.server.owner.current(), Some(id));
    g.owner_changed(Owner::Context(1), Owner::Desktop);
    assert_eq!(port.server.owner.current(), Some(0));
    g.owner_changed(Owner::Desktop, Owner::Context(1));
    assert_eq!(port.server.owner.current(), Some(0), "only a change to the desktop brings it back");
}
