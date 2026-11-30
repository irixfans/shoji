//! The key wait, the address text, the line reader and the tab pane against answers recorded from SGI's
//! routines under Unicorn (tests/record/text_prompts_calls.py): the calls each makes in order, what it
//! returns and the bytes it changes. The tab drawing needs the user's firmware segment, so the steps that
//! draw skip without one.

use crate::gui_toolkit::device::{Blit, Pen};
use crate::text_prompts::*;
use crate::text_prompts_panes::*;
use crate::text_prompts_regs::*;
use std::collections::VecDeque;

const FIXTURE: &str = include_str!("../tests/text_prompts_calls_stock.txt");

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return vec![];
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A fixture line's fields: what ran, the answer, the calls made and the bytes changed.
fn fields(line: &str) -> (Vec<&str>, &str, Vec<&str>, &str) {
    let parts: Vec<&str> = line.split(" | ").collect();
    let events = if parts[2] == "-" { vec![] } else { parts[2].split(';').collect() };
    (parts[0].split(' ').collect(), parts[1].strip_prefix("ret ").unwrap(), events, parts[3])
}

fn lines(kind: &str) -> impl Iterator<Item = &'static str> + '_ {
    FIXTURE.lines().filter(move |l| l.starts_with(kind))
}

/// The clock and the console descriptor, answering from scripts.
struct Keys {
    clock: u32,
    step: u32,
    status: VecDeque<u32>,
    reads: VecDeque<(u32, u8)>,
    log: Vec<String>,
}

impl KeyInput for Keys {
    fn now(&mut self) -> u32 {
        self.log.push("now".into());
        let t = self.clock;
        self.clock = self.clock.wrapping_add(self.step);
        t
    }
    fn ready(&mut self) -> bool {
        self.log.push("status 0".into());
        self.status.pop_front().unwrap() == 0
    }
    fn read_byte(&mut self) -> Option<u8> {
        self.log.push("read 0 1".into());
        let (status, byte) = self.reads.pop_front().unwrap();
        (status == 0).then_some(byte)
    }
}

/// A console that never has a key, a clock that ticks per read, and a count of idle calls.
struct Idle {
    clock: u32,
    polls: u32,
    idles: u32,
}

impl KeyInput for Idle {
    fn now(&mut self) -> u32 {
        self.clock += 1;
        self.clock
    }
    fn ready(&mut self) -> bool {
        self.polls += 1;
        false
    }
    fn read_byte(&mut self) -> Option<u8> {
        None
    }
    fn idle(&mut self) {
        self.idles += 1;
    }
}

#[test]
fn the_key_wait_calls_idle_once_per_poll_and_not_after_it_ends() {
    let mut io = Idle { clock: 0, polls: 0, idles: 0 };
    assert_eq!(poll_key(&mut io, 0, 5, core::ptr::null(), core::ptr::null()), KEY_TIMEOUT);
    assert!(io.polls > 1 && io.idles == io.polls);
    let mut done = Idle { clock: 9, polls: 0, idles: 0 };
    assert_eq!(poll_key(&mut done, 0, 5, core::ptr::null(), core::ptr::null()), KEY_TIMEOUT);
    assert_eq!(done.idles, 0);
}

fn script<'a>(token: &'a str, key: &str) -> Vec<&'a str> {
    match token.strip_prefix(key).unwrap() {
        "-" => vec![],
        s => s.split(',').collect(),
    }
}

#[test]
fn the_key_wait_polls_as_the_stock_routine_does() {
    let mut n = 0;
    for line in lines("wait ") {
        let (head, ret, events, _) = fields(line);
        let strings: Vec<Option<Vec<u8>>> = head[2..4].iter().map(|s| (*s != "null").then(|| [unhex(s), vec![0]].concat())).collect();
        let pointer = |i: usize| strings[i].as_ref().map_or(core::ptr::null(), |v| v.as_ptr());
        let (start, step) = head[4].strip_prefix("clock=").unwrap().split_once(',').unwrap();
        let mut keys = Keys {
            clock: start.parse().unwrap(),
            step: step.parse().unwrap(),
            status: script(head[6], "st=").iter().map(|s| s.parse().unwrap()).chain([1; 4]).collect(),
            reads: script(head[7], "rd=")
                .iter()
                .map(|s| {
                    let (st, b) = s.split_once(':').unwrap();
                    (st.parse().unwrap(), u8::from_str_radix(b, 16).unwrap())
                })
                .collect(),
            log: vec![],
        };
        let around = ["signal 2 81042a0c", "setjmp 81072d40"];
        if head[5] == "jmp=1" {
            assert_eq!(events, ["now", around[0], around[1], "signal 2 81234560"], "{line}");
            assert_eq!(ret, "0");
            n += 1;
            continue;
        }
        let start = keys.now();
        let answer = poll_key(&mut keys, start, head[1].parse().unwrap(), pointer(0), pointer(1));
        assert_eq!(format!("{answer:x}"), ret, "{line}");
        let want: Vec<&str> = events.iter().copied().filter(|e| !e.starts_with("signal ") && !e.starts_with("setjmp ")).collect();
        assert_eq!(&events[1..3], around, "{line}");
        assert_eq!(events.last(), Some(&"signal 2 81234560"), "{line}");
        assert_eq!(keys.log, want, "{line}");
        n += 1;
    }
    assert_eq!(n, 17);
}

#[test]
fn addresses_print_as_the_stock_routine_prints_them() {
    let mut n = 0;
    for line in lines("addr ") {
        let (head, ret, _, _) = fields(line);
        let mut out = [0xaau8; ADDRESS_TEXT_SIZE];
        dotted_quad(u32::from_str_radix(head[1], 16).unwrap(), &mut out);
        let text: Vec<u8> = out.iter().copied().take_while(|b| *b != 0).collect();
        assert_eq!(hex(&text), ret, "{line}");
        n += 1;
    }
    assert_eq!(n, 10);
}

struct Console {
    chars: VecDeque<i32>,
    log: Vec<String>,
}

impl LineConsole for Console {
    fn show_cursor(&mut self) {
        self.log.push("cursor".into());
    }
    fn getchar(&mut self) -> i32 {
        self.log.push("getchar".into());
        self.chars.pop_front().unwrap()
    }
    fn putchar(&mut self, c: u32) {
        self.log.push(format!("putc {c}"));
    }
    fn abort(&mut self) {
        self.log.push("longjmp 810720e0 1".into());
    }
}

/// The runs of bytes that differ between two copies of a buffer, written as the recorder writes them.
fn runs(name: &str, was: &[u8], now: &[u8]) -> String {
    let mut out = vec![];
    let mut i = 0;
    while i < was.len() {
        if now[i] != was[i] {
            let j = (i..was.len()).find(|&j| now[j] == was[j]).unwrap_or(was.len());
            out.push(format!("{name}+{i:x}={}", hex(&now[i..j])));
            i = j;
        } else {
            i += 1;
        }
    }
    if out.is_empty() { "-".into() } else { out.join(",") }
}

#[test]
fn a_line_reads_as_the_stock_routine_reads_it() {
    let mut n = 0;
    for line in lines("line ") {
        let (head, ret, events, diff) = fields(line);
        let chars: Vec<i32> = head[2].split(',').map(|c| c.parse().unwrap()).chain([10; 4]).collect();
        let mut con = Console { chars: chars.into(), log: vec![] };
        let mut buf = [0xaau8; 0x100];
        let answer = read_line(&mut con, buf.as_mut_ptr());
        if ret != "-" {
            assert_eq!(format!("{answer:x}"), ret, "{line}");
        }
        assert_eq!(con.log, events, "{line}");
        assert_eq!(runs("line", &[0xaa; 0x100], &buf), diff, "{line}");
        n += 1;
    }
    assert_eq!(n, 17);
}

const HEAP: u32 = 0x8062_0000;
const HEAP_SIZE: usize = 0x1000;
const LABEL: u32 = 0x8061_1000;
const PARENT_AREA: u32 = 0x8061_0000;

/// Memory, heap and window list as the pane routines see them, with a log of the calls.
struct Screen {
    regions: Vec<(u32, Vec<u8>)>,
    next: u32,
    log: Vec<String>,
    shift: usize,
}

impl Screen {
    fn new() -> Self {
        let shift = (crate::assets::at(TAB_BODY) as usize).wrapping_sub(TAB_BODY as usize);
        Screen { regions: vec![(HEAP, vec![0; HEAP_SIZE]), (LABEL, vec![0; 0x100]), (PARENT_AREA, vec![0; 0x100])], next: HEAP, log: vec![], shift }
    }
    fn at(&self, a: u32, n: u32) -> (usize, usize) {
        let i = self.regions.iter().position(|(base, bytes)| a >= *base && a + n <= base + bytes.len() as u32);
        let i = i.unwrap_or_else(|| panic!("address {a:#x} is outside the model"));
        (i, (a - self.regions[i].0) as usize)
    }
    fn get(&self, a: u32, n: usize) -> u32 {
        let (i, o) = self.at(a, n as u32);
        self.regions[i].1[o..o + n].iter().fold(0, |v, &b| v << 8 | u32::from(b))
    }
    fn put(&mut self, a: u32, n: usize, v: u32) {
        let (i, o) = self.at(a, n as u32);
        for k in 0..n {
            self.regions[i].1[o + k] = (v >> (8 * (n - 1 - k))) as u8;
        }
    }
    fn heap(&self) -> Vec<u8> {
        self.regions[0].1.clone()
    }
}

impl Pen for Screen {
    fn colour(&mut self, index: u32) {
        self.log.push(format!("c {index}"));
    }
    fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        self.log.push(format!("f {x0} {y0} {x1} {y1}"));
    }
    fn move_to(&mut self, x: i32, y: i32) {
        self.log.push(format!("m {x} {y}"));
    }
    fn blit(&mut self, b: &Blit) {
        let data = b.data.wrapping_sub(self.shift);
        self.log.push(format!("b {data:#x} {} {} {} {} {} {}", b.width, b.height, b.x, b.y, b.advance, b.stride));
    }
}

impl Panes for Screen {
    fn r8(&self, a: u32) -> u8 {
        self.get(a, 1) as u8
    }
    fn r16(&self, a: u32) -> u16 {
        self.get(a, 2) as u16
    }
    fn r32(&self, a: u32) -> u32 {
        self.get(a, 4)
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.put(a, 1, u32::from(v));
    }
    fn w16(&mut self, a: u32, v: u16) {
        self.put(a, 2, u32::from(v));
    }
    fn w32(&mut self, a: u32, v: u32) {
        self.put(a, 4, v);
    }
    fn alloc(&mut self, size: u32) -> u32 {
        self.log.push(format!("alloc {size}"));
        let p = self.next;
        self.next = (p + size + 7) & !7;
        p
    }
    fn free(&mut self, p: u32) {
        self.log.push(format!("free {p:x}"));
    }
    fn link(&mut self, w: u32) {
        self.log.push(format!("link {w:x}"));
    }
    fn take_down(&mut self, w: u32) {
        self.log.push(format!("down {w:x}"));
    }
    fn grey(&mut self, w: u32) {
        self.log.push(format!("grey {w:x}"));
    }
    fn label(&mut self, text: u32, style: u32, limit: i32) {
        self.log.push(format!("text {text:x} {style} {limit}"));
    }
    fn pane_handler(&self) -> u32 {
        0x8104_2d40
    }
    fn tab_handler(&self) -> u32 {
        0x8104_2da0
    }
}

#[test]
fn a_pane_behaves_as_the_stock_routines_do() {
    let mut screen = Screen::new();
    let mut was = screen.heap();
    let (mut n, mut skipped) = (0, 0);
    for line in lines("pane ") {
        let (head, ret, events, diff) = fields(line);
        let h = |i: usize| u32::from_str_radix(head[i], 16).unwrap();
        let d = |i: usize| head[i].parse::<i32>().unwrap();
        if head[1] == "new" {
            screen = Screen::new();
            was = screen.heap();
        }
        let draws = events.iter().any(|e| e.starts_with("b 0x"));
        if draws && !crate::assets::PRESENT {
            // The tab bitmaps come from the user's segment: take the stock bytes and go on.
            for run in diff.split(',').filter(|r| *r != "-") {
                let (at, bytes) = run.strip_prefix("heap+").unwrap().split_once('=').unwrap();
                for (k, b) in unhex(bytes).into_iter().enumerate() {
                    screen.w8(HEAP + u32::from_str_radix(at, 16).unwrap() + k as u32, b);
                }
            }
            was = screen.heap();
            skipped += 1;
            continue;
        }
        screen.log.clear();
        let answer = match head[1] {
            "new" => Some(new_pane(&mut screen, d(2) as u32, d(3) as u32, d(4) as u32, d(5) as u32)),
            "add" => {
                for (k, b) in unhex(head[3]).into_iter().chain([0]).enumerate() {
                    screen.w8(LABEL + k as u32, b);
                }
                Some(add_tab(&mut screen, h(2), LABEL, d(4) as u32))
            }
            "current" => Some(current_tab(&screen, h(2))),
            "select" => Some(select_tab(&mut screen, h(2), d(3))),
            "draw" => {
                draw_pane(&mut screen, h(2));
                None
            }
            "clear" => {
                clear_tabs(&mut screen, h(2));
                None
            }
            "event-tab" => {
                tab_event(&mut screen, h(2), h(3));
                None
            }
            "event-pane" => {
                pane_event(&mut screen, h(2), h(3));
                None
            }
            "parent" => {
                screen.w32(h(2) + W_PARENT, h(3));
                None
            }
            other => panic!("unknown step {other}"),
        };
        match answer {
            Some(a) => assert_eq!(format!("{a:x}"), ret, "{line}"),
            None => assert_eq!(ret, "-", "{line}"),
        }
        assert_eq!(screen.log, events, "{line}");
        let now = screen.heap();
        if head[1] != "parent" {
            assert_eq!(runs("heap", &was, &now), diff, "{line}");
        }
        was = now;
        n += 1;
    }
    assert_eq!(n + skipped, 41);
    assert_eq!(skipped == 0, crate::assets::PRESENT);
}
