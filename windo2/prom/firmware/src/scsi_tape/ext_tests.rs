//! Stand-ins for what the tape driver calls outside itself, for host tests: each logs its
//! call and answers from the script the test loaded (see the recorder, tests/record/scsi_tape_stock.py).

use super::SCSI_ERROR;
use crate::config_tree_core::ext::{get_cstr, r32, r8, w32, w8};
use crate::scsi_tape_regs::*;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};

const HEAP: u32 = 0x8090_0000;
const SUB_BASE: u32 = 0x80a0_0000;
const WORDS_AT: u32 = 0x80b0_0000;

/// What the adapter driver answers to one command.
pub struct Response {
    pub adapter_error: u32,
    pub status: u32,
    pub residue: Option<u32>,
    pub data: Vec<u8>,
}

#[derive(Default)]
struct Script {
    log: Vec<String>,
    responses: HashMap<u32, VecDeque<Response>>,
    sub_addresses: VecDeque<u32>,
    subs_made: u32,
    heap: u32,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script { heap: HEAP, ..Script::default() }));

fn with<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

fn log(line: String) {
    with(|s| s.log.push(line));
}

pub fn reset() {
    SCRIPT.with(|s| *s.borrow_mut() = Script { heap: HEAP, ..Script::default() });
}

/// The adapter's answers to commands with code `op`, in order; the default is success.
pub fn push_response(op: u32, r: Response) {
    with(|s| s.responses.entry(op).or_default().push_back(r));
}

pub fn note(line: String) {
    log(line);
}

/// The next sub-channel address to hand out; 0 makes the allocation fail.
pub fn push_sub_address(a: u32) {
    with(|s| s.sub_addresses.push_back(a));
}

pub fn take_log() -> Vec<String> {
    with(|s| std::mem::take(&mut s.log))
}

fn hex(bytes: impl Iterator<Item = u32>) -> String {
    bytes.map(|b| format!("{b:02x}")).collect()
}

pub fn doscsi(sub: u32) {
    let req = r32(sub + S_REQUEST);
    let unit = r32(sub + S_UNIT);
    log(format!(
        "doscsi cdb={} cmdlen={} len={:x} flags={:x} timeout={:x}",
        hex((0..12).map(|i| r8(unit + i))),
        r32(sub + S_COMMAND_LEN),
        r32(req + R_LENGTH),
        r32(req + R_FLAGS),
        r32(sub + S_TIMEOUT)
    ));
    let op = r8(unit);
    let r = with(|s| s.responses.get_mut(&op).and_then(VecDeque::pop_front))
        .unwrap_or(Response { adapter_error: 0, status: 0, residue: None, data: vec![] });
    w32(sub + S_ADAPTER_ERROR, r.adapter_error);
    w8(sub + S_STATUS, r.status);
    for (i, b) in r.data.iter().enumerate() {
        w8(r32(req + R_BUFFER) + i as u32, u32::from(*b));
    }
    if let Some(v) = r.residue {
        w32(req + R_RESIDUAL, v);
    }
}

pub fn alloc_subchannel(adapter: u32, target: u32) -> u32 {
    log(format!("alloc_sub {adapter} {target}"));
    with(|s| {
        s.subs_made += 1;
        s.sub_addresses.pop_front().unwrap_or(SUB_BASE + 0x100 * s.subs_made)
    })
}

pub fn free_subchannel(sub: u32) {
    log(format!("free_sub {sub:x}"));
}

pub fn set_sub_flag(sub: u32, on: u32) {
    log(format!("sub_flag {sub:x} {on}"));
}

/// The SCSI layer's completion: the request's error becomes the last error.
pub fn request_done(req: u32) {
    let name = if req == crate::config_tree_core::ext::addr_of_static(&super::IO_REQUEST) { "IOREQ".into() } else { format!("{req:x}") };
    log(format!("done {name} flags={:x} status={:x}", r32(req + R_FLAGS), r8(req + R_STATUS)));
    if r32(req + R_FLAGS) & RF_FAILED != 0 {
        let status = r8(req + R_STATUS);
        *SCSI_ERROR.get() = if status == 0 { 8 } else { status };
    }
    w32(req + R_FLAGS, r32(req + R_FLAGS) | 2);
}

pub fn delay_ms(ms: u32) {
    log(format!("delay {ms}"));
}

pub fn cache_flush(buf: u32, len: u32) {
    log(format!("flush {buf:x} {len:x}"));
}

fn alloc(kind: &str, n: u32) -> u32 {
    let a = with(|s| {
        let a = s.heap;
        s.heap += (n + 7) & !7;
        a
    });
    log(format!("{kind} {n:x} -> {a:x}"));
    a
}

pub fn calloc(n: u32) -> u32 {
    alloc("calloc", n)
}

pub fn malloc(n: u32) -> u32 {
    alloc("malloc", n)
}

pub fn malloc_aligned_dma(n: u32) -> u32 {
    alloc("malloc_aligned", n)
}

pub fn free(a: u32) {
    log(format!("free {a:x}"));
}

/// Where stock keeps the constant text and tables the driver names by address.
fn stock_address(s: &[u8]) -> u32 {
    const KNOWN: [(&[u8], u32); 8] = [
        (b"tape mode\0", 0x8105_246c),
        (b"media\0", 0x8105_2478),
        (&[0x00], 0x8105_0f00),
        (&[0x00, 0x10, 0x10, 0x80, 0x00, 0x00, 0x08, 0x08, 0x00, 0x04, 0x00, 0x00], 0x8105_0f04),
        (&[0x0e], 0x8105_0f10),
        (&[0x20, 0x04, 0x0e, 0x00, 0x80, 0x07], 0x8105_0f14),
        (b"NOTICE: SCSI tape #%d,%d \0", 0x8105_26f4),
        (b"had %d recoverable errors\n\0", 0x8105_2410),
    ];
    if let Some((_, a)) = KNOWN.iter().find(|(k, _)| *k == s) {
        return *a;
    }
    const KEYS: [&str; 16] = [
        "No sense", "Recovered Error", "Drive not ready", "Media error", "Unrecoverable device error",
        "Illegal request", "Unit Attention", "Data protect error", "Unexpected blank media",
        "Vendor Unique error", "Copy Aborted", "Aborted command", "Search data successful",
        "Volume overflow", "Reserved (0xE)", "Reserved (0xF)",
    ];
    const KEY_AT: [u32; 16] = [
        0x8104e580, 0x8104e58c, 0x8104e59c, 0x8104e5ac, 0x8104e5b8, 0x8104e5d4, 0x8104e5e4, 0x8104e5f4, 0x8104e608,
        0x8104e620, 0x8104e634, 0x8104e644, 0x8104e654, 0x8104e66c, 0x8104e67c, 0x8104e68c,
    ];
    if let Some(i) = KEYS.iter().position(|k| s.strip_suffix(&[0]) == Some(k.as_bytes())) {
        return KEY_AT[i];
    }
    // Messages the notice routine prints sit at their own addresses; the test only needs
    // them distinct, so address them by a hash of the text.
    0x8200_0000 + (s.iter().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(*b))) & 0xffff) * 0x100
}

pub fn const_addr(s: &'static [u8]) -> u32 {
    let a = stock_address(s);
    for (i, b) in s.iter().enumerate() {
        w8(a + i as u32, u32::from(*b));
    }
    a
}

pub fn address_of(words: &[u32]) -> u32 {
    for (i, w) in words.iter().enumerate() {
        w32(WORDS_AT + 4 * i as u32, *w);
    }
    WORDS_AT
}

/// One message print: the words are the arguments the formatter would read.
pub fn print_words(fmt: u32, words: &[u32]) {
    let text = String::from_utf8_lossy(&get_cstr(fmt)).into_owned();
    if text.starts_with("NOTICE: SCSI tape") {
        log(format!("msg NOTICE {} {}", words[0], words[1]));
    } else {
        // Only the words the message reads mean anything: the rest are what stock left behind.
        let at = words[0];
        let shown: Vec<String> = (0..text.matches('%').count() as u32).map(|i| format!("{:x}", r32(at + 4 * i))).collect();
        log(format!("msg {} [{}]", text.replace('\n', "\\n"), shown.join(" ")));
    }
}
