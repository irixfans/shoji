//! The packets a driver that is not IRIX sends once the firmware runs, in the order of kona `platforms/ir/desktop-startup-packets.md`
//! and `non-irix-driver.md` sections 6 to 8: drain the ARM's text, name the event page, give the desktop its own context and return
//! page, read the board configuration, `X_INIT`, the display-ID entries and the colour map's first entry. All words are the IRIX senders'
//! (established); the order of a minimal start-up and the desktop ID are inferred, as those pages say. Nothing here ran on a pipe.
use crate::attach::Pipe;
use crate::board::Kind;
use crate::events::{drain_text, wait_reply, EventPage, HostPage};
use crate::gdi::Chip;
use crate::glctx::{Addr, Slot, RDATA_WORDS, SAVE_AREA_WORDS};
use crate::tokens as tk;
use cmd_core::{Stall, Wait};
use kona_defs::token as t;
use mmio::Io;

/// The size word `PIPE_SETUP` carries after the event page's address (bytes).
pub const EVENT_PAGE_BYTES: u32 = 0x4000;
/// The board-configuration request: one payload word, ignored. The reply is a count word and 478 words (a token the generated header has no name for).
pub const GETCONFIG: u32 = 0x1e9;
/// The reply's first word goes non-zero when the pipe has written the rest (`gfxinit` and `kon_InitHW` both poll it).
const REPLY_WORDS: usize = 512;
/// Where the configuration's words start in the return page, in words (`gfxinit` copies 1912 bytes from page + 8).
const CONFIG_AT: usize = 2;
/// The board set, managed width and height and depth class: byte offsets in the configuration record, kona `non-irix-driver.md` section 7.
const BOARD_SET: usize = 0;
const MANAGED_W: usize = 132;
const MANAGED_H: usize = 136;
const DEPTH_CLASS: usize = 140;
/// The colour map of display ID 0 starts here; `X_LOADCMAP` takes its first entry to black (the X server's last start-up packet).
const CMAP_ID0: u32 = 0x2c00;
/// The display ID the 24-bit desktop's pixels carry on a pipe whose firmware runs: the entries of IDs 10 to 12 are RGB with no colour map, and
/// the main-plane mode byte of 24 bits is 0 (kona `command-table.md` section 7.4); ID 12 is the one whose mode byte is 0. Inferred: the page
/// does not say which of the three the X server gives a 24-bit window.
pub const DESKTOP_DID: u32 = 12;

/// The display-ID table entry word (`X_LOADXMAP_DID`) for a colour map at `base` with `planes` planes: `((base << 7) & 0xffff80) |
/// (((planes - 1) & 0xf) << 3) | (grey << 1) | (luminance << 2)` (established, `desktop-startup-packets.md`).
pub const fn did_word(base: u32, planes: u32, grey: bool, luminance: bool) -> u32 {
    ((base << 7) & 0xff_ff80) | (((planes - 1) & 0xf) << 3) | ((grey as u32) << 1) | ((luminance as u32) << 2)
}

/// The entries the X server's compiled-in tables load at start-up, as (id, entry word, mode byte); every other ID is zero in both
/// (established for the values; the mode byte of the overlay entries is not read, so they get an entry and no mode; a zero entry
/// is what every ID starts as and is not sent).
pub fn did_entries() -> [(u32, u32, Option<u32>); 16] {
    let ci = |base| did_word(base, 8, false, true);
    let wide = |base| did_word(base, 12, false, true);
    [
        (0, ci(0x2c00), Some(0x8)),
        (1, ci(0x2d00), Some(0x8)),
        (2, ci(0x2e00), Some(0x8)),
        (3, ci(0x2f00), Some(0x8)),
        (4, ci(0x3000), Some(0x8)),
        (5, ci(0x3100), Some(0x8)),
        (6, wide(0x3800), Some(0x8)),
        (7, wide(0x4800), Some(0x8)),
        (8, wide(0x5800), Some(0x8)),
        (9, did_word(0, 16, true, true), Some(0x8)),
        (10, 0, Some(0x4)),
        (11, 0, Some(0x14)),
        (12, 0, Some(0)),
        (63, 0x14_0808, Some(0x1)),
        (64, did_word(0x2a00, 8, false, false), None),
        (65, did_word(0x2b00, 8, false, false), None),
    ]
}

/// The pinned memory the start-up names to the pipe.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    /// The 16 KiB page the engines leave events in, in the physical form.
    pub event: HostPage,
    pub event_addr: Addr,
    /// The desktop's save area and return page: pairs for the packets, pages for the host's reads.
    pub desktop: Slot,
    pub desktop_save: HostPage,
    pub desktop_rdata: HostPage,
}

/// What the start-up learned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    /// Messages of the ARM's text channel read.
    pub text_messages: u32,
    /// The board set word of the configuration reply (0 to 6; 2 is Reality, 5 IR3, 6 IR4).
    pub board_set: u32,
    /// The managed area and depth class the firmware's own start-up left (it is not ours to change here).
    pub managed: (u32, u32),
    pub depth_class: u32,
}

impl Report {
    pub const fn kind(&self) -> Kind {
        match self.board_set {
            2 => Kind::Reality,
            5 => Kind::Ir3,
            6 => Kind::Ir4,
            _ => Kind::Unspecified,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// A packet the command FIFO did not take: the step.
    Packet(&'static str),
    /// The reply page never went non-zero: the step.
    NoReply(&'static str),
}

fn send<B: Io + Stall>(chip: &mut Chip<B>, step: &'static str, token: u32, payload: &[u32]) -> Result<(), Fail> {
    chip.privileged(token, payload).then_some(()).ok_or(Fail::Packet(step))
}

fn config_word(page: &HostPage, offset: usize) -> u32 {
    page.word(CONFIG_AT + offset / 4)
}

/// Runs the start-up over a started ARM. `width` and `height` are the screen; `X_INIT`'s pixel depth is the depth class the pipe's own
/// configuration reply gives (the board record's, which the X server passes through). `reply` bounds each wait for the reply page; `text` each word of the ARM's text. The event page is
/// where later waits look, so the caller gives it to the chip (`Chip::with_events`).
pub fn run<B: Io + Stall>(chip: &mut Chip<B>, pipe: &Pipe, mem: &Memory, width: u32, height: u32, reply: Wait, text: Wait) -> Result<Report, Fail> {
    let mut banner = [0u8; 128];
    // the firmware prints its banner before it reads a token and stops in `printf` until the host takes each word
    let (_, text_messages) = drain_text(&mut chip.io, pipe.base, &pipe.lanes, text, &mut banner);
    send(chip, "PIPE_SETUP", t::PIPE_SET_UP, &[mem.event_addr.hi, mem.event_addr.lo, EVENT_PAGE_BYTES])?;
    mem.event.set(0, 0);
    // the desktop's context, with the return page the replies below land in
    send(chip, "CONTEXT_INIT", t::CONTEXT_INITIALISE, &[mem.desktop.save.hi, mem.desktop.save.lo, SAVE_AREA_WORDS])?;
    send(chip, "RDATA_SETUP", t::SET_UP_OUTPUT_DMA_HOST_READ, &[mem.desktop.rdata.hi, mem.desktop.rdata.lo, RDATA_WORDS])?;
    mem.desktop_rdata.clear(REPLY_WORDS);
    send(chip, "GETCONFIG", GETCONFIG, &[0])?;
    wait_reply(&mut chip.io, &mem.desktop_rdata, reply).ok_or(Fail::NoReply("GETCONFIG"))?;
    let report = Report {
        text_messages,
        board_set: config_word(&mem.desktop_rdata, BOARD_SET),
        managed: (config_word(&mem.desktop_rdata, MANAGED_W), config_word(&mem.desktop_rdata, MANAGED_H)),
        depth_class: config_word(&mem.desktop_rdata, DEPTH_CLASS),
    };
    mem.desktop_rdata.clear(REPLY_WORDS);
    send(chip, "X_INIT", t::WINDOW_SYSTEM_CONTEXT_INITIALISE, &[width, height, report.depth_class])?;
    wait_reply(&mut chip.io, &mem.desktop_rdata, reply).ok_or(Fail::NoReply("X_INIT"))?;
    for (id, word, mode) in did_entries() {
        // an entry of zero is what every ID starts as
        if word != 0 {
            send(chip, "X_LOADXMAP_DID", t::LOAD_ONE_ENTRY_DISPLAY_ID_TABLE, &[id, word])?;
        }
        if let Some(m) = mode {
            send(chip, "DISPMODE", tk::DISPMODE, &[0, id, m])?;
        }
    }
    send(chip, "X_LOADCMAP", t::LOAD_COLOUR_MAP_ENTRIES, &[CMAP_ID0, 1, 0])?;
    chip.forget_position();
    Ok(report)
}

/// The event page the chip then waits on.
pub fn events(mem: &Memory, pipe: &Pipe, wait: Wait) -> EventPage {
    EventPage { page: mem.event, base: pipe.base, lanes: pipe.lanes, wait }
}

/// The packets that paint the desktop's display ID over the screen and give it the 24-bit mode, which the replay above leaves out.
pub fn paint_desktop<B: Io + Stall>(chip: &mut Chip<B>, width: u32, height: u32) -> Result<(), Fail> {
    send(chip, "DISPMODE", tk::DISPMODE, &[0, DESKTOP_DID, 0])?;
    let mut run = [0; 6 + 5 + 14 + 3];
    crate::window::paint(DESKTOP_DID, &crate::window::Rect { x: 0, y: 0, w: width, h: height }, width, height, &mut run);
    chip.x_run(&run).then_some(()).ok_or(Fail::Packet("paint the desktop's display ID"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lanes::Lanes;
    use crate::tokens::Mode;
    use crate::xg::{self, hip};
    use kona_defs::hip::{host_arm_mbox, host_intr_status};
    use mmio::Lane;
    use std::collections::VecDeque;
    use std::vec::Vec;

    const BASE: u64 = 0x2000_b000_000;
    const WAIT: Wait = Wait { polls: 4, stall_us: 1 };

    /// A started pipe: it has a banner to read, and writes the return page when a request that has a reply arrives.
    struct Dev {
        mbox: VecDeque<u32>,
        status: VecDeque<u32>,
        cmd: Vec<u32>,
        rdata: *mut u32,
        config_board_set: u32,
        answers: bool,
    }

    impl Io for Dev {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            let off = pa - BASE;
            if off == hip(host_intr_status::OFFSET) {
                self.status.pop_front().unwrap_or(0) as u64
            } else if off == hip(host_arm_mbox::OFFSET) {
                self.mbox.pop_front().unwrap_or(0) as u64
            } else {
                0
            }
        }

        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            if pa - BASE != xg::CMD_PAGE {
                return;
            }
            let v = v as u32;
            self.cmd.push(v);
            if !self.answers {
                return;
            }
            // the pipe writes the count and the words first and the first word last
            let w = |i: usize, x: u32| unsafe { self.rdata.add(i).write(x) };
            if v == GETCONFIG {
                w(1, 0x1de);
                w(CONFIG_AT, self.config_board_set);
                w(CONFIG_AT + MANAGED_W / 4, 1280);
                w(CONFIG_AT + MANAGED_H / 4, 1024);
                w(CONFIG_AT + DEPTH_CLASS / 4, 2);
                w(0, 1);
            } else if v == t::WINDOW_SYSTEM_CONTEXT_INITIALISE {
                w(1, 3);
                w(0, 3);
            }
        }

        fn sync(&mut self) {}
    }

    impl Stall for Dev {
        fn stall_us(&mut self, _us: u32) {}
    }

    struct Rig {
        rdata: std::boxed::Box<[u32; 1024]>,
        event: std::boxed::Box<[u32; 8]>,
        save: std::boxed::Box<[u32; 8]>,
    }

    fn rig() -> (Rig, Memory) {
        let mut r = Rig { rdata: std::boxed::Box::new([0; 1024]), event: std::boxed::Box::new([0; 8]), save: std::boxed::Box::new([0; 8]) };
        let page = |p: *mut u32| unsafe { HostPage::new(p as usize, Lane::Through) };
        let m = Memory {
            event: page(r.event.as_mut_ptr()),
            event_addr: crate::hostmem::physical(0x10_0000),
            desktop: Slot { index: 0, save: crate::hostmem::mapped(crate::hostmem::pipe_addr(0, 0)), rdata: crate::hostmem::physical(0x20_0000), },
            desktop_save: page(r.save.as_mut_ptr()),
            desktop_rdata: page(r.rdata.as_mut_ptr()),
        };
        (r, m)
    }

    fn pipe() -> Pipe {
        Pipe { base: BASE, lanes: Lanes::STRAIGHT, revision: 0, map_entries: 0 }
    }

    fn chip(d: Dev) -> Chip<Dev> {
        Chip::new(d, &pipe(), Mode::Rgb24, 1280, 1024)
    }

    #[test]
    fn the_board_set_names_the_product_and_the_mismatching_ones_are_unspecified() {
        let r = |b| Report { text_messages: 0, board_set: b, managed: (0, 0), depth_class: 0 };
        assert_eq!((r(5).kind(), r(6).kind(), r(2).kind(), r(0).kind()), (Kind::Ir3, Kind::Ir4, Kind::Reality, Kind::Unspecified));
    }

    #[test]
    fn a_display_id_entry_is_the_base_the_planes_and_the_two_flags() {
        assert_eq!(did_word(0x2c00, 8, false, true), 0x16_003c, "display ID 0's word");
        assert_eq!(did_word(0x2d00, 8, false, true), 0x16_803c);
        assert_eq!(did_word(0x3800, 12, false, true), 0x1c_005c);
        assert_eq!(did_word(0x5800, 12, false, true), 0x2c_005c);
        assert_eq!(did_word(0, 16, true, true), 0x7e, "the 16-plane grey luminance entry");
        assert_eq!(did_word(0x2a00, 8, false, false), 0x15_0038);
        assert_eq!(did_word(0x2b00, 8, false, false), 0x15_8038);
    }

    #[test]
    fn the_replay_holds_the_ids_the_server_loads_and_nothing_for_the_zero_ones() {
        let e = did_entries();
        assert_eq!(e.iter().filter(|e| e.1 != 0).count(), 13, "ids 0 to 9, 63, 64 and 65");
        assert!(e.iter().all(|e| e.0 != DESKTOP_DID || e.1 == 0), "the desktop's ID has no colour map");
        assert!(e.iter().find(|e| e.0 == DESKTOP_DID).is_some_and(|e| e.2 == Some(0)), "its mode byte is the 24-bit RGB one");
        assert_eq!(e.iter().find(|e| e.0 == 63), Some(&(63, 0x14_0808, Some(1))));
    }

    #[test]
    fn the_start_up_runs_in_order_and_reports_what_the_configuration_says() {
        let (r, m) = rig();
        let mut c = chip(Dev { mbox: VecDeque::from([0, b'o' as u32, b'k' as u32, 0]), status: VecDeque::from([1 << 4, 1 << 4, 1 << 4, 1 << 4, 0]), cmd: Vec::new(), rdata: m.desktop_rdata.va() as *mut u32, config_board_set: 5, answers: true });
        let rep = run(&mut c, &pipe(), &m, 1280, 1024, WAIT, WAIT).unwrap();
        assert_eq!(rep, Report { text_messages: 1, board_set: 5, managed: (1280, 1024), depth_class: 2 });
        assert_eq!(rep.kind(), Kind::Ir3);
        let tokens: Vec<u32> = c.io.cmd.iter().copied().filter(|w| [t::PIPE_SET_UP, t::CONTEXT_INITIALISE, t::SET_UP_OUTPUT_DMA_HOST_READ, GETCONFIG, t::WINDOW_SYSTEM_CONTEXT_INITIALISE, t::LOAD_COLOUR_MAP_ENTRIES].contains(w)).collect();
        assert_eq!(tokens, [t::PIPE_SET_UP, t::CONTEXT_INITIALISE, t::SET_UP_OUTPUT_DMA_HOST_READ, GETCONFIG, t::WINDOW_SYSTEM_CONTEXT_INITIALISE, t::LOAD_COLOUR_MAP_ENTRIES]);
        // the packets' words: the event page's pair and length, the desktop's save area, its return page, the screen
        let words = &c.io.cmd;
        let at = |tok| words.iter().position(|&w| w == tok).unwrap();
        assert_eq!(words[at(t::PIPE_SET_UP) + 1..][..3], [m.event_addr.hi, m.event_addr.lo, 0x4000]);
        assert_eq!(words[at(t::CONTEXT_INITIALISE) + 1..][..3], [m.desktop.save.hi, m.desktop.save.lo, 0x1_0000]);
        assert_eq!(words[at(t::SET_UP_OUTPUT_DMA_HOST_READ) + 1..][..3], [m.desktop.rdata.hi, m.desktop.rdata.lo, 0x4000]);
        assert_eq!(words[at(t::WINDOW_SYSTEM_CONTEXT_INITIALISE) + 1..][..3], [1280, 1024, 2]);
        assert_eq!(words[at(t::LOAD_COLOUR_MAP_ENTRIES) + 1..][..3], [0x2c00, 1, 0]);
        drop(r);
    }

    #[test]
    fn a_pipe_that_never_answers_the_configuration_fails_the_start_up_there() {
        let (_r, m) = rig();
        let mut c = chip(Dev { mbox: VecDeque::new(), status: VecDeque::new(), cmd: Vec::new(), rdata: m.desktop_rdata.va() as *mut u32, config_board_set: 5, answers: false });
        assert_eq!(run(&mut c, &pipe(), &m, 1280, 1024, WAIT, WAIT), Err(Fail::NoReply("GETCONFIG")));
        assert!(!c.io.cmd.contains(&t::WINDOW_SYSTEM_CONTEXT_INITIALISE), "nothing follows a request that was not answered");
    }

    #[test]
    fn the_desktop_gets_its_own_id_painted_over_the_screen() {
        let (_r, _m) = rig();
        let mut c = chip(Dev { mbox: VecDeque::new(), status: VecDeque::new(), cmd: Vec::new(), rdata: core::ptr::null_mut(), config_board_set: 0, answers: false });
        paint_desktop(&mut c, 1280, 1024).unwrap();
        let w = &c.io.cmd;
        assert_eq!(w[..4], [tk::DISPMODE, 0, DESKTOP_DID, 0]);
        assert_eq!(w[4..10], tk::loadclip(0, 0, 1280, 1024));
        assert_eq!(w[w.len() - 3..], tk::fill_box(0, 0, 1280, 1024));
    }
}
