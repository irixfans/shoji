//! Host-test world: sparse memory and a log of what the code did, in the recording's line format.

use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
pub struct World {
    mem: HashMap<u32, u8>,
    log: Vec<String>,
    next_node: u32,
    answers: HashMap<String, String>,
}

thread_local!(static WORLD: RefCell<World> = RefCell::new(World::default()));

pub fn reset() {
    WORLD.with(|w| *w.borrow_mut() = World { next_node: 0x8034_0000, ..World::default() });
}

/// Sets what the monitor's parsers answer: each key is a recorded call up to the arrow, each value what
/// follows it.
pub fn answers(answers: HashMap<String, String>) {
    WORLD.with(|w| w.borrow_mut().answers = answers);
}

pub fn poke(addr: u32, bytes: &[u8]) {
    WORLD.with(|w| {
        for (i, b) in bytes.iter().enumerate() {
            w.borrow_mut().mem.insert(physical(addr.wrapping_add(i as u32)), *b);
        }
    });
}

pub fn take_log() -> Vec<String> {
    WORLD.with(|w| std::mem::take(&mut w.borrow_mut().log))
}

fn log(line: String) {
    WORLD.with(|w| {
        let mut w = w.borrow_mut();
        match w.log.last_mut() {
            Some(last) if line.starts_with("C ") && last.starts_with("C ") => last.push_str(&line[1..]),
            _ => w.log.push(line),
        }
    });
}

/// Memory is keyed by physical address, so the cached and uncached views of it are one.
fn physical(a: u32) -> u32 {
    a & 0x1fff_ffff
}

fn peek(addr: u32, n: u32) -> Vec<u8> {
    WORLD.with(|w| (0..n).map(|i| w.borrow().mem.get(&physical(addr.wrapping_add(i))).copied().unwrap_or(0)).collect())
}

/// The windows whose loads and stores the recording keeps.
fn watched(a: u32) -> bool {
    (0x8030_0000..0x8050_0000).contains(&a) || (0xa030_0000..0xa050_0000).contains(&a) || (0xbfc0_0000..0xbfc8_0000).contains(&a)
}

fn load(a: u32, n: u32) -> u64 {
    if watched(a) {
        log(format!("L{n} {a:08x}"));
    }
    peek(a, n).iter().fold(0u64, |v, b| v << 8 | u64::from(*b))
}

fn store(a: u32, n: u32, v: u32) {
    if watched(a) {
        log(format!("S{n} {a:08x} {v:x}"));
    }
    poke(a, &(0..n).map(|i| (v >> (8 * (n - 1 - i))) as u8).collect::<Vec<_>>());
}

pub fn r8(a: u32) -> u8 {
    load(a, 1) as u8
}
pub fn r16(a: u32) -> u16 {
    load(a, 2) as u16
}
pub fn r32(a: u32) -> u32 {
    load(a, 4) as u32
}
pub fn r64(a: u32) -> u64 {
    load(a, 8)
}
pub fn w8(a: u32, v: u8) {
    store(a, 1, u32::from(v));
}
pub fn w16(a: u32, v: u16) {
    store(a, 2, u32::from(v));
}
pub fn w32(a: u32, v: u32) {
    store(a, 4, v);
}
pub fn flush(addr: u32, len: u32) {
    log(format!("F {addr:x} {len:x}"));
}
pub fn sync() {
    log("Y".into());
}

/// A byte string the way the recording writes it: printable characters as they are, a backslash
/// doubled and anything else as `\xNN`.
fn esc(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            b'\\' => "\\\\".to_string(),
            0x20..=0x7e => (b as char).to_string(),
            _ => format!("\\x{b:02x}"),
        })
        .collect()
}

fn cstr(s: &[u8]) -> &[u8] {
    &s[..s.iter().position(|&b| b == 0).unwrap_or(s.len())]
}

fn text_at(s: *const u8) -> Vec<u8> {
    unsafe { core::ffi::CStr::from_ptr(s.cast()) }.to_bytes().to_vec()
}

pub fn puts(s: &[u8]) {
    log(format!("U {}", esc(cstr(s))));
}
pub fn putchar(c: u32) {
    log(format!("C {:02x}", c & 0xff));
}
pub fn putc_control(c: u32) {
    log(format!("K {:02x}", c & 0xff));
}
pub fn print(fmt: &[u8]) {
    log(format!("P \"{}\"", esc(cstr(fmt))));
}
pub fn print_error(fmt: &[u8], name: &[u8]) {
    log(format!("P \"{}\" \"{}\"", esc(cstr(fmt)), esc(cstr(name))));
}
pub fn print_get(fmt: &[u8], width: u32, address: u64, value: u64) {
    log(format!("P \"{}\" {width:x} {address:016x} {value:016x}", esc(cstr(fmt))));
}
pub fn print_checksum(fmt: &[u8], sum: u32) {
    log(format!("P \"{}\" {sum:x}", esc(cstr(fmt))));
}

pub fn free(node: u32) {
    log(format!("R {node:08x}"));
}
pub fn alloc_node(bytes: u32) -> u32 {
    let node = WORLD.with(|w| {
        let mut w = w.borrow_mut();
        let node = w.next_node;
        w.next_node += (bytes + 7) & !7;
        node
    });
    log(format!("M {bytes:x} {node:08x}"));
    log(format!("Z {node:08x} {bytes:x}"));
    poke(node, &vec![0; bytes as usize]);
    node
}

pub fn strchr(s: *const u8, c: u8) -> *const u8 {
    text_at(s).iter().position(|&b| b == c).map_or(core::ptr::null(), |i| unsafe { s.add(i) })
}

/// Logs a parser call and returns what the recording says SGI's parser answered.
fn answer(head: String) -> Vec<String> {
    let reply = WORLD.with(|w| w.borrow().answers.get(&head).cloned());
    let reply = reply.unwrap_or_else(|| panic!("no recorded answer for {head}"));
    log(format!("{head} -> {reply}"));
    reply.split_whitespace().map(String::from).collect()
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap()
}

/// Where a parser left the text pointer: an offset from the start, or `-` for none.
fn end_of(offset: &str, start: *const u8) -> *const u8 {
    if offset == "-" { core::ptr::null() } else { unsafe { start.add(hex(offset) as usize) } }
}

pub fn strtoul(s: *const u8, out: &mut u32) -> *const u8 {
    let reply = answer(format!("A ulong \"{}\"", esc(&text_at(s))));
    *out = hex(&reply[1]);
    end_of(&reply[0], s)
}

pub fn parse_range(s: *const u8, width: u32, out: &mut [u32; 3]) -> bool {
    let reply = answer(format!("A range \"{}\" {width:x}", esc(&text_at(s))));
    if hex(&reply[0]) == 0 {
        return false;
    }
    for (o, r) in out.iter_mut().zip(&reply[1..]) {
        *o = hex(r);
    }
    true
}

pub fn parse_number64(s: *const u8, out: &mut [u32; 2]) -> *const u8 {
    let reply = answer(format!("A num64 \"{}\"", esc(&text_at(s))));
    out[0] = hex(&reply[1]);
    out[1] = hex(&reply[2]);
    end_of(&reply[0], s)
}

pub fn parse_key_list(rest: u32) -> crate::arcs_path_resolve::KeyList {
    let text = cstr(&peek(rest, 64)).to_vec();
    let reply = answer(format!("A keys \"{}\" 3", esc(&text)));
    let end = if reply[0] == "-" { 0 } else { rest + hex(&reply[0]) };
    crate::arcs_path_resolve::KeyList { end, keys: [hex(&reply[1]), hex(&reply[2]), hex(&reply[3])] }
}
