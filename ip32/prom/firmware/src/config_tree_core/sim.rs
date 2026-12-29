//! Host-test model of the RAM and the library routines the ARCS modules call, with a log of
//! what was asked of them.

use super::ext::CacheGeometry;
use crate::config_tree_core_regs::*;
use std::cell::RefCell;
use std::collections::HashMap;

type Function = Box<dyn FnMut(&[u32]) -> u32>;

#[derive(Default)]
pub struct World {
    pages: HashMap<u32, Box<[u8; 4096]>>,
    pub heap_next: u32,
    pub allocs: u32,
    /// Fail every allocation after this many.
    pub fail_after: Option<u32>,
    pub log: Vec<String>,
    strings: HashMap<usize, u32>,
    statics: HashMap<usize, u32>,
    strings_next: u32,
    functions: Vec<Option<Function>>,
    pub env: HashMap<Vec<u8>, u32>,
    pub geometry: CacheGeometry,
    pub prid: u32,
    pub memory_bytes: u32,
    pub pending_signals: Vec<u32>,
    /// Words written since `track_start`, with their value before the first write.
    tracked: Option<std::collections::BTreeMap<u32, u32>>,
}

thread_local!(static WORLD: RefCell<World> = RefCell::new(World::fresh()));

impl World {
    fn fresh() -> Self {
        World { heap_next: SIM_HEAP_BASE, strings_next: SIM_STRING_BASE, ..World::default() }
    }
}

pub fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

/// Start a test from empty RAM, an empty log and no registered functions.
pub fn reset() {
    with(|w| *w = World::fresh());
}

/// Take the log.
pub fn take_log() -> Vec<String> {
    with(|w| std::mem::take(&mut w.log))
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

fn phys(a: u32) -> u32 {
    a & SIM_PHYS_MASK
}

fn byte(w: &World, a: u32) -> u8 {
    let a = phys(a);
    w.pages.get(&(a >> 12)).map_or(0, |p| p[(a & 0xfff) as usize])
}

fn set_byte(w: &mut World, a: u32, v: u8) {
    if w.tracked.is_some() {
        let word = a & !3;
        if !w.tracked.as_ref().unwrap().contains_key(&word) {
            let old = (0..4).fold(0, |x, i| x << 8 | u32::from(byte(w, word + i)));
            w.tracked.as_mut().unwrap().insert(word, old);
        }
    }
    let a = phys(a);
    w.pages.entry(a >> 12).or_insert_with(|| Box::new([0; 4096]))[(a & 0xfff) as usize] = v;
}

/// Start recording which words change.
pub fn track_start() {
    with(|w| w.tracked = Some(Default::default()));
}

/// The words that now differ from when `track_start` ran, as (address, new value).
pub fn track_changes() -> Vec<(u32, u32)> {
    let old = with(|w| w.tracked.take().unwrap_or_default());
    old.into_iter().filter(|(a, was)| r32(*a) != *was).map(|(a, _)| (a, r32(a))).collect()
}

pub fn r8(a: u32) -> u32 {
    with(|w| u32::from(byte(w, a)))
}
pub fn r16(a: u32) -> u32 {
    with(|w| u32::from(byte(w, a)) << 8 | u32::from(byte(w, a + 1)))
}
pub fn r32(a: u32) -> u32 {
    with(|w| (0..4).fold(0, |v, i| v << 8 | u32::from(byte(w, a + i))))
}
pub fn r32_native(a: u32) -> u32 {
    r32(a)
}
pub fn w8(a: u32, v: u32) {
    with(|w| set_byte(w, a, v as u8))
}
pub fn w16(a: u32, v: u32) {
    with(|w| {
        set_byte(w, a, (v >> 8) as u8);
        set_byte(w, a + 1, v as u8);
    })
}
pub fn w32(a: u32, v: u32) {
    for i in 0..4 {
        w8(a + i, v >> (24 - 8 * i));
    }
}

/// Write a C string and return its address (`at`, or the next free string slot).
pub fn put_cstr(at: Option<u32>, s: &[u8]) -> u32 {
    let a = at.unwrap_or_else(|| {
        with(|w| {
            let a = w.strings_next;
            w.strings_next += (s.len() as u32 + 4) & !3;
            a
        })
    });
    for (i, b) in s.iter().enumerate() {
        w8(a + i as u32, u32::from(*b));
    }
    w8(a + s.len() as u32, 0);
    a
}

pub fn get_cstr(a: u32) -> Vec<u8> {
    let mut v = Vec::new();
    while r8(a + v.len() as u32) != 0 {
        v.push(r8(a + v.len() as u32) as u8);
    }
    v
}

/// A constant string or table (up to its end) copied into the model on first use. A C
/// string's terminator is part of the Rust literal.
pub fn static_addr(s: &'static [u8]) -> u32 {
    if let Some(a) = with(|w| w.strings.get(&(s.as_ptr() as usize)).copied()) {
        return a;
    }
    let a = put_cstr(None, s);
    with(|w| w.strings.insert(s.as_ptr() as usize, a));
    a
}

pub fn component_template(words: [u32; 9]) -> u32 {
    for (i, w) in words.into_iter().enumerate() {
        w32(SIM_TEMPLATE + 4 * i as u32, w);
    }
    SIM_TEMPLATE
}

pub fn malloc(n: u32) -> u32 {
    let a = with(|w| {
        w.allocs += 1;
        if w.fail_after.is_some_and(|k| w.allocs > k) {
            return 0;
        }
        let a = w.heap_next;
        w.heap_next += (n + 7) & !7;
        a
    });
    log(format!("malloc {n:#x} -> {a:#x}"));
    a
}
pub fn free(a: u32) {
    // Stock frees a processor node's identifier, which points at a constant string.
    if (SIM_STRING_BASE..SIM_STRING_BASE + 0x100000).contains(&a) {
        log("free <const>".into());
    } else {
        log(format!("free {a:#x}"));
    }
}
pub fn malloc_aligned_dma(n: u32) -> u32 {
    malloc(n)
}
pub fn free_dma(a: u32) {
    log(format!("free_dma {a:#x}"));
}

pub fn memmove(src: u32, dst: u32, n: u32) {
    let data: Vec<u32> = (0..n).map(|i| r8(src + i)).collect();
    for (i, b) in data.into_iter().enumerate() {
        w8(dst + i as u32, b);
    }
}
pub fn memset_zero(dst: u32, n: u32) {
    for i in 0..n {
        w8(dst + i, 0);
    }
}
pub fn strlen(s: u32) -> u32 {
    get_cstr(s).len() as u32
}
pub fn strncpy(dst: u32, src: u32, n: u32) {
    let mut ended = false;
    for i in 0..n {
        let c = if ended { 0 } else { r8(src + i) };
        ended |= c == 0;
        w8(dst + i, c);
    }
}
pub fn strcpy(dst: u32, src: u32) {
    let s = get_cstr(src);
    put_cstr(Some(dst), &s);
}
pub fn strcat(dst: u32, src: u32) {
    let end = dst + strlen(dst);
    strcpy(end, src);
}
pub fn strdup(s: u32) -> u32 {
    let a = malloc(strlen(s) + 1);
    if a != 0 {
        strcpy(a, s);
    }
    a
}
pub fn strcmp(a: u32, b: u32) -> i32 {
    strncmp(a, b, u32::MAX)
}
pub fn strncmp(a: u32, b: u32, n: u32) -> i32 {
    for i in 0..n {
        let (x, y) = (r8(a + i) as i32, r8(b + i) as i32);
        if x != y {
            return x - y;
        }
        if x == 0 {
            break;
        }
    }
    0
}
pub fn strchr(s: u32, c: u32) -> u32 {
    let mut p = s;
    loop {
        let x = r8(p);
        if x == c & 0xff {
            return p;
        }
        if x == 0 {
            return 0;
        }
        p += 1;
    }
}
pub fn is_digit(c: u32) -> bool {
    (u32::from(b'0')..=u32::from(b'9')).contains(&c)
}
/// Decimal, or hexadecimal after 0x.
pub fn strtoul_base(s: u32, out: u32) -> u32 {
    let (mut p, mut v, mut base) = (s, 0u32, 10);
    if r8(p) == u32::from(b'0') && matches!(r8(p + 1), 0x78 | 0x58) {
        (p, base) = (p + 2, 16);
    }
    while let Some(d) = char::from_u32(r8(p)).and_then(|c| c.to_digit(base)) {
        v = v.wrapping_mul(base).wrapping_add(d);
        p += 1;
    }
    w32(out, v);
    p
}
pub fn strtoul(s: u32) -> (u32, u32) {
    let scratch = SIM_STACK;
    let end = strtoul_base(s, scratch);
    (r32(scratch), end)
}
pub fn addr_of_static<T>(variable: &'static crate::rt::Global<T>) -> u32 {
    let key = variable.as_ptr() as usize;
    with(|w| {
        let next = SIM_STATIC_BASE + 64 * w.statics.len() as u32;
        *w.statics.entry(key).or_insert(next)
    })
}
pub fn with_stack_words<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
    for i in 0..N as u32 {
        w32(SIM_STACK + 4 * i, 0);
    }
    f(SIM_STACK)
}
pub fn add_64(a: u32, b: u32, out: u32) {
    let x = u64::from(r32(a)) << 32 | u64::from(r32(a + 4));
    let y = u64::from(r32(b)) << 32 | u64::from(r32(b + 4));
    let z = x.wrapping_add(y);
    w32(out, (z >> 32) as u32);
    w32(out + 4, z as u32);
}
pub fn add_32_to_64(v: u32, pair: u32) {
    let (hi, lo) = (r32(pair), r32(pair + 4));
    let z = (u64::from(hi) << 32 | u64::from(lo)).wrapping_add(u64::from(v));
    w32(pair, (z >> 32) as u32);
    w32(pair + 4, z as u32);
}

/// Register a function and get the address a table can hold for it.
pub fn register(f: impl FnMut(&[u32]) -> u32 + 'static) -> u32 {
    with(|w| {
        w.functions.push(Some(Box::new(f)));
        SIM_FUNCTION_BASE + 4 * (w.functions.len() as u32 - 1)
    })
}
fn call(f: u32, args: &[u32]) -> u32 {
    let i = ((f - SIM_FUNCTION_BASE) / 4) as usize;
    let mut func = with(|w| w.functions[i].take()).expect("function address not registered");
    let r = func(args);
    with(|w| w.functions[i] = Some(func));
    r
}
pub fn call0(f: u32) -> u32 {
    call(f, &[])
}
pub fn call1(f: u32, a: u32) -> u32 {
    call(f, &[a])
}
pub fn call2(f: u32, a: u32, b: u32) -> u32 {
    call(f, &[a, b])
}
pub fn code_addr1(f: extern "C" fn(u32) -> u32) -> u32 {
    register(move |a| f(a[0]))
}

fn text(fmt: &'static [u8]) -> String {
    String::from_utf8_lossy(&fmt[..fmt.len() - 1]).into_owned()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// `%d`, `%s` and `%x`, the conversions the ARCS messages use.
fn format_text(fmt: &'static [u8], args: &[u32]) -> Vec<u8> {
    let (mut out, mut args, mut i) = (Vec::new(), args.iter(), 0);
    while fmt[i] != 0 {
        if fmt[i] == b'%' {
            let v = *args.next().unwrap();
            match fmt[i + 1] {
                b'd' => out.extend((v as i32).to_string().bytes()),
                b'x' => out.extend(format!("{v:x}").bytes()),
                _ => out.extend(get_cstr(v)),
            }
            i += 2;
        } else {
            out.push(fmt[i]);
            i += 1;
        }
    }
    out
}
pub fn printf0(fmt: &'static [u8]) {
    log(format!("printf {}", hex(&format_text(fmt, &[]))));
}
pub fn printf1(fmt: &'static [u8], a: u32) {
    log(format!("printf {}", hex(&format_text(fmt, &[a]))));
}
pub fn printf4(fmt: &'static [u8], a: u32, b: u32, c: u32, d: u32) {
    let n = fmt.iter().filter(|c| **c == b'%').count();
    log(format!("printf {}", hex(&format_text(fmt, &[a, b, c, d][..n]))));
}
pub fn sprintf3(dst: u32, fmt: &'static [u8], a: u32, b: u32, c: u32) {
    let n = fmt.iter().filter(|c| **c == b'%').count();
    let out = format_text(fmt, &[a, b, c][..n]);
    put_cstr(Some(dst), &out);
    log(format!("sprintf {}", hex(&out)));
}
pub fn assert_fail(expr: &'static [u8], _file: &'static [u8], line: u32) {
    log(format!("assert {} line {line}", text(expr)));
}
pub fn panic(fmt: &'static [u8]) {
    log(format!("panic {}", hex(&fmt[..fmt.len() - 1])));
}

pub fn getenv(name: &'static [u8]) -> u32 {
    with(|w| w.env.get(&name[..name.len() - 1]).copied().unwrap_or(0))
}
pub fn getenv_addr(name: u32) -> u32 {
    let name = get_cstr(name);
    with(|w| w.env.get(&name).copied().unwrap_or(0))
}
pub fn env_set(name: u32, value: u32) -> u32 {
    log(format!("env_set {} {}", hex(&get_cstr(name)), hex(&get_cstr(value))));
    0
}
pub fn rtc_get_time(out: u32) {
    let _ = out;
    log("rtc_get_time".into());
}
pub fn timeout_check() {
    log("timeout_check".into());
}
pub fn poll_power_request() {
    log("poll_power_request".into());
}
pub fn signal_next_pending() -> u32 {
    with(|w| if w.pending_signals.is_empty() { 0 } else { w.pending_signals.remove(0) })
}
pub fn signal_dispatch(n: u32) {
    log(format!("signal_dispatch {n}"));
}
pub fn crash_hook_cpu_savecfg() {
    log("crash_hook_cpu_savecfg".into());
}
pub fn read_prid_normalised() -> u32 {
    with(|w| w.prid)
}
pub fn memory_size_bytes() -> u32 {
    with(|w| w.memory_bytes)
}
pub fn serial_tx_raw(c: u32) {
    log(format!("serial_tx_raw {c:#x}"));
}
pub fn cache_geometry() -> CacheGeometry {
    with(|w| w.geometry)
}
