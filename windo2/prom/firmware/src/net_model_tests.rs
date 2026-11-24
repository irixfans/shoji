//! Host model for the network code's tests: memory, the routines the code calls (which log what
//! they were asked), a scripted driver and the replay of the recorded fixtures (`tests/net_boot_stock.txt`;
//! the network stack's, `tests/net_stack_stock.txt`, joins it with that module). The recorders in
//! tests/record ran SGI's routines under an emulator with stand-ins that log in the same words.

use crate::net_sys::NetDriver;
use crate::rt::Global;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

pub const HEAP: u32 = 0x8140_0000;
pub const DMA_HEAP: u32 = 0x8150_0000;
pub const STRINGS: u32 = 0x8160_0000;
pub const STACK_TOP: u32 = 0x8170_0000;
pub const INET_NTOA_BUFFER: u32 = 0x8107_2d80;

/// A `longjmp` the model turns into an unwind.
struct Jump;

pub enum Idle {
    Timeout,
    Nothing,
    Call(Box<dyn FnOnce()>),
}

type Function = Rc<RefCell<dyn FnMut(&[u32]) -> u32>>;

pub struct World {
    pages: HashMap<u32, Box<[u8; 4096]>>,
    statics: HashMap<usize, u32>,
    strings: HashMap<usize, u32>,
    strings_next: u32,
    heap: u32,
    dma_heap: u32,
    sp: u32,
    functions: HashMap<u32, Function>,
    handler_names: HashMap<usize, (u32, String)>,
    names_by_address: HashMap<u32, String>,
    next_handler: u32,
    pub log: Vec<String>,
    pub env: HashMap<Vec<u8>, u32>,
    pub debug: u32,
    pub verbose: u32,
    pub udpcksum: u32,
    pub time: u32,
    pub probes: Vec<i32>,
    pub open_rc: u32,
    pub iface_record: u32,
    pub idle: VecDeque<Idle>,
    handlers: HashMap<u32, u32>,
    armed: u32,
    pub driver_rc: HashMap<u32, u32>,
    pub driver_reads: VecDeque<(Vec<u8>, u32, u32)>,
}

impl World {
    fn new() -> Self {
        World {
            pages: HashMap::new(),
            statics: HashMap::new(),
            strings: HashMap::new(),
            strings_next: STRINGS,
            heap: HEAP,
            dma_heap: DMA_HEAP,
            sp: STACK_TOP,
            functions: HashMap::new(),
            handler_names: HashMap::new(),
            names_by_address: HashMap::new(),
            next_handler: 0x8100_0000,
            log: Vec::new(),
            env: HashMap::new(),
            debug: 0,
            verbose: 0,
            udpcksum: 0,
            time: 0,
            probes: Vec::new(),
            open_rc: 0,
            iface_record: 0,
            idle: VecDeque::new(),
            handlers: HashMap::new(),
            armed: 0,
            driver_rc: HashMap::new(),
            driver_reads: VecDeque::new(),
        }
    }
}

thread_local!(static WORLD: RefCell<World> = RefCell::new(World::new()));

pub fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|w| f(&mut w.borrow_mut()))
}

/// Start a test from empty memory, no log and the statics unbound.
pub fn reset() {
    with(|w| *w = World::new());
}

pub fn take_log() -> Vec<String> {
    with(|w| std::mem::take(&mut w.log))
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

/// Place a firmware variable at `address` in the model.
pub fn bind_static<T>(variable: &'static Global<T>, address: u32) {
    with(|w| w.statics.insert(variable.as_ptr() as usize, address));
}

/// Name the handler a routine is entered as, for the log.
pub fn bind_handler(f: extern "C-unwind" fn(), name: &str) {
    with(|w| {
        let address = w.next_handler;
        w.next_handler += 4;
        w.handler_names.insert(f as usize, (address, name.to_string()));
        w.names_by_address.insert(address, name.to_string());
        w.functions.insert(
            address,
            Rc::new(RefCell::new(move |_: &[u32]| {
                f();
                0
            })),
        );
    });
}

/// Make `f` callable at `address` (the stand-ins the interface records point at).
pub fn register_at(address: u32, f: impl FnMut(&[u32]) -> u32 + 'static) {
    with(|w| w.functions.insert(address, Rc::new(RefCell::new(f))));
}

fn byte(w: &World, a: u32) -> u8 {
    w.pages.get(&(a >> 12)).map_or(0, |p| p[(a & 0xfff) as usize])
}

pub fn r8(a: u32) -> u32 {
    with(|w| u32::from(byte(w, a)))
}
pub fn r16(a: u32) -> u32 {
    with(|w| u32::from(byte(w, a)) << 8 | u32::from(byte(w, a.wrapping_add(1))))
}
pub fn r32(a: u32) -> u32 {
    with(|w| (0..4).fold(0, |v, i| v << 8 | u32::from(byte(w, a.wrapping_add(i)))))
}
pub fn w8(a: u32, v: u32) {
    with(|w| w.pages.entry(a >> 12).or_insert_with(|| Box::new([0; 4096]))[(a & 0xfff) as usize] = v as u8);
}
pub fn w16(a: u32, v: u32) {
    w8(a, v >> 8);
    w8(a.wrapping_add(1), v);
}
pub fn w32(a: u32, v: u32) {
    for i in 0..4 {
        w8(a.wrapping_add(i), v >> (24 - 8 * i));
    }
}

pub fn bytes(a: u32, n: u32) -> Vec<u8> {
    (0..n).map(|i| r8(a.wrapping_add(i)) as u8).collect()
}

pub fn put_bytes(a: u32, data: &[u8]) {
    for (i, b) in data.iter().enumerate() {
        w8(a.wrapping_add(i as u32), u32::from(*b));
    }
}

pub fn cstr(a: u32) -> Vec<u8> {
    let mut v = Vec::new();
    while r8(a.wrapping_add(v.len() as u32)) != 0 {
        v.push(r8(a.wrapping_add(v.len() as u32)) as u8);
    }
    v
}

pub fn addr_of<T>(variable: &'static Global<T>) -> u32 {
    with(|w| *w.statics.get(&(variable.as_ptr() as usize)).expect("firmware variable not bound in the model"))
}

pub fn static_addr(s: &'static [u8]) -> u32 {
    let key = s.as_ptr() as usize;
    if let Some(a) = with(|w| w.strings.get(&key).copied()) {
        return a;
    }
    let a = with(|w| {
        let a = w.strings_next;
        w.strings_next += (s.len() as u32 + 4) & !3;
        w.strings.insert(key, a);
        a
    });
    put_bytes(a, s);
    a
}

pub fn code_addr(f: extern "C-unwind" fn()) -> u32 {
    with(|w| w.handler_names.get(&(f as usize)).expect("handler not named in the model").0)
}

pub fn code_addr1(f: extern "C" fn(u32) -> u32) -> u32 {
    with(|w| {
        let address = w.next_handler;
        w.next_handler += 4;
        w.names_by_address.insert(address, "tftp_dispatch".to_string());
        w.functions.insert(address, Rc::new(RefCell::new(move |a: &[u32]| f(a[0]))));
        address
    })
}

pub fn with_stack_words<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
    let (base, saved) = with(|w| {
        let saved = w.sp;
        w.sp -= (N as u32 * 4 + 0x10) & !7;
        (w.sp, saved)
    });
    for i in 0..N as u32 {
        w32(base + 4 * i, 0);
    }
    let r = f(base);
    with(|w| w.sp = saved);
    r
}

fn call(f: u32, args: &[u32]) -> u32 {
    let func = with(|w| w.functions.get(&f).cloned()).unwrap_or_else(|| panic!("no function at {f:#x}"));
    let r = (func.borrow_mut())(args);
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
pub fn call3(f: u32, a: u32, b: u32, c: u32) -> u32 {
    call(f, &[a, b, c])
}

pub fn memmove(src: u32, dst: u32, n: u32) {
    let data = bytes(src, n);
    put_bytes(dst, &data);
}
pub fn memset_zero(dst: u32, n: u32) {
    for i in 0..n {
        w8(dst + i, 0);
    }
}
pub fn memcmp(a: u32, b: u32, n: u32) -> u32 {
    (bytes(a, n) != bytes(b, n)) as u32
}
pub fn strcpy(dst: u32, src: u32) {
    let s = cstr(src);
    put_bytes(dst, &s);
    w8(dst + s.len() as u32, 0);
}
pub fn strlen(s: u32) -> u32 {
    cstr(s).len() as u32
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
pub fn strncpy(dst: u32, src: u32, n: u32) {
    let mut ended = false;
    for i in 0..n {
        let c = if ended { 0 } else { r8(src + i) };
        ended |= c == 0;
        w8(dst + i, c);
    }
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
pub fn min_signed(a: i32, b: i32) -> i32 {
    a.min(b)
}

pub fn malloc(n: u32) -> u32 {
    let a = with(|w| {
        let a = w.heap;
        w.heap += (n + 7) & !7;
        a
    });
    log(format!("malloc {n} -> {a:#x}"));
    a
}
pub fn free(a: u32) {
    log(format!("free {a:#x}"));
}
pub fn malloc_dma(n: u32) -> u32 {
    let a = with(|w| {
        let a = w.dma_heap;
        w.dma_heap += (n + 7) & !7;
        a
    });
    log(format!("malloc_dma {n} -> {a:#x}"));
    a
}
pub fn free_dma(a: u32) {
    log(format!("free_dma {a:#x}"));
}

/// `%s`, `%d`, `%u` and `%x`, the conversions the network code uses.
pub fn render(fmt: &[u8], args: &[u32]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut i = 0;
    while i < fmt.len() && fmt[i] != 0 {
        if fmt[i] == b'%' {
            let v = *args.next().expect("printf argument missing");
            match fmt[i + 1] {
                b'd' => out.push_str(&(v as i32).to_string()),
                b'u' => out.push_str(&v.to_string()),
                b'x' => out.push_str(&format!("{v:x}")),
                b's' => out.push_str(&if v == 0 { "(null)".to_string() } else { String::from_utf8_lossy(&cstr(v)).into_owned() }),
                c => panic!("conversion %{}", c as char),
            }
            i += 2;
        } else {
            out.push(fmt[i] as char);
            i += 1;
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t")
}

pub fn printf(fmt: &'static [u8], args: &[u32]) {
    log(format!("printf \"{}\"", escape(&render(fmt, args))));
}
pub fn sprintf(dst: u32, fmt: &'static [u8], args: &[u32]) {
    let s = render(fmt, args);
    put_bytes(dst, s.as_bytes());
    w8(dst + s.len() as u32, 0);
}
/// The network stack's text buffer for an Ethernet address and its socket table (stock addresses).
const MAC_TEXT: u32 = 0x8106_2360;
const SOCKETS: u32 = 0x8106_2380;

/// The stack's `format_mac` for the loaders' tests: the address as colon-separated hex.
pub fn format_mac(mac: u32) -> u32 {
    let b = |i: u32| r8(mac + i);
    sprintf(MAC_TEXT, b"%x:%x:%x:%x:%x:%x\0", &[b(0), b(1), b(2), b(3), b(4), b(5)]);
    MAC_TEXT
}

/// The stack's `free_socket` for the loaders' tests, with no datagrams queued (a queued one fails).
pub fn free_socket(index: u32) {
    if index >= 5 {
        printf(b"_free_socket: %u is not a valid socket index\n\0", &[index]);
        return;
    }
    let s = SOCKETS + index * 0xc;
    let mut count = (r32(s) as i32).wrapping_sub(1);
    w32(s, count as u32);
    if count < 0 {
        w32(s, 0);
        printf(b"_free_socket: ref count < 0\n\0", &[]);
        count = 0;
    }
    assert!(count != 0 || r32(s + 8) == 0, "datagram queued on a freed socket");
}

pub fn panic(fmt: &'static [u8]) {
    log(format!("panic \"{}\"", escape(&render(fmt, &[]))));
}

pub fn getenv(name: &'static [u8]) -> u32 {
    let key = name[..name.len() - 1].to_vec();
    let a = with(|w| w.env.get(&key).copied().unwrap_or(0));
    log(format!("getenv {} -> {a:#x}", String::from_utf8_lossy(&key)));
    a
}
pub fn env_debug() -> u32 {
    with(|w| w.debug)
}
pub fn env_verbose() -> u32 {
    with(|w| w.verbose)
}
pub fn env_udpcksum() -> u32 {
    with(|w| w.udpcksum)
}

pub fn timeout_arm(seconds: u32) -> u32 {
    let previous = with(|w| std::mem::replace(&mut w.armed, seconds));
    log(format!("timeout_arm {seconds} -> {previous}"));
    previous
}

fn handler_text(w: &World, h: u32) -> String {
    w.names_by_address.get(&h).cloned().unwrap_or_else(|| format!("{h:#x}"))
}

pub fn signal_set_handler(signal: u32, handler: u32) -> u32 {
    let (old, text, old_text) = with(|w| {
        let old = w.handlers.get(&signal).copied().unwrap_or(0x1000);
        w.handlers.insert(signal, handler);
        (old, handler_text(w, handler), handler_text(w, old))
    });
    log(format!("signal_set_handler {signal} {text} -> {old_text}"));
    old
}

pub fn idle_poll() {
    log("idle_poll".to_string());
    match with(|w| w.idle.pop_front()) {
        None => panic!("idle_poll with nothing scripted"),
        Some(Idle::Nothing) => {}
        Some(Idle::Timeout) => {
            let h = with(|w| w.handlers.get(&14).copied()).expect("no timeout handler");
            call0(h);
        }
        Some(Idle::Call(f)) => f(),
    }
}

pub fn jump_guard(_buf: &'static Global<[u32; 13]>, body: impl FnOnce()) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(()) => true,
        Err(e) if e.is::<Jump>() => false,
        Err(e) => std::panic::resume_unwind(e),
    }
}
pub fn longjmp(_buf: &'static Global<[u32; 13]>, _value: i32) -> ! {
    std::panic::resume_unwind(Box::new(Jump))
}

// Pure routines of other groups, as SGI's code computes them.
pub fn inet_lnaof(ip: u32) -> u32 {
    if ip & 0x8000_0000 == 0 {
        ip & 0xff_ffff
    } else if ip & 0xc000_0000 == 0x8000_0000 {
        ip & 0xffff
    } else {
        ip & 0xff
    }
}
pub fn inet_ntoa(ip: u32) -> u32 {
    log(format!("inet_ntoa {ip:#x}"));
    let text = format!("{}.{}.{}.{}", ip >> 24, (ip >> 16) & 255, (ip >> 8) & 255, ip & 255);
    put_bytes(INET_NTOA_BUFFER, text.as_bytes());
    w8(INET_NTOA_BUFFER + text.len() as u32, 0);
    INET_NTOA_BUFFER
}
/// The parse SGI's `inet_addr` does: up to four parts with a 0 or 0x prefix for octal or hex,
/// joined by the number of parts, -1 for a stray character.
pub fn inet_addr(out: u32, text: u32) {
    let s = cstr(text);
    let (mut i, mut parts, mut v, mut base) = (0usize, Vec::new(), 0u32, 10u32);
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    let result = loop {
        let mut c = at(i);
        if c == b'0' {
            i += 1;
            c = at(i);
            base = 8;
        }
        if c == b'x' || c == b'X' {
            base = 16;
            i += 1;
        }
        while at(i) != 0 {
            let c = at(i);
            if c.is_ascii_digit() {
                v = v.wrapping_mul(base).wrapping_add(u32::from(c - b'0'));
            } else if base == 16 && c.is_ascii_hexdigit() {
                let first = if c.is_ascii_lowercase() { b'a' } else { b'A' };
                v = v.wrapping_mul(16).wrapping_add(u32::from(c - first)).wrapping_add(10);
            } else {
                break;
            }
            i += 1;
        }
        let end = at(i);
        i += 1;
        if end == b'.' {
            base = 10;
            if parts.len() >= 4 {
                break u32::MAX;
            }
            parts.push(v);
            v = 0;
            continue;
        }
        if end != 0 && !matches!(end, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
            break u32::MAX;
        }
        parts.push(v);
        break match parts.len() {
            1 => parts[0],
            2 => (parts[1] & 0xff_ffff) | parts[0] << 24,
            3 => (parts[2] & 0xffff) | parts[0] << 24 | (parts[1] & 0xff) << 16,
            4 => (parts[3] & 0xff) | parts[0] << 24 | (parts[1] & 0xff) << 16 | (parts[2] & 0xff) << 8,
            _ => u32::MAX,
        };
    };
    w32(out, result);
}
pub fn cksum_sum(ptr: u32, len: u32, init: u32) -> u32 {
    if len == 0 {
        return init;
    }
    let mut sum = init;
    let (mut p, mut n) = (ptr, len as i32);
    if p & 1 != 0 {
        sum = sum.wrapping_add(r8(p));
        p += 1;
        n -= 1;
    }
    while n >= 2 {
        sum = sum.wrapping_add(r16(p));
        p += 2;
        n -= 2;
    }
    if n != 0 {
        sum = sum.wrapping_add(r8(p) << 8);
    }
    let t = (sum & 0xffff) + (sum >> 16);
    (t + (t >> 16)) & 0xffff
}
pub fn swap16(v: u32) -> u32 {
    ((v >> 8) & 0xff | v << 8) & 0xffff
}
pub fn swap_words(ptr: u32, n: u32) {
    for i in 0..n {
        w32(ptr + 4 * i, r32(ptr + 4 * i).swap_bytes());
    }
}
pub fn time_to_seconds() -> u32 {
    let t = with(|w| w.time);
    log(format!("time_to_seconds -> {t:#x}"));
    t
}

pub fn register_device_name(routine: u32, name: u32, type_mask: u32) {
    let text = with(|w| handler_text(w, routine));
    log(format!("register_device_name {} {type_mask:#x} {text}", String::from_utf8_lossy(&cstr(name))));
}
pub fn alloc_io_buffers() -> u32 {
    malloc_dma(0x400)
}
pub fn free_io_buffer(buffer: u32) {
    free_dma(buffer)
}
pub fn set_environment_variable(name: u32, value: u32) -> u32 {
    log(format!("setenv {} {}", String::from_utf8_lossy(&cstr(name)), String::from_utf8_lossy(&cstr(value))));
    0
}
pub fn strtab_set(name: u32, value: u32) {
    log(format!("strtab_set {} {}", String::from_utf8_lossy(&cstr(name)), String::from_utf8_lossy(&cstr(value))));
}
pub fn progress_spinner_start(interval: u32) {
    log(format!("spinner start {interval}"));
}
pub fn progress_spinner_tick() {
    log("spinner tick".to_string());
}
pub fn progress_spinner_clear() {
    log("spinner clear".to_string());
}

// The one Ethernet driver, scripted.
fn driver_init() {
    log("driver_init".to_string());
}
fn driver_probe(unit: u32) -> i32 {
    let r = with(|w| w.probes.get(unit as usize).copied().unwrap_or(-1));
    log(format!("driver_probe {unit} -> {r}"));
    r
}
fn driver_open(entry: u32) -> u32 {
    let (rc, iface) = with(|w| (w.open_rc, w.iface_record));
    log(format!("driver_open {entry:#x} -> {rc}"));
    if rc == 0 {
        let private = r32(entry + 0x28);
        w16(private + 0x102, 0xffff);
        w32(private + 0x134, iface);
    }
    rc
}
fn driver_close(entry: u32) -> u32 {
    log(format!("driver_close {entry:#x}"));
    0
}
pub fn driver_count() -> u32 {
    1
}
pub fn driver(_index: u32) -> NetDriver {
    NetDriver { init: driver_init, probe: driver_probe, open: driver_open, close: driver_close }
}

// ---- the fixture replay

pub static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub const TRANSMIT: u32 = 0x8071_0100;
pub const IFACE_IOCTL: u32 = 0x8071_0110;
pub const IFACE_POLL: u32 = 0x8071_0120;
pub const DRIVER: u32 = 0x8071_0130;
const IFACES: u32 = 0x8106_2340;

/// What a test file supplies: its routines by fixture name, its scalar statics and its set-up.
pub struct Hooks {
    pub setup: fn(),
    pub call: fn(&str, &[u32]) -> u32,
    pub states: &'static [&'static str],
    pub state: fn(&str) -> u32,
    pub set_state: fn(&str, u32),
}

fn num(s: &str) -> u32 {
    match s.strip_prefix("0x") {
        Some(h) => u32::from_str_radix(h, 16).unwrap(),
        None => s.parse::<i64>().unwrap() as u32,
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for b in data {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { crc >> 1 ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// The stand-ins the interface records and the loaders' device point at.
fn register_stubs() {
    register_at(TRANSMIT, |a| {
        let (iface, m, to) = (a[0], a[1], a[2]);
        let n = r16(m);
        let data = bytes(m + 0x18 + r32(m + 0x14), n);
        log(format!("transmit {iface:#x} m={m:#x} len={n} to={} data={}", hex(&bytes(to, 16)), hex(&data)));
        0
    });
    register_at(IFACE_IOCTL, |a| {
        log(format!("iface_ioctl {:#x} cmd={:#x} arg={:#x}", a[0], r32(a[0] + 0xc), r32(a[0] + 0x10)));
        0x77
    });
    register_at(IFACE_POLL, |a| {
        log(format!("iface_poll {:#x}", a[0]));
        0
    });
    register_at(DRIVER, |a| {
        let entry = a[1];
        let op = r32(entry);
        let rc = with(|w| w.driver_rc.get(&op).copied().unwrap_or(0));
        match op {
            0x10 => {
                let (cmd, arg) = (r32(entry + 0xc), r32(entry + 0x10));
                let extra = if cmd == 0x6e03 { format!(" ip={:#x}", r32(arg)) } else { String::new() };
                log(format!("drv ctl cmd={cmd:#x} arg={arg:#x}{extra} -> {}", rc as i32));
            }
            4 => {
                let (buf, n) = (r32(entry + 0xc), r32(entry + 0x10));
                let mut data = bytes(buf, n);
                // SGI sends four bytes past a read request and two past an acknowledgement or error
                // packet: stack contents.
                if data.starts_with(&[0, 1]) {
                    data.truncate(data.len() - 4);
                } else if n == 6 && (data.starts_with(&[0, 4]) || data.starts_with(&[0, 5])) {
                    data.truncate(4);
                }
                log(format!("drv write count={n} data={} crc={:08x}", hex(&data[..data.len().min(48)]), crc32(&data)));
            }
            3 => {
                let count = r32(entry + 0x10);
                if rc == 0 {
                    let (pkt, port, ip) = with(|w| w.driver_reads.pop_front()).expect("no packet scripted");
                    let n = (pkt.len() as u32).min(count);
                    put_bytes(r32(entry + 0xc), &pkt[..n as usize]);
                    w32(entry + 0x10, n);
                    let private = r32(entry + 0x28);
                    w16(private + 0x104, 2);
                    w16(private + 0x106, port);
                    w32(private + 0x108, ip);
                    log(format!("drv read count={count} -> {n} from {ip:#x}:{port}"));
                } else {
                    log(format!("drv read count={count} -> error"));
                }
            }
            _ => log(format!("drv op {op}")),
        }
        rc
    });
}

/// Addresses on the stack differ between SGI's frames and ours; the fixtures name them alike.
fn on_stack(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("0x816f") {
        let tail = &rest[i + 6..];
        if tail.len() >= 4 && tail[..4].bytes().all(|b| b.is_ascii_hexdigit()) {
            out.push_str(&rest[..i]);
            out.push_str("0xSTACK");
            rest = &tail[4..];
        } else {
            out.push_str(&rest[..i + 6]);
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

fn snapshot(watch: &[(u32, u32)]) -> Vec<Vec<u8>> {
    watch.iter().map(|(a, n)| bytes(*a, *n)).collect()
}

/// Replay a fixture: each scenario's set-up, then its calls with what stock did.
pub fn replay(text: &str, hooks: &Hooks) {
    let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let mut i = 0;
    let (mut name, mut watch, mut expected_states): (String, Vec<(u32, u32)>, HashMap<String, u32>) = Default::default();
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let f: Vec<&str> = line.split(' ').collect();
        match f[0] {
            "SCENARIO" => {
                reset();
                register_stubs();
                (hooks.setup)();
                name = f[1].to_string();
                watch.clear();
                expected_states = hooks.states.iter().map(|n| (n.to_string(), 0)).collect();
            }
            "END" => {}
            "W8" => w8(num(f[1]), num(f[2])),
            "W16" => w16(num(f[1]), num(f[2])),
            "W32" => w32(num(f[1]), num(f[2])),
            "STR" => {
                put_bytes(num(f[1]), &unhex(f.get(2).copied().unwrap_or("")));
                w8(num(f[1]) + f.get(2).map_or(0, |s| s.len() as u32 / 2), 0);
            }
            "BYTES" => put_bytes(num(f[1]), &unhex(f[2])),
            "ENV" => with(|w| match f[1] {
                "debug" => w.debug = num(f[2]),
                "verbose" => w.verbose = num(f[2]),
                _ => w.udpcksum = num(f[2]),
            }),
            "GETENV" => with(|w| {
                w.env.insert(f[1].as_bytes().to_vec(), num(f[2]));
            }),
            "TIME" => with(|w| w.time = num(f[1])),
            "SET" => {
                (hooks.set_state)(f[1], num(f[2]));
                expected_states.insert(f[1].to_string(), num(f[2]));
            }
            "IFACE" => {
                w32(IFACES + 8 * num(f[1]), num(f[2]) + 1);
                w32(IFACES + 8 * num(f[1]) + 4, num(f[3]));
            }
            "PROBE" => with(|w| w.probes = f[1..].iter().map(|x| num(x) as i32).collect()),
            "OPENRC" => with(|w| w.open_rc = num(f[1])),
            "IFACEREC" => with(|w| w.iface_record = num(f[1])),
            "DRVRC" => with(|w| {
                w.driver_rc.insert(num(f[1]), num(f[2]));
            }),
            "DRVREAD" => with(|w| w.driver_reads.push_back((unhex(f[1]), num(f[2]), num(f[3])))),
            "IDLE" => {
                let ev = match f[1] {
                    "none" => Idle::Nothing,
                    "timeout" => Idle::Timeout,
                    _ => {
                        let (func, args): (String, Vec<u32>) = (f[2].to_string(), f[3..].iter().map(|x| num(x)).collect());
                        let call = hooks.call;
                        Idle::Call(Box::new(move || {
                            call(&func, &args);
                        }))
                    }
                };
                with(|w| w.idle.push_back(ev));
            }
            "WATCH" => watch.push((num(f[1]), num(f[2]))),
            "CALL" | "CALLV" => {
                let mut want: Vec<String> = Vec::new();
                while i < lines.len() && ["RET", "LOG", "MEM", "STATE"].iter().any(|p| lines[i].starts_with(p) && lines[i].as_bytes().get(p.len()) == Some(&b' ')) {
                    want.push(lines[i].to_string());
                    i += 1;
                }
                let args: Vec<u32> = f[2..].iter().map(|x| num(x)).collect();
                let before = snapshot(&watch);
                take_log();
                let ret = (hooks.call)(f[1], &args);
                let mut got: Vec<String> = Vec::new();
                if f[0] == "CALL" {
                    got.push(format!("RET {}", on_stack(&format!("{ret:#x}"))));
                }
                got.extend(take_log().into_iter().map(|l| format!("LOG {}", on_stack(&l))));
                for ((a, _), old) in watch.iter().zip(&before) {
                    let new = bytes(*a, old.len() as u32);
                    for k in (0..old.len()).step_by(4) {
                        if old[k..k + 4] != new[k..k + 4] {
                            got.push(format!("MEM {:#x} {}", a + k as u32, on_stack(&format!("{:#x}", u32::from_be_bytes(new[k..k + 4].try_into().unwrap())))));
                        }
                    }
                }
                for l in &want {
                    if let Some(s) = l.strip_prefix("STATE ") {
                        let (n, v) = s.split_once(' ').unwrap();
                        expected_states.insert(n.to_string(), num(v));
                    }
                }
                let mut names: Vec<&String> = expected_states.keys().collect();
                names.sort();
                for n in names {
                    assert_eq!((hooks.state)(n), expected_states[n], "{name}: {line}: state {n}");
                }
                let want: Vec<String> = want.into_iter().filter(|l| !l.starts_with("STATE ") && !(f[0] == "CALLV" && l.starts_with("RET "))).collect();
                if got != want {
                    let first = got.iter().zip(&want).position(|(g, w)| g != w).unwrap_or(got.len().min(want.len()));
                    panic!("{name}: {line}\n  got  {:?}\n  want {:?}\n  first difference at {first}", got.get(first), want.get(first));
                }
            }
            other => panic!("fixture operation {other}"),
        }
    }
}
