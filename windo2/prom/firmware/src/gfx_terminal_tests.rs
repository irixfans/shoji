//! The terminal against answers recorded from SGI's routines under Unicorn (tests/record/gfxterm.py):
//! the order and arguments of the display and toolkit calls, and the display record afterwards.

use super::*;
use std::collections::HashMap;

const FIXTURE: &str = include_str!("../tests/gfx_terminal_stock.txt");
const RECORD: u32 = 0x8106_fd70;
const BUFFER: u32 = 0x8061_0000;
const FONTS_AT: u32 = 0x8107_17d8;
const CALLBACK: u32 = 0x8103_0b70;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

/// The machine as the terminal sees it: the regions the recorded runs touch, and a log of the calls.
struct Model {
    regions: Vec<(u32, Vec<u8>)>,
    first_start: bool,
    pagecolor: Option<String>,
    tk: HashMap<String, u32>,
    log: Vec<String>,
}

impl Model {
    fn new() -> Self {
        let mut ops = Vec::new();
        for slot in 0..10u32 {
            ops.extend_from_slice(&(0x8060_2000 + 0x10 * slot).to_be_bytes());
        }
        Model {
            regions: vec![
                (RECORD, vec![0; SIZE as usize]),
                (BUFFER, vec![0; 0x1000]),
                (FONTS_AT, vec![0; 0x48]),
                (0x8060_1000, ops),
            ],
            first_start: false,
            pagecolor: None,
            tk: HashMap::new(),
            log: Vec::new(),
        }
    }
    fn at(&self, a: u32, n: u32) -> (usize, usize) {
        for (i, (base, bytes)) in self.regions.iter().enumerate() {
            if a >= *base && a + n <= base + bytes.len() as u32 {
                return (i, (a - base) as usize);
            }
        }
        panic!("address {a:#x} is outside the model");
    }
    fn get(&self, a: u32, n: usize) -> u64 {
        let (i, o) = self.at(a, n as u32);
        self.regions[i].1[o..o + n].iter().fold(0, |v, &b| v << 8 | u64::from(b))
    }
    fn put(&mut self, a: u32, n: usize, v: u64) {
        let (i, o) = self.at(a, n as u32);
        for k in 0..n {
            self.regions[i].1[o + k] = (v >> (8 * (n - 1 - k))) as u8;
        }
    }
}

impl Hw for Model {
    fn r8(&self, a: u32) -> u8 {
        self.get(a, 1) as u8
    }
    fn r16(&self, a: u32) -> u16 {
        self.get(a, 2) as u16
    }
    fn r32(&self, a: u32) -> u32 {
        self.get(a, 4) as u32
    }
    fn w8(&mut self, a: u32, v: u8) {
        self.put(a, 1, u64::from(v));
    }
    fn w16(&mut self, a: u32, v: u16) {
        self.put(a, 2, u64::from(v));
    }
    fn w32(&mut self, a: u32, v: u32) {
        self.put(a, 4, u64::from(v));
    }
    fn display(&self) -> u32 {
        RECORD
    }
    fn first_start(&self) -> bool {
        self.first_start
    }
    fn caption(&self) -> u32 {
        self.r32(0x8107_1808)
    }
    fn jump_buffer(&self) -> u32 {
        self.r32(0x8107_180c)
    }
    fn writes_suppressed(&self) -> bool {
        self.r32(0x8107_1810) != 0
    }
    fn asset(&self, addr: u32) -> u32 {
        addr
    }
    fn font_table(&self) -> u32 {
        FONTS_AT
    }
    fn redraw_callback(&self) -> u32 {
        CALLBACK
    }
    fn page_color(&mut self) -> Option<[u32; 3]> {
        let text = self.pagecolor.clone()?;
        let mut b = text.into_bytes();
        b.resize(8, 0);
        let h = crate::gfx_crm_driver::hex_byte;
        Some([h(b[0], b[1]), h(b[2], b[3]), h(b[4], b[5])])
    }
    fn ops(&mut self, _d: u32, slot: u32, args: &[u32]) {
        let args: Vec<String> = args.iter().map(|a| format!("{a:x}")).collect();
        self.log.push(format!("ops {slot} {}", args.join(" ")));
    }
    fn ext(&mut self, call: Ext, args: &[u32]) -> u32 {
        // The recorder logs the first argument only; the caption passed after it is not in the fixture.
        let args = if matches!(call, Ext::WindowAttach) { &args[..1] } else { args };
        let args: Vec<String> = args.iter().map(|a| format!("{a:x}")).collect();
        self.log.push(format!("ext {call:?} {}", args.join(" ")).trim_end().to_string());
        self.tk.get(&format!("{call:?}")).copied().unwrap_or(0)
    }
}

struct Scenario {
    name: String,
    model: Model,
    steps: Vec<Vec<String>>,
    log: Vec<String>,
    log_count: usize,
    log_crc: u32,
    head: Vec<u8>,
    record_crc: u32,
}

fn parse() -> Vec<Scenario> {
    let mut out = Vec::new();
    let mut cur: Option<Scenario> = None;
    for line in FIXTURE.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "scenario" => {
                cur = Some(Scenario {
                    name: f[1].to_string(),
                    model: Model::new(),
                    steps: Vec::new(),
                    log: Vec::new(),
                    log_count: 0,
                    log_crc: 0,
                    head: Vec::new(),
                    record_crc: 0,
                });
                let m = &mut cur.as_mut().unwrap().model;
                m.put(RECORD, 4, 0x8060_1000);
            }
            "end" => out.push(cur.take().unwrap()),
            kw => {
                let s = cur.as_mut().unwrap();
                match kw {
                    "first_start" => s.model.first_start = f[1] == "1",
                    "pagecolor" => s.model.pagecolor = Some(f[1].to_string()),
                    "tk" => {
                        s.model.tk.insert(f[1].to_string(), f[2].parse().unwrap());
                    }
                    "setup" => {
                        let (a, bytes) = (u32::from_str_radix(f[1], 16).unwrap(), hex(f[2]));
                        for (i, b) in bytes.iter().enumerate() {
                            s.model.put(a + i as u32, 1, u64::from(*b));
                        }
                    }
                    "call" | "write" => s.steps.push(f.iter().map(|x| x.to_string()).collect()),
                    "log" => s.log.push(line[4..].to_string()),
                    "log_count" => s.log_count = f[1].parse().unwrap(),
                    "log_crc" => s.log_crc = u32::from_str_radix(f[1], 16).unwrap(),
                    "head" => s.head = hex(f[1]),
                    "record_crc" => s.record_crc = u32::from_str_radix(f[1], 16).unwrap(),
                    _ => panic!("fixture line {line:?}"),
                }
            }
        }
    }
    out
}

fn run(s: &mut Scenario) {
    let m = &mut s.model;
    for step in &s.steps {
        let arg = |i: usize| u32::from_str_radix(&step[i], 16).unwrap();
        match (step[0].as_str(), step.get(1).map(|x| x.as_str())) {
            ("write", _) => {
                let bytes = hex(step.get(1).map_or("", |x| x));
                for (i, b) in bytes.iter().enumerate() {
                    m.w8(BUFFER + i as u32, *b);
                }
                m.w8(BUFFER + bytes.len() as u32, 0);
                write(m, BUFFER, bytes.len() as i32);
            }
            ("call", Some("init_terminal")) => init_terminal(m),
            ("call", Some("init_fonts")) => init_fonts(m),
            ("call", Some("init_geometry")) => init_geometry(m, arg(2)),
            ("call", Some("refresh")) => refresh(m, arg(2)),
            ("call", Some("init_colormap")) => init_colormap(m, arg(2)),
            ("call", Some("select_mode")) => select_mode(m, arg(2), arg(3)),
            ("call", Some("draw_console_window")) => draw_console_window(m, arg(2), arg(3), arg(4)),
            ("call", Some("window_redraw")) => window_redraw(m, arg(3)),
            _ => panic!("step {step:?}"),
        }
    }
}

#[test]
fn the_terminal_matches_the_stock_routines() {
    let mut bad = Vec::new();
    let scenarios = parse();
    assert!(scenarios.len() > 30);
    for mut s in scenarios {
        run(&mut s);
        let log = s.model.log.join("\n");
        let record = &s.model.regions[0].1;
        let mut why = Vec::new();
        if !s.log.is_empty() && s.log != s.model.log {
            why.push(format!("log differs: first at {:?}", s.log.iter().zip(&s.model.log).position(|(a, b)| a != b)));
        }
        if s.model.log.len() != s.log_count || crc32(log.as_bytes()) != s.log_crc {
            why.push(format!("call log: {} lines, crc {:08x}; stock {} lines, crc {:08x}", s.model.log.len(), crc32(log.as_bytes()), s.log_count, s.log_crc));
        }
        if record[..s.head.len()] != s.head[..] {
            let at = (0..s.head.len()).find(|&i| record[i] != s.head[i]).unwrap();
            why.push(format!("record byte {at:#x}: {:#x}, stock {:#x}", record[at], s.head[at]));
        }
        if crc32(record) != s.record_crc {
            why.push(format!("record crc {:08x}, stock {:08x}", crc32(record), s.record_crc));
        }
        if !why.is_empty() {
            bad.push(format!("{}: {}", s.name, why.join("; ")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
