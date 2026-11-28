//! The serial recovery loader, run when `post1` is missing or returns.
//!
//! A pass prompts at each line rate until the host sends `SLD` or `SLH`, then
//! takes Intel HEX records from UART A and programs the flash above the
//! first-stage segment. It ends on the first error or end record; the caller
//! repeats it. Stock quirks (stale status polls, NUL stop letters) are kept.

use crate::hw::Hw;
use crate::regs;

const PROMPT_HEAD: &[u8] = b"\n\rSL-";
const PROMPT_TAIL: &[u8] = b"-8E";
/// Zero-terminated; a search that runs off the end wraps to the first entry.
const BAUD_RATES: [u32; 7] = [4800, 9600, 19200, 38400, 57600, 115200, 0];
const FIRST_BAUD: usize = 1;
const UART_CLOCK: u32 = 1_843_200;
const LCR_DLAB: u8 = 0x80;
/// 8 data bits, one stop bit, even parity.
const LCR_8E1: u8 = 0x1b;
const MCR_DTR_RTS: u8 = 0x03;
const FCR_FIFO_RESET: u8 = 0x07;
const SLD: u32 = u32::from_be_bytes([0, b'S', b'L', b'D']);
const SLH: u32 = u32::from_be_bytes([0, b'S', b'L', b'H']);

const PAGE: u32 = 256;
/// Bytes read back from flash when a page is loaded; the whole page is
/// written out later.
const PAGE_PRELOAD: u32 = 64;

/// What ended a pass; the letter is printed before the counters.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Stop {
    Break,
    Framing,
    Parity,
    Overrun,
    Checksum,
    EndOfFile,
    Range,
}

impl Stop {
    fn letter(self) -> u8 {
        match self {
            Stop::Break => b'>',
            Stop::Framing => b'F',
            Stop::Parity => b'P',
            Stop::Overrun => b'O',
            Stop::Checksum => b'X',
            Stop::EndOfFile => b'$',
            Stop::Range => b'A',
        }
    }

    /// The byte the pass prints. The record reader hands line errors on one
    /// shift too far, so the stock prints them as NUL; kept as is.
    fn reported(self) -> u8 {
        match self {
            Stop::Break | Stop::Framing | Stop::Parity | Stop::Overrun => 0,
            other => other.letter(),
        }
    }
}

/// `SLD` programs records; `SLH` only parses and checksums them.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Program,
    Check,
}

/// Stock keeps the record state in one stack frame and its unchecked offsets
/// reach neighbouring fields, so it is modelled as bytes; outside accesses drop.
const FRAME_LEN: usize = 0x17c;
const PAGE_BASE: isize = 0x000;
const PAGE_BUF: isize = 0x004;
const RECORDS: isize = 0x104;
const DOTS: isize = 0x108;
const SPARE: isize = 0x10c;
const NIBBLES: isize = 0x110;
const SUM: isize = 0x114;
const ADDR: isize = 0x118;
const EXT: isize = 0x11a;
const LEN: isize = 0x11c;
const TYPE: isize = 0x11d;
const CHECK: isize = 0x11e;
const DATA: isize = 0x11f;
const SEGMENT_BASE: isize = 0x170;
const LINEAR_BASE: isize = 0x174;
const MODE: isize = 0x178;

struct Frame([u8; FRAME_LEN]);

impl Frame {
    fn new(mode: Mode) -> Self {
        let mut f = Frame([0; FRAME_LEN]);
        f.set_word(MODE, (mode == Mode::Check) as u32);
        f
    }

    fn mode(&self) -> Mode {
        if self.word(MODE) == 1 { Mode::Check } else { Mode::Program }
    }

    fn byte(&self, off: isize) -> u8 {
        usize::try_from(off).ok().and_then(|o| self.0.get(o)).copied().unwrap_or(0)
    }

    fn set_byte(&mut self, off: isize, v: u8) {
        if let Some(b) = usize::try_from(off).ok().and_then(|o| self.0.get_mut(o)) {
            *b = v;
        }
    }

    fn half(&self, off: isize) -> u16 {
        u16::from_be_bytes([self.byte(off), self.byte(off + 1)])
    }

    fn word(&self, off: isize) -> u32 {
        u32::from_be_bytes([0, 1, 2, 3].map(|i| self.byte(off + i)))
    }

    fn set_word(&mut self, off: isize, v: u32) {
        for (i, b) in v.to_be_bytes().into_iter().enumerate() {
            self.set_byte(off + i as isize, b);
        }
    }
}

/// Polls that the stock loop never repeats: it reads the status once and then
/// spins on the stale value. Tests turn the spin into a panic.
fn stall() -> ! {
    if cfg!(test) {
        panic!("stale status poll");
    }
    loop {
        core::hint::spin_loop();
    }
}

fn tx<H: Hw>(h: &mut H, c: u8) {
    if h.r8(regs::UART_LSR) & regs::LSR_TX_EMPTY == 0 && h.r8(regs::UART_LSR) & regs::LSR_TX_EMPTY == 0 {
        stall();
    }
    h.w8(regs::UART_DATA, c);
}

fn tx_str<H: Hw>(h: &mut H, s: &[u8]) {
    for &c in s {
        tx(h, c);
    }
}

fn print_dec<H: Hw>(h: &mut H, n: u32) {
    if n >= 10 {
        print_dec(h, n / 10);
    }
    tx(h, b'0' + (n % 10) as u8);
}

/// One received byte, or the line condition that replaced it. Errors win over
/// data, and the byte is left unread.
fn rx<H: Hw>(h: &mut H) -> Result<u8, Stop> {
    let lsr = h.r8(regs::UART_LSR);
    if lsr & regs::LSR_BREAK != 0 {
        return Err(Stop::Break);
    }
    if lsr & regs::LSR_ERRORS != 0 {
        return Err(if lsr & regs::LSR_FRAMING != 0 {
            Stop::Framing
        } else if lsr & regs::LSR_PARITY != 0 {
            Stop::Parity
        } else {
            Stop::Overrun
        });
    }
    if lsr & regs::LSR_DATA_READY == 0 {
        stall();
    }
    Ok(h.r8(regs::UART_DATA))
}

fn set_dtr<H: Hw>(h: &mut H, on: bool) {
    let mcr = h.r8(regs::UART_MCR);
    h.w8(regs::UART_MCR, if on { mcr | regs::MCR_DTR } else { mcr & !regs::MCR_DTR });
}

/// Raise or drop the ISA flash-write enable; the register is two words, each
/// written back as read.
fn set_flash_write<H: Hw>(h: &mut H, on: bool) {
    if on {
        let lo = h.r32(regs::MACE_ISA_MISC + 4);
        let hi = h.r32(regs::MACE_ISA_MISC);
        h.w32(regs::MACE_ISA_MISC + 4, lo | regs::ISA_MISC_FLASH_WRITE);
        h.w32(regs::MACE_ISA_MISC, hi);
    } else {
        let hi = h.r32(regs::MACE_ISA_MISC);
        let lo = h.r32(regs::MACE_ISA_MISC + 4);
        h.w32(regs::MACE_ISA_MISC + 4, lo & !regs::ISA_MISC_FLASH_WRITE);
        h.w32(regs::MACE_ISA_MISC, hi);
    }
}

fn init_uart<H: Hw>(h: &mut H, baud: u32) {
    let divisor = UART_CLOCK / (baud * 16);
    h.w8(regs::UART_LCR, LCR_DLAB);
    h.w8(regs::UART_DLL, divisor as u8);
    h.w8(regs::UART_DLM, (divisor >> 8) as u8);
    h.w8(regs::UART_LCR, LCR_8E1);
    h.w8(regs::UART_IER, 0);
    h.w8(regs::UART_MCR, MCR_DTR_RTS);
    h.w8(regs::UART_FCR, FCR_FIFO_RESET);
}

/// Prompt at each rate until `SLD` or `SLH` arrives: a break moves to the next
/// rate, any other error or a wrong word repeats the prompt.
fn find_line_rate<H: Hw>(h: &mut H) -> Mode {
    let mut at = FIRST_BAUD;
    'prompt: loop {
        if BAUD_RATES[at] == 0 {
            at = 0;
        }
        let baud = BAUD_RATES[at];
        init_uart(h, baud);
        tx_str(h, PROMPT_HEAD);
        print_dec(h, baud);
        tx_str(h, PROMPT_TAIL);
        tx(h, b'>');
        set_dtr(h, true);
        let mut heard = 0u32;
        for _ in 0..3 {
            match rx(h) {
                Err(Stop::Break) => {
                    at += 1;
                    continue 'prompt;
                }
                Err(e) => {
                    tx(h, e.letter());
                    continue 'prompt;
                }
                Ok(c) => heard = heard << 8 | c as u32,
            }
        }
        set_dtr(h, false);
        match heard {
            SLD => return Mode::Program,
            SLH => return Mode::Check,
            _ => {}
        }
    }
}

fn hex_digit(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// Receive states. A record is `:`, length, address, type, optional extended
/// address, data and checksum, as ASCII hex.
const IDLE: u8 = 0;
const S_LEN: u8 = 1;
const S_ADDR: u8 = 2;
const S_EXT: u8 = 3;
const S_TYPE: u8 = 4;
const S_CHECK: u8 = 5;
const S_DATA: u8 = 6;
/// States from here on end the record; 8 also marks a line error.
const S_END: u8 = 7;
const S_NO_CHECK: u8 = 8;

/// Where the next type's fields go: data, end, segment base, start segment,
/// linear base, start linear, and the two reserved types.
const AFTER_TYPE: [u8; 8] = [S_DATA, S_CHECK, S_EXT, S_NO_CHECK, S_EXT, S_NO_CHECK, S_NO_CHECK, S_NO_CHECK];

/// Destination, size in nibbles (0: twice the record length) and successor.
fn field(state: u8) -> (isize, isize, u8) {
    match state {
        S_LEN => (LEN, 2, S_ADDR),
        S_ADDR => (ADDR, 4, S_TYPE),
        S_EXT => (EXT, 4, S_CHECK),
        S_TYPE => (TYPE, 2, IDLE),
        S_CHECK => (CHECK, 2, S_END),
        _ => (DATA, 0, S_CHECK),
    }
}

/// File one hex digit and return the next state. Each completed byte adds into
/// the sum's top byte, so a good record leaves the sum zero.
fn take_nibble(f: &mut Frame, state: u8, nibble: u8) -> u8 {
    let (at, size, next) = field(state);
    let n = f.word(NIBBLES);
    f.set_word(NIBBLES, n.wrapping_add(1));
    let dest = at + (n >> 1) as isize;
    if n & 1 == 0 {
        f.set_byte(dest, nibble << 4);
    } else {
        let b = f.byte(dest) | nibble;
        f.set_byte(dest, b);
        f.set_word(SUM, f.word(SUM).wrapping_add((b as u32) << 24));
    }
    let size = if size == 0 { (f.byte(LEN) as i32) << 1 } else { size as i32 };
    if (f.word(NIBBLES) as i32) < size {
        return state;
    }
    f.set_word(NIBBLES, 0);
    if state == S_TYPE { AFTER_TYPE[(f.byte(TYPE) & 7) as usize] } else { next }
}

/// Receive one record. `Ok` is a good non-end record; in `Check` mode the call
/// only returns on an error. A non-hex character repeats the previous digit.
fn read_record<H: Hw>(h: &mut H, f: &mut Frame) -> Result<(), Stop> {
    let mut nibble = 0;
    loop {
        if f.mode() == Mode::Check {
            print_dec(h, f.word(RECORDS));
            tx(h, b'>');
        }
        set_dtr(h, true);
        let mut state = IDLE;
        let mut stop = None;
        while state < S_END {
            match rx(h) {
                Err(e) => {
                    stop = Some(e);
                    state = S_NO_CHECK;
                }
                Ok(c) if state == IDLE => {
                    if c == b':' {
                        state = S_LEN;
                        f.set_word(NIBBLES, 0);
                        f.set_word(SUM, 0);
                    }
                }
                Ok(c) => {
                    nibble = hex_digit(c).unwrap_or(nibble);
                    state = take_nibble(f, state, nibble);
                }
            }
        }
        set_dtr(h, false);
        if f.word(SUM) != 0 {
            stop = Some(Stop::Checksum);
        }
        if f.mode() == Mode::Check && stop.is_none() {
            continue;
        }
        if stop.is_none() && f.byte(TYPE) == 1 {
            stop = Some(Stop::EndOfFile);
        }
        return stop.map_or(Ok(()), Err);
    }
}

/// Write out the buffered page, then buffer the one at `addr` rounded up to a
/// page (stock rounds up, not down). Only flash above the first stage is allowed.
fn load_page<H: Hw>(h: &mut H, f: &mut Frame, addr: u32) -> Result<(), Stop> {
    if !(regs::FLASH_WRITABLE_FROM..regs::FLASH_END).contains(&addr) {
        return Err(Stop::Range);
    }
    let old = f.word(PAGE_BASE);
    if old != 0 {
        for i in 0..PAGE {
            h.w8(old + i, f.byte(PAGE_BUF + i as isize));
        }
        if f.mode() != Mode::Check {
            let dots = f.word(DOTS).wrapping_add(1);
            f.set_word(DOTS, dots);
            if dots & 0x3f == 0 {
                tx(h, b'\n');
            }
            tx(h, b'.');
        }
    }
    let base = (addr + (PAGE - 1)) & !(PAGE - 1);
    f.set_word(PAGE_BASE, base);
    for i in 0..PAGE_PRELOAD {
        let b = h.r8(base + i);
        f.set_byte(PAGE_BUF + i as isize, b);
    }
    Ok(())
}

/// Act on the record in the frame.
fn apply_record<H: Hw>(h: &mut H, f: &mut Frame) -> Result<(), Stop> {
    match f.byte(TYPE) {
        0 => {
            let mut i = 0;
            while i < f.byte(LEN) as u32 {
                let addr = f
                    .word(SEGMENT_BASE)
                    .wrapping_add(f.word(LINEAR_BASE))
                    .wrapping_add(f.half(ADDR) as u32)
                    .wrapping_add(i);
                let mut off = addr.wrapping_sub(f.word(PAGE_BASE)) as i32;
                if !(0..PAGE as i32).contains(&off) {
                    load_page(h, f, addr)?;
                    off = addr.wrapping_sub(f.word(PAGE_BASE)) as i32;
                }
                f.set_byte(PAGE_BUF + off as isize, f.byte(DATA + i as isize));
                i += 1;
            }
        }
        2 => f.set_word(SEGMENT_BASE, (f.half(EXT) as u32) << 4),
        4 => f.set_word(LINEAR_BASE, (f.half(EXT) as u32) << 16),
        _ => {}
    }
    Ok(())
}

/// Receive and apply records until something stops the pass.
fn run_records<H: Hw>(h: &mut H, f: &mut Frame) -> Stop {
    let mut got = read_record(h, f);
    loop {
        if let Err(stop) = got {
            return stop;
        }
        if let Err(stop) = apply_record(h, f) {
            return stop;
        }
        f.set_word(RECORDS, f.word(RECORDS) + 1);
        got = read_record(h, f);
    }
}

/// One pass of the recovery loader. It ends by printing the stop letter, the
/// count of records applied and a second counter that is never changed.
pub fn recover<H: Hw>(h: &mut H) {
    let mode = find_line_rate(h);
    let mut f = Frame::new(mode);
    set_flash_write(h, true);
    let stop = run_records(h, &mut f);
    // The stock's final flush passes address 0, which the range check always
    // refuses, so the last buffered page is never written.
    let _ = load_page(h, &mut f, 0);
    set_flash_write(h, false);
    tx(h, stop.reported());
    print_dec(h, f.word(RECORDS));
    tx(h, b'-');
    print_dec(h, f.word(SPARE));
    tx(h, b'\n');
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    /// One device access: (is a write, width, address, value).
    type Ev = (bool, u8, u32, u32);

    enum Line {
        Byte(u8),
        Err(u8),
    }

    /// UART A as a queue, plus misc register and flash. An error shows on the
    /// next status read (a transmit poll counts) and is then dropped. Script
    /// bytes are themselves; control characters 1..=7 are line errors.
    struct Bus {
        log: Vec<Ev>,
        queue: VecDeque<Line>,
        thre: bool,
        regs: HashMap<u32, u8>,
        flash: Vec<u8>,
    }

    impl Bus {
        fn new(script: &str) -> Bus {
            let errors = [0, 0x10, 0x08, 0x04, 0x02, 0x0c, 0x06, 0x1e];
            let queue = script
                .bytes()
                .map(|c| if (1..8).contains(&c) { Line::Err(errors[c as usize]) } else { Line::Byte(c) })
                .collect();
            let flash = (0x4000..0x80000usize).map(|i| (i * 7 + 3) as u8).collect();
            Bus { log: vec![], queue, thre: true, regs: HashMap::new(), flash }
        }

        fn preset(&mut self, addr: u32, v: u32) {
            for (i, b) in v.to_be_bytes().into_iter().enumerate() {
                self.regs.insert(addr + i as u32, b);
            }
        }

        fn flash_index(addr: u32) -> Option<usize> {
            (regs::FLASH_WRITABLE_FROM..regs::FLASH_END).contains(&addr).then(|| (addr - regs::FLASH_WRITABLE_FROM) as usize)
        }

        /// Bytes sent while the divisor latch is closed.
        fn sent(&self) -> Vec<u8> {
            let mut latch = false;
            let mut out = vec![];
            for &(w, _, a, v) in &self.log {
                if w && a == regs::UART_LCR {
                    latch = v & 0x80 != 0;
                } else if w && a == regs::UART_DATA && !latch {
                    out.push(v as u8);
                }
            }
            out
        }

        fn flash_stores(&self) -> Vec<(u32, u8)> {
            let stores = self.log.iter().filter(|e| e.0 && Self::flash_index(e.2).is_some());
            stores.map(|e| (e.2, e.3 as u8)).collect()
        }
    }

    impl Hw for Bus {
        fn r8(&mut self, addr: u32) -> u8 {
            let v = match addr {
                regs::UART_LSR => {
                    let mut v = if self.thre { regs::LSR_TX_EMPTY } else { 0 };
                    match self.queue.front() {
                        Some(Line::Byte(_)) => v |= regs::LSR_DATA_READY,
                        Some(&Line::Err(bits)) => {
                            v |= bits;
                            self.queue.pop_front();
                        }
                        None => {}
                    }
                    v
                }
                regs::UART_DATA => match self.queue.front() {
                    Some(&Line::Byte(b)) => {
                        self.queue.pop_front();
                        b
                    }
                    _ => 0,
                },
                _ => match Self::flash_index(addr) {
                    Some(i) => self.flash[i],
                    None => self.regs.get(&addr).copied().unwrap_or(0),
                },
            };
            self.log.push((false, 1, addr, v as u32));
            v
        }

        fn r32(&mut self, addr: u32) -> u32 {
            let v = u32::from_be_bytes([0, 1, 2, 3].map(|i| self.regs.get(&(addr + i)).copied().unwrap_or(0)));
            self.log.push((false, 4, addr, v));
            v
        }

        fn w8(&mut self, addr: u32, v: u8) {
            self.log.push((true, 1, addr, v as u32));
            match Self::flash_index(addr) {
                Some(i) => self.flash[i] = v,
                None => {
                    self.regs.insert(addr, v);
                }
            }
        }

        fn w32(&mut self, addr: u32, v: u32) {
            self.log.push((true, 4, addr, v));
            self.preset(addr, v);
        }

        fn call(&mut self, _: u32, _: u32, _: u32, _: i32) -> u32 {
            unreachable!()
        }
    }

    fn digest(log: &[Ev]) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for &(w, width, addr, v) in log {
            let bytes = [&[w as u8, width][..], &addr.to_be_bytes(), &v.to_be_bytes()].concat();
            h = bytes.iter().fold(h, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        }
        h
    }

    fn frame_digest(f: &Frame) -> u64 {
        f.0.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
    }

    fn frame(spec: &[(usize, &[u8])]) -> Frame {
        let mut f = Frame([0; FRAME_LEN]);
        for &(off, data) in spec {
            f.0[off..off + data.len()].copy_from_slice(data);
        }
        f
    }

    /// The stock's return code for a stop: line errors come unshifted.
    fn raw(r: Result<(), Stop>) -> u32 {
        match r {
            Ok(()) => 0,
            Err(Stop::Break) => 0x3e,
            Err(Stop::Framing) => 0x46,
            Err(Stop::Parity) => 0x50,
            Err(Stop::Overrun) => 0x4f,
            Err(Stop::Checksum) => 0x5800,
            Err(Stop::EndOfFile) => 0x2400,
            Err(Stop::Range) => 0x4100,
        }
    }

    fn hex_record(typ: u8, addr: u16, data: &[u8]) -> String {
        let mut body = vec![data.len() as u8, (addr >> 8) as u8, addr as u8, typ];
        body.extend_from_slice(data);
        body.push(body.iter().fold(0u8, |s, &b| s.wrapping_add(b)).wrapping_neg());
        format!(":{}", body.iter().map(|b| format!("{b:02X}")).collect::<String>())
    }

    const PAGE: [u8; 256] = {
        let mut a = [0u8; 256];
        let mut i = 0;
        while i < 256 {
            a[i] = i as u8;
            i += 1;
        }
        a
    };

    #[test]
    fn decimal_printer() {
        for &(n, text) in DEC {
            let mut bus = Bus::new("");
            print_dec(&mut bus, n);
            assert_eq!(bus.sent(), text);
        }
        let mut bus = Bus::new("");
        print_dec(&mut bus, 10);
        assert_eq!(bus.log, DEC_10_LOG);
    }

    #[test]
    fn line_status_decoding() {
        for &(script, code, n, hash) in RX {
            let mut bus = Bus::new(script);
            let got = rx(&mut bus);
            match got {
                Ok(b) => assert_eq!(b as u32, code),
                Err(stop) => assert_eq!(stop.letter() as u32, code >> 8),
            }
            assert_eq!((bus.log.len(), digest(&bus.log)), (n, hash), "{script:?}");
        }
    }

    #[test]
    fn status_polls_spin_on_a_stale_read() {
        let mut bus = Bus::new("");
        assert!(catch_unwind(AssertUnwindSafe(|| rx(&mut bus))).is_err());
        assert_eq!(bus.log, RX_STALL_LOG);
        let mut bus = Bus::new("");
        bus.thre = false;
        assert!(catch_unwind(AssertUnwindSafe(|| tx(&mut bus, b'A'))).is_err());
        assert_eq!(bus.log, TX_STALL_LOG);
    }

    #[test]
    fn flash_write_enable_touches_both_halves() {
        for (on, expect) in [(true, FLASH_WRITE_ON), (false, FLASH_WRITE_OFF)] {
            let mut bus = Bus::new("");
            bus.preset(regs::MACE_ISA_MISC, 0x1234_5678);
            bus.preset(regs::MACE_ISA_MISC + 4, 0x31);
            set_flash_write(&mut bus, on);
            assert_eq!(bus.log, expect);
        }
    }

    #[test]
    fn line_rate_search() {
        for (i, &(script, mode, text, n, hash)) in RATE.iter().enumerate() {
            let mut bus = Bus::new(script);
            let got = find_line_rate(&mut bus);
            assert_eq!(got == Mode::Check, mode == 1, "{script:?}");
            assert_eq!(bus.sent(), text, "{script:?}");
            assert_eq!((bus.log.len(), digest(&bus.log)), (n, hash), "{script:?}");
            if i == 0 {
                assert_eq!(bus.log[..FIRST_PROMPT_INIT.len()], *FIRST_PROMPT_INIT);
            }
        }
    }

    #[test]
    fn record_decoding() {
        for &(mode, script, code, snap, text, n, hash) in READ {
            let mut bus = Bus::new(script);
            let mut f = frame(&[(MODE as usize, &mode.to_be_bytes())]);
            let got = read_record(&mut bus, &mut f);
            let d = f.0[DATA as usize..DATA as usize + 4].try_into().unwrap();
            let seen = [
                f.byte(LEN) as u32,
                f.byte(TYPE) as u32,
                f.half(ADDR) as u32,
                f.half(EXT) as u32,
                f.byte(CHECK) as u32,
                u32::from_be_bytes(d),
                f.word(NIBBLES),
                f.word(SUM),
            ];
            assert_eq!((raw(got), seen), (code, snap), "{script:?}");
            assert_eq!(bus.sent(), text, "{script:?}");
            assert_eq!((bus.log.len(), digest(&bus.log)), (n, hash), "{script:?}");
        }
    }

    #[test]
    fn record_application_and_page_writes() {
        for &(name, spec, code, n, hash, fhash, text) in APPLY {
            let mut bus = Bus::new("");
            let mut f = frame(spec);
            let got = apply_record(&mut bus, &mut f);
            assert_eq!(raw(got), code, "{name}");
            assert_eq!((bus.log.len(), digest(&bus.log)), (n, hash), "{name}");
            assert_eq!(frame_digest(&f), fhash, "{name}");
            assert_eq!(bus.sent(), text, "{name}");
            if name == "next_page" {
                assert_eq!(bus.log[..NEXT_PAGE_HEAD.len()], *NEXT_PAGE_HEAD);
                assert_eq!(bus.log[bus.log.len() - NEXT_PAGE_TAIL.len()..], *NEXT_PAGE_TAIL);
            }
        }
    }

    #[test]
    fn whole_passes() {
        for &(name, script, text, n, hash, stores) in PASS {
            let mut bus = Bus::new(script);
            recover(&mut bus);
            assert_eq!(bus.sent(), text, "{name}");
            assert_eq!((bus.log.len(), digest(&bus.log), bus.flash_stores().len()), (n, hash, stores), "{name}");
        }
    }

    #[test]
    fn flash_programming_sequence_for_two_pages() {
        let (_, script, ..) = *PASS.iter().find(|p| p.0 == "two_pages").unwrap();
        let mut bus = Bus::new(script);
        recover(&mut bus);
        let stores = bus.flash_stores();
        assert_eq!(stores[..TWO_PAGES_STORES.len()], *TWO_PAGES_STORES);
        let page: Vec<u8> = stores[..256].iter().map(|s| s.1).collect();
        let h = page.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        assert_eq!((stores.len(), h), (TWO_PAGES_FLASH_WRITES, TWO_PAGES_PAGE_DIGEST));
        let misc: Vec<Ev> = bus.log.iter().copied().filter(|e| (regs::MACE_ISA_MISC..regs::MACE_ISA_MISC + 8).contains(&e.2)).collect();
        assert_eq!(misc, TWO_PAGES_MISC);
    }

    #[test]
    fn progress_line_wraps_after_sixty_four_pages() {
        let mut script = String::from("SLD") + &hex_record(4, 0, &[0xbf, 0xc0]);
        for i in 0..66u16 {
            script += &hex_record(0, 0x4000 + 0x100 * i, &[i as u8]);
        }
        script += &hex_record(1, 0, &[]);
        let mut bus = Bus::new(&script);
        recover(&mut bus);
        let (text, n, hash, stores) = MANY_PAGES;
        assert_eq!(bus.sent(), text);
        assert_eq!((bus.log.len(), digest(&bus.log), bus.flash_stores().len()), (n, hash, stores));
    }

    // Recorded once from the stock routines under Unicorn with the UART queue of `Bus`.

    // print_dec: (value, printed text)
    const DEC: &[(u32, &[u8])] = &[(0, b"0"), (7, b"7"), (10, b"10"), (9600, b"9600"), (4294967295, b"4294967295")];
    const DEC_10_LOG: &[Ev] = &[(false, 1, 0xbf390507, 0x20), (true, 1, 0xbf390007, 0x31), (false, 1, 0xbf390507, 0x20), (true, 1, 0xbf390007, 0x30)];
    // rx: (script, raw return code of the stock, access log digest, access count)
    const RX: &[(&str, u32, usize, u64)] = &[
        ("A", 0x41, 2, 0x1219d6e3a0526aa4),
        ("\x01", 0x3e00, 1, 0x2366dbc7b6177986),
        ("\x02", 0x4600, 1, 0x2366f3c7b617a24e),
        ("\x03", 0x5000, 1, 0x2366efc7b6179b82),
        ("\x04", 0x4f00, 1, 0x2366e9c7b6179150),
        ("\x05", 0x4600, 1, 0x2366f7c7b617a91a),
        ("\x06", 0x5000, 1, 0x2366edc7b617981c),
        ("\x07", 0x3e00, 1, 0x2366e5c7b6178a84),
    ];
    const TX_STALL_LOG: &[Ev] = &[(false, 1, 0xbf390507, 0x0), (false, 1, 0xbf390507, 0x0)];
    const RX_STALL_LOG: &[Ev] = &[(false, 1, 0xbf390507, 0x20)];
    // set_flash_write: preset (high, low) words, then on/off logs
    const FLASH_WRITE_ON: &[Ev] = &[(false, 4, 0xbf31000c, 0x31), (false, 4, 0xbf310008, 0x12345678), (true, 4, 0xbf31000c, 0x31), (true, 4, 0xbf310008, 0x12345678)];
    const FLASH_WRITE_OFF: &[Ev] = &[(false, 4, 0xbf310008, 0x12345678), (false, 4, 0xbf31000c, 0x31), (true, 4, 0xbf31000c, 0x30), (true, 4, 0xbf310008, 0x12345678)];
    // find_line_rate: (script, mode result, tx, access count, digest)
    const RATE: &[(&str, u32, &[u8], usize, u64)] = &[
        ("SLD", 0, b"\n\rSL-9600-8E>", 43, 0xf66bccbdf35a4dca),
        ("SLH", 1, b"\n\rSL-9600-8E>", 43, 0xdd507419b2397b96),
        ("x\x01x\x02abcx\x01x\x01x\x01x\x01SLD", 0, b"\n\rSL-9600-8E>\n\rSL-19200-8E>F\n\rSL-19200-8E>\n\rSL-19200-8E>\n\rSL-38400-8E>\n\rSL-57600-8E>\n\rSL-115200-8E>\n\rSL-4800-8E>", 330, 0x1cecbd2641f4ac07),
    ];
    const FIRST_PROMPT_INIT: &[Ev] = &[(true, 1, 0xbf390307, 0x80), (true, 1, 0xbf390007, 0xc), (true, 1, 0xbf390107, 0x0), (true, 1, 0xbf390307, 0x1b), (true, 1, 0xbf390107, 0x0), (true, 1, 0xbf390407, 0x3), (true, 1, 0xbf390207, 0x7), (false, 1, 0xbf390507, 0x21)];
    // read_record: (mode, script, raw return code, snapshot, tx, access count, digest)
    // snapshot = (len, type, addr, ext, check, first four data bytes, nibble index, sum)
    const READ: &[(u32, &str, u32, [u32; 8], &[u8], usize, u64)] = &[
        (0, ":0400000001020304F2", 0x0, [4, 0, 0x0, 0x0, 242, 0x01020304, 0, 0x0], b"", 42, 0x67d39e3fc7fdaa85),
        (0, ":0400000001020304F0", 0x5800, [4, 0, 0x0, 0x0, 240, 0x01020304, 0, 0xfe000000], b"", 42, 0x42dd32b4c313482b),
        (0, ":00000001FF\n", 0x2400, [0, 1, 0x0, 0x0, 255, 0x00000000, 0, 0x0], b"", 26, 0xbaf71c2b4a1ab22),
        (0, ":0400000001020304f2", 0x0, [4, 0, 0x0, 0x0, 242, 0x01020304, 0, 0x0], b"", 42, 0x4ff947b420b7fe25),
        (0, ":00000000FF:", 0x5800, [0, 0, 0x0, 0x0, 255, 0xf0000000, 0, 0xff000000], b"", 28, 0x394fb5ffb4fbeb65),
        (0, ":02000004BFC07B", 0x0, [2, 4, 0x0, 0xbfc0, 123, 0x00000000, 0, 0x0], b"", 34, 0x1f91bbf26f86ea75),
        (0, ":020000020123D8", 0x0, [2, 2, 0x0, 0x123, 216, 0x00000000, 0, 0x0], b"", 34, 0x8a83e6c28ad4d345),
        (0, ":0000000300", 0x5800, [0, 3, 0x0, 0x0, 0, 0x00000000, 0, 0x3000000], b"", 22, 0x6cffce8630521940),
        (0, "zz:020010000908DD", 0x0, [2, 0, 0x10, 0x0, 221, 0x09080000, 0, 0x0], b"", 38, 0x97597fd9adb009b7),
        (0, ":0400000001z20304F2", 0x5800, [4, 0, 0x0, 0x0, 242, 0x01120304, 0, 0x10000000], b"", 42, 0xeea8968de0f95c67),
        (0, "\x02", 0x46, [0, 0, 0x0, 0x0, 0, 0x00000000, 0, 0x0], b"", 5, 0x5f8fcd14fdee54b2),
        (0, ":\x03", 0x50, [0, 0, 0x0, 0x0, 0, 0x00000000, 0, 0x0], b"", 7, 0x34894db0e1fcca1a),
        (0, ":04\x02", 0x5800, [4, 0, 0x0, 0x0, 0, 0x00000000, 0, 0x4000000], b"", 11, 0x2a964c9a5f25d8ee),
        (0, "\x01", 0x3e, [0, 0, 0x0, 0x0, 0, 0x00000000, 0, 0x0], b"", 5, 0xa3b5c0390cb2836a),
        (0, ":\x04", 0x4f, [0, 0, 0x0, 0x0, 0, 0x00000000, 0, 0x0], b"", 7, 0x32be391f175294),
        (1, ":0400000001020304F2x\x02", 0x46, [4, 0, 0x0, 0x0, 242, 0x01020304, 0, 0x0], b"0>0>", 57, 0xac1fa75f063ca140),
        (1, ":00000001FFx\x01", 0x3e, [0, 1, 0x0, 0x0, 255, 0x00000000, 0, 0x0], b"0>0>", 41, 0xf656c857902a559b),
    ];
    // apply_record: (frame spec, raw return code, access count, access digest, frame digest, tx)
    const APPLY: &[(&str, &[(usize, &[u8])], u32, usize, u64, u64, &[u8])] = &[
        ("segment", &[(0x11d, &[0x2]), (0x11a, &[0x1, 0x23])], 0x0, 0, 0xcbf29ce484222325, 0x4b107301b387b4fd, b""),
        ("linear", &[(0x11d, &[0x4]), (0x11a, &[0xbf, 0xc0])], 0x0, 0, 0xcbf29ce484222325, 0x5ecedd0227ffdb49, b""),
        ("in_page", &[(0x0, &[0xbf, 0xc0, 0x41, 0x0]), (0x4, &PAGE), (0x11c, &[0x2]), (0x118, &[0x41, 0x80]), (0x11f, &[0xaa, 0xbb]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x0, 0, 0xcbf29ce484222325, 0xf8378bd7b1cd0f2, b""),
        ("next_page", &[(0x0, &[0xbf, 0xc0, 0x40, 0x0]), (0x4, &PAGE), (0x11c, &[0x2]), (0x118, &[0x41, 0x0]), (0x11f, &[0xaa, 0xbb]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x0, 322, 0x7f5114448ad2c1fb, 0xdbf7b85ba902ef5f, b"."),
        ("first_page", &[(0x11c, &[0x3]), (0x118, &[0x40, 0x0]), (0x11f, &[0x1, 0x2, 0x3]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x0, 64, 0x9e25d1ab60f6d825, 0x221e4b3effe3172, b""),
        ("below_flash", &[(0x11c, &[0x1]), (0x118, &[0x3f, 0xff]), (0x11f, &[0x7]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x4100, 0, 0xcbf29ce484222325, 0xce179ce860fd7074, b""),
        ("unaligned", &[(0x11c, &[0x2]), (0x118, &[0x40, 0x10]), (0x11f, &[0x5, 0x6]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x0, 386, 0x49fb32de9bf9237b, 0xf2472af2da41ac60, b"."),
        ("segment_base", &[(0x11c, &[0x1]), (0x118, &[0x0, 0x20]), (0x11f, &[0x55]), (0x170, &[0x0, 0x0, 0xf, 0xe0]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x4100, 0, 0xcbf29ce484222325, 0xc9e020e00ba0ebb3, b""),
        ("second_dot_line", &[(0x0, &[0xbf, 0xc0, 0x40, 0x0]), (0x4, &PAGE), (0x108, &[0x0, 0x0, 0x0, 0x3f]), (0x11c, &[0x1]), (0x118, &[0x41, 0x0]), (0x11f, &[0x1]), (0x174, &[0xbf, 0xc0, 0x0, 0x0])], 0x0, 324, 0x3ed5b80839ad0f49, 0x5f5b89e2e8e97bf1, b"\n."),
    ];
    // next_page access log head and tail
    const NEXT_PAGE_HEAD: &[Ev] = &[(true, 1, 0xbfc04000, 0x0), (true, 1, 0xbfc04001, 0x1), (true, 1, 0xbfc04002, 0x2), (true, 1, 0xbfc04003, 0x3)];
    const NEXT_PAGE_TAIL: &[Ev] = &[(true, 1, 0xbfc040fe, 0xfe), (true, 1, 0xbfc040ff, 0xff), (false, 1, 0xbf390507, 0x20), (true, 1, 0xbf390007, 0x2e), (false, 1, 0xbfc04100, 0x3), (false, 1, 0xbfc04101, 0xa), (false, 1, 0xbfc04102, 0x11), (false, 1, 0xbfc04103, 0x18), (false, 1, 0xbfc04104, 0x1f), (false, 1, 0xbfc04105, 0x26), (false, 1, 0xbfc04106, 0x2d), (false, 1, 0xbfc04107, 0x34), (false, 1, 0xbfc04108, 0x3b), (false, 1, 0xbfc04109, 0x42), (false, 1, 0xbfc0410a, 0x49), (false, 1, 0xbfc0410b, 0x50), (false, 1, 0xbfc0410c, 0x57), (false, 1, 0xbfc0410d, 0x5e), (false, 1, 0xbfc0410e, 0x65), (false, 1, 0xbfc0410f, 0x6c), (false, 1, 0xbfc04110, 0x73), (false, 1, 0xbfc04111, 0x7a), (false, 1, 0xbfc04112, 0x81), (false, 1, 0xbfc04113, 0x88), (false, 1, 0xbfc04114, 0x8f), (false, 1, 0xbfc04115, 0x96), (false, 1, 0xbfc04116, 0x9d), (false, 1, 0xbfc04117, 0xa4), (false, 1, 0xbfc04118, 0xab), (false, 1, 0xbfc04119, 0xb2), (false, 1, 0xbfc0411a, 0xb9), (false, 1, 0xbfc0411b, 0xc0), (false, 1, 0xbfc0411c, 0xc7), (false, 1, 0xbfc0411d, 0xce), (false, 1, 0xbfc0411e, 0xd5), (false, 1, 0xbfc0411f, 0xdc), (false, 1, 0xbfc04120, 0xe3), (false, 1, 0xbfc04121, 0xea), (false, 1, 0xbfc04122, 0xf1), (false, 1, 0xbfc04123, 0xf8), (false, 1, 0xbfc04124, 0xff), (false, 1, 0xbfc04125, 0x6), (false, 1, 0xbfc04126, 0xd), (false, 1, 0xbfc04127, 0x14), (false, 1, 0xbfc04128, 0x1b), (false, 1, 0xbfc04129, 0x22), (false, 1, 0xbfc0412a, 0x29), (false, 1, 0xbfc0412b, 0x30), (false, 1, 0xbfc0412c, 0x37), (false, 1, 0xbfc0412d, 0x3e), (false, 1, 0xbfc0412e, 0x45), (false, 1, 0xbfc0412f, 0x4c), (false, 1, 0xbfc04130, 0x53), (false, 1, 0xbfc04131, 0x5a), (false, 1, 0xbfc04132, 0x61), (false, 1, 0xbfc04133, 0x68), (false, 1, 0xbfc04134, 0x6f), (false, 1, 0xbfc04135, 0x76), (false, 1, 0xbfc04136, 0x7d), (false, 1, 0xbfc04137, 0x84), (false, 1, 0xbfc04138, 0x8b), (false, 1, 0xbfc04139, 0x92), (false, 1, 0xbfc0413a, 0x99), (false, 1, 0xbfc0413b, 0xa0), (false, 1, 0xbfc0413c, 0xa7), (false, 1, 0xbfc0413d, 0xae), (false, 1, 0xbfc0413e, 0xb5), (false, 1, 0xbfc0413f, 0xbc)];
    // recover: (name, script, tx, access count, digest, flash writes count)
    const PASS: &[(&str, &str, &[u8], usize, u64, usize)] = &[
        ("eof", "SLD:00000001FF", b"\n\rSL-9600-8E>$0-0\n", 87, 0xc0c34664f87d4288, 0),
        ("two_pages", "SLD:02000004BFC07B:0440000001020304B2:02410000AABB58:00000001FF", b"\n\rSL-9600-8E>.$3-0\n", 583, 0xbd70a1ff28bc4f2e, 256),
        ("checksum", "SLD:02000004BFC07B:02400000010200", b"\n\rSL-9600-8E>X1-0\n", 129, 0xfc31b8978ef7f967, 0),
        ("out_of_range", "SLD:02000004BFC07B:0100100001EE:00000001FF", b"\n\rSL-9600-8E>A1-0\n", 125, 0xd3fb59f422dfe96b, 0),
        ("break", "SLD:02000004BFC07B\x01", b"\n\rSL-9600-8E>\x001-0\n", 100, 0xd8dd584ea33f498f, 0),
        ("framing_mid_record", "SLD:02000004BFC07B:04\x02", b"\n\rSL-9600-8E>X1-0\n", 106, 0x82f5ae037cb7beb, 0),
        ("check_mode", "SLH:0140000001BEx\x03", b"\n\rSL-9600-8E>0>0>\x000-0\n", 106, 0x64306a046120e3ff, 0),
    ];
    // 66 one-byte records, one per page: (tx, access count, digest, flash stores)
    const MANY_PAGES: (&[u8], usize, u64, usize) = (b"\n\rSL-9600-8E>...............................................................\n..$67-0\n", 23099, 0xe2d66c255f538448, 16640);
    // two_pages: flash stores, first 8 and count
    const TWO_PAGES_STORES: &[(u32, u8)] = &[(0xbfc04000, 0x01), (0xbfc04001, 0x02), (0xbfc04002, 0x03), (0xbfc04003, 0x04), (0xbfc04004, 0x1f), (0xbfc04005, 0x26), (0xbfc04006, 0x2d), (0xbfc04007, 0x34)];
    const TWO_PAGES_MISC: &[Ev] = &[(false, 4, 0xbf31000c, 0x0), (false, 4, 0xbf310008, 0x0), (true, 4, 0xbf31000c, 0x1), (true, 4, 0xbf310008, 0x0), (false, 4, 0xbf310008, 0x0), (false, 4, 0xbf31000c, 0x1), (true, 4, 0xbf31000c, 0x0), (true, 4, 0xbf310008, 0x0)];
    const TWO_PAGES_FLASH_WRITES: usize = 256;
    // first page stored: bytes 0..4 data, 4..64 flash pattern, rest zero (digest of the 256 values)
    const TWO_PAGES_PAGE_DIGEST: u64 = 0x12a8445e63a675e9;
}
