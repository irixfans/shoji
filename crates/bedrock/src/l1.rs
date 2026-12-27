//! The brick's L1 controller as a node's software reaches it: a 16550-style UART carrying framed request
//! and reply messages (chips `devices/l1/host-link.md`; the framing, message and address layouts are
//! **established** from Linux's SN1 `l1.c` and IRIX's `l1.o`). Used for what an IP35 board keeps only in
//! its controller: the station address and the display text.
//!
//! The PROM already set the UART up, so nothing here programs the divisor.

use crate::pi::RT_HZ;

/// The UART as the node sees it: eight registers, one byte each, and the Bedrock's real-time counter for timeouts.
pub trait Uart {
    fn read(&mut self, reg: u8) -> u8;
    fn write(&mut self, reg: u8, v: u8);
    /// The real-time counter, [`RT_HZ`] ticks a second.
    fn ticks(&mut self) -> u64;
}

/// 16550 register indexes (host-link.md, "The register file").
pub const REG_DATA: u8 = 0;
pub const REG_LSR: u8 = 5;
pub const LSR_RX_READY: u8 = 1;
pub const LSR_TX_EMPTY: u8 = 0x20;

/// Where the UART is: node 0's remote register window of Hub special space, `0x3000_0000 + 0x80`, and 8 bytes a register
/// (software expectation: OpenBSD `hub.h`; the stock PROM's own client uses it too).
pub const UART_SPECIAL_BASE: u64 = 0x3000_0080;
/// The same inside the 16 MiB page at `0x3000_0000`.
pub const UART_BASE_OFFSET: u32 = 0x80;
pub const UART_STRIDE: u64 = 8;

/// The UART of whichever node `nasid` names (node 0 for a one-node board) through an [`mmio::Io`]: one doubleword a register, the byte in its low
/// lane, so a little-endian processor reads and writes it reversed ([`crate::REG_SWAP`]).
pub struct IoUart<'a, B: mmio::Io> {
    pub io: &'a mut B,
    pub nasid: u8,
}

impl<B: mmio::Io> IoUart<'_, B> {
    fn at(&self, reg: u8) -> u64 {
        mmio::SPECIAL_SPACE | (u64::from(self.nasid) << crate::NASID_SHIFT) | (UART_SPECIAL_BASE + u64::from(reg) * UART_STRIDE)
    }
}

impl<B: mmio::Io> Uart for IoUart<'_, B> {
    fn read(&mut self, reg: u8) -> u8 {
        let v = self.io.io_read(self.at(reg), 8);
        (if crate::REG_SWAP { v.swap_bytes() } else { v }) as u8
    }
    fn write(&mut self, reg: u8, v: u8) {
        let v = u64::from(v);
        self.io.io_write(self.at(reg), 8, if crate::REG_SWAP { v.swap_bytes() } else { v });
    }
    fn ticks(&mut self) -> u64 {
        let v = self.io.io_read(crate::PI + crate::pi::RT_COUNT, 8);
        (if crate::REG_SWAP { v.swap_bytes() } else { v }) & crate::rate::RT_MASK
    }
}

const FLAG: u8 = 0x7e;
const ESC: u8 = 0x7d;
/// A message subchannel: the first command subchannel (`BRL1_CMD_SUBCH`).
const SUBCH: u8 = 16;
const TYPE_REQUEST: u8 = 0x00;
const TYPE_RESPONSE: u8 = 0x20;
/// The local brick's L1, general-request task (`L1_ADDR_LOCAL | 6`), and its command interpreter (task 3).
const TARGET: u32 = 0x0fff_f000 | 6;
const TARGET_INTERP: u32 = 0x0fff_f000 | 3;

/// The longest frame body the link carries.
pub const MAX_BODY: usize = 127;
/// Per byte, how long to wait for the L1: 200 ms.
const BYTE_TICKS: u64 = RT_HZ / 5;
/// For one whole reply: 2 s.
const REPLY_TICKS: u64 = RT_HZ * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The L1 did not answer in time (no controller, or a UART nobody set up).
    Timeout,
    /// The frame or the message inside it did not parse.
    Malformed,
    /// The L1 answered with a negative status (-104 is "not available").
    Status(i32),
    /// The request did not fit a frame.
    TooLong,
    /// The controller served the placeholder an unprogrammed EEPROM carries, not a station address.
    Unprogrammed,
}

impl Error {
    pub fn reason(self) -> &'static str {
        match self {
            Error::Timeout => "the L1 did not answer",
            Error::Malformed => "the L1's reply did not parse",
            Error::Status(-104) => "the L1 has no such data (-104)",
            Error::Status(_) => "the L1 refused the request",
            Error::TooLong => "the request did not fit a frame",
            Error::Unprogrammed => "the EEPROM is unprogrammed (placeholder address)",
        }
    }
}

/// 16-bit reflected CRC, polynomial 0x8408, as the link uses it (update, before the final complement).
pub fn crc16(mut crc: u16, byte: u8) -> u16 {
    crc ^= u16::from(byte);
    for _ in 0..8 {
        crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8408 } else { crc >> 1 };
    }
    crc
}

/// A request argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg<'a> {
    Int(u32),
    /// ASCII text, sent NUL-terminated.
    Text(&'a [u8]),
}

/// A request body: target word, request code, and for arguments a count byte and each argument tagged.
pub fn request_body(code: u16, args: &[Arg], out: &mut [u8; MAX_BODY]) -> Result<usize, Error> {
    request_body_to(TARGET, code, args, out)
}

fn request_body_to(target: u32, code: u16, args: &[Arg], out: &mut [u8; MAX_BODY]) -> Result<usize, Error> {
    let mut n = 0;
    let mut put = |bytes: &[u8], n: &mut usize| -> Result<(), Error> {
        out.get_mut(*n..*n + bytes.len()).ok_or(Error::TooLong)?.copy_from_slice(bytes);
        *n += bytes.len();
        Ok(())
    };
    put(&target.to_be_bytes(), &mut n)?;
    put(&code.to_be_bytes(), &mut n)?;
    if !args.is_empty() {
        put(&[args.len() as u8], &mut n)?;
        for a in args {
            match *a {
                Arg::Int(v) => {
                    put(&[0], &mut n)?;
                    put(&v.to_be_bytes(), &mut n)?;
                }
                Arg::Text(t) => {
                    put(&[1], &mut n)?;
                    put(t, &mut n)?;
                    put(&[0], &mut n)?;
                }
            }
        }
    }
    Ok(n)
}

/// The bytes of one frame: flag, header, escaped body and check, flag. At most `2 * MAX_BODY + 8` long.
pub fn frame(header: u8, body: &[u8], out: &mut [u8]) -> usize {
    let mut n = 0;
    let mut put = |b: u8, esc: bool, n: &mut usize| {
        if esc && (b == FLAG || b == ESC) {
            out[*n] = ESC;
            out[*n + 1] = b ^ 0x20;
            *n += 2;
        } else {
            out[*n] = b;
            *n += 1;
        }
    };
    put(FLAG, false, &mut n);
    put(header, false, &mut n);
    let mut crc = crc16(0xffff, header);
    for &b in body {
        crc = crc16(crc, b);
        put(b, true, &mut n);
    }
    let crc = !crc;
    put(crc as u8, true, &mut n);
    put((crc >> 8) as u8, true, &mut n);
    put(FLAG, false, &mut n);
    n
}

/// One reply: status, then typed fields.
pub struct Reply {
    buf: [u8; MAX_BODY + 3],
    len: usize,
}

/// A reply field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field<'a> {
    Int(u32),
    /// An ASCII string without its NUL.
    Text(&'a [u8]),
    Bytes(&'a [u8]),
}

impl Reply {
    fn fields(&self) -> &[u8] {
        &self.buf[5.min(self.len)..self.len]
    }

    /// The `n`th field, or `None` if the reply has fewer or one is cut short.
    pub fn field(&self, n: usize) -> Option<Field<'_>> {
        let mut rest = self.fields();
        for i in 0.. {
            let (&tag, tail) = rest.split_first()?;
            let (f, after) = match tag {
                0x00 => (Field::Int(u32::from_be_bytes(tail.get(..4)?.try_into().ok()?)), tail.get(4..)?),
                0x01 => {
                    let end = tail.iter().position(|&b| b == 0)?;
                    (Field::Text(&tail[..end]), &tail[end + 1..])
                }
                t if t & 0x80 != 0 => {
                    let k = usize::from(t & 0x7f);
                    (Field::Bytes(tail.get(..k)?), tail.get(k..)?)
                }
                _ => return None,
            };
            if i == n {
                return Some(f);
            }
            rest = after;
        }
        None
    }
}

fn wait<U: Uart>(u: &mut U, bit: u8, deadline: u64) -> Result<(), Error> {
    while u.read(REG_LSR) & bit == 0 {
        if u.ticks() > deadline {
            return Err(Error::Timeout);
        }
    }
    Ok(())
}

fn send<U: Uart>(u: &mut U, bytes: &[u8]) -> Result<(), Error> {
    for &b in bytes {
        let at = u.ticks();
        wait(u, LSR_TX_EMPTY, at + BYTE_TICKS)?;
        u.write(REG_DATA, b);
    }
    Ok(())
}

/// Takes frames off the wire until one answers on our subchannel. Frames of other kinds (events, other subchannels) are dropped.
fn receive<U: Uart>(u: &mut U) -> Result<Reply, Error> {
    let start = u.ticks();
    let mut raw = [0u8; MAX_BODY + 6];
    let (mut n, mut inside, mut esc) = (0usize, false, false);
    loop {
        let at = u.ticks();
        if at > start + REPLY_TICKS {
            return Err(Error::Timeout);
        }
        wait(u, LSR_RX_READY, at + BYTE_TICKS)?;
        let b = u.read(REG_DATA);
        match (b, inside) {
            (FLAG, false) => {
                inside = true;
                n = 0;
                esc = false;
            }
            (FLAG, true) if n == 0 => {}
            (FLAG, true) => {
                let ok = !esc && n >= 3 && raw[0] == TYPE_RESPONSE | SUBCH && {
                    let crc = raw[..n].iter().fold(0xffffu16, |c, &b| crc16(c, b));
                    crc == 0xf0b8
                };
                if ok {
                    let mut reply = Reply { buf: [0; MAX_BODY + 3], len: n - 3 };
                    reply.buf[..n - 3].copy_from_slice(&raw[1..n - 2]);
                    return Ok(reply);
                }
                inside = true;
                n = 0;
                esc = false;
            }
            (_, false) => {}
            (ESC, true) => esc = true,
            (b, true) => {
                let b = if esc { b ^ 0x20 } else { b };
                esc = false;
                if n == raw.len() {
                    inside = false;
                } else {
                    raw[n] = b;
                    n += 1;
                }
            }
        }
    }
}

/// Sends request `code` with its arguments and returns the L1's reply, or its negative status as an error.
pub fn request<U: Uart>(u: &mut U, code: u16, args: &[Arg]) -> Result<Reply, Error> {
    request_to(u, TARGET, code, args)
}

fn request_to<U: Uart>(u: &mut U, target: u32, code: u16, args: &[Arg]) -> Result<Reply, Error> {
    let mut body = [0u8; MAX_BODY];
    let n = request_body_to(target, code, args, &mut body)?;
    let mut wire = [0u8; 2 * MAX_BODY + 8];
    let w = frame(TYPE_REQUEST | SUBCH, &body[..n], &mut wire);
    // bytes of an earlier exchange or an event would otherwise be read as this reply
    for _ in 0..1024 {
        if u.read(REG_LSR) & LSR_RX_READY == 0 {
            break;
        }
        u.read(REG_DATA);
    }
    send(u, &wire[..w])?;
    let reply = receive(u)?;
    let status = i32::from_be_bytes(reply.buf.get(..4).and_then(|s| s.try_into().ok()).ok_or(Error::Malformed)?);
    if status != 0 {
        return Err(Error::Status(status));
    }
    if reply.len < 5 {
        return Err(Error::Malformed);
    }
    Ok(reply)
}

/// Power-off as IRIX's `sc_power_down` asks for it: the text command `* pwr d` to the local L1's command interpreter (request 0,
/// task 3; established for the string and the call, that the L1 reads it as power-down is inferred).
pub fn power_off<U: Uart>(u: &mut U) -> Result<(), Error> {
    request_to(u, TARGET_INTERP, 0, &[Arg::Text(b"* pwr d")]).map(|_| ())
}

/// The kinds of brick the board's controller names with a letter (request 3's second integer).
pub fn brick_type<U: Uart>(u: &mut U) -> Result<u8, Error> {
    match request(u, 3, &[])?.field(1) {
        Some(Field::Int(v)) if v <= 0xff => Ok(v as u8),
        _ => Err(Error::Malformed),
    }
}

/// An IP53 board named from the brick-type letter its controller answers (the stock PROM's classifier takes `7`, `8`, `9`, `0` and
/// `Q`: chips `platforms/ip35/ip35-prom-l1-brick-class.md`). The model answers `7` for both the Origin 350 and the Onyx 350, so `7` names
/// both; no reply of a physical machine is captured.
pub struct Ip53Board(pub Result<u8, Error>);

impl core::fmt::Display for Ip53Board {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.0 {
            Ok(b'7') => f.write_str("IP53 (Origin 350 or Onyx 350)"),
            Ok(b'8') => f.write_str("IP53 (Onyx 350)"),
            Ok(TOWER_LETTER) => f.write_str("IP53 (Tezro)"),
            Ok(b'Q') => f.write_str("IP53 (Tezro rack)"),
            Ok(t) => write!(f, "IP53 (brick type {t:#04x} has no machine name here)"),
            Err(e) => write!(f, "IP53 (brick type unknown: {})", e.reason()),
        }
    }
}

/// The Fuel's station address, which its controller serves as twelve hex digits for request 8 (L1 1.44.0 package 1, established).
pub fn fuel_station_address<U: Uart>(u: &mut U) -> Result<[u8; 6], Error> {
    match request(u, 8, &[])?.field(0) {
        Some(Field::Text(t)) => match hex12(t) {
            Some(PLACEHOLDER) => Err(Error::Unprogrammed),
            Some(mac) => Ok(mac),
            None => Err(Error::Malformed),
        },
        _ => Err(Error::Malformed),
    }
}

/// An IO8 board's board information area is `component` 1, `area` 2 of request 6 (established, L1 1.44.0).
const IO8_COMPONENT: u32 = 1;
const AREA_BOARD: u32 = 2;
const CHUNK: u32 = 64;
/// More than any board area the L1 registers (a 512-byte EEPROM holds the whole record).
pub const AREA_MAX: usize = 512;

/// Reads the IO8's board information area in 64-byte chunks (the size the stock PROM and IRIX use); returns its length.
pub fn read_io8_board_area<U: Uart>(u: &mut U, out: &mut [u8; AREA_MAX]) -> Result<usize, Error> {
    let mut at = 0usize;
    loop {
        let r = request(u, 6, &[Arg::Int(IO8_COMPONENT), Arg::Int(AREA_BOARD), Arg::Int(at as u32), Arg::Int(CHUNK)])?;
        let (Some(Field::Int(left)), Some(Field::Bytes(data))) = (r.field(0), r.field(1)) else {
            return Err(Error::Malformed);
        };
        if data.is_empty() || at + data.len() > AREA_MAX {
            return Err(Error::Malformed);
        }
        out[at..at + data.len()].copy_from_slice(data);
        at += data.len();
        if left == 0 {
            return Ok(at);
        }
    }
}

/// Why a board information area names no station address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bia {
    /// Versions above 1 tag their fields; chips gives the tags but not the field order or lengths (unknown).
    Version(u8),
    Short,
    /// The three four-byte binary fields and the twelve-digit ASCII field after them are not there.
    NoNetworkField,
    /// The field is not twelve hex digits.
    NotHex,
    /// `123456789ABC` is what an unprogrammed EEPROM carries (L1 1.44.0 default image).
    Unprogrammed,
}

impl Bia {
    pub fn reason(self) -> &'static str {
        match self {
            Bia::Version(_) => "the IO8 board area's version tags its fields, and that layout is unknown",
            Bia::Short => "the IO8 board area is cut short",
            Bia::NoNetworkField => "the IO8 board area has no station address field",
            Bia::NotHex => "the IO8 board area's station address is not twelve hex digits",
            Bia::Unprogrammed => "the IO8's EEPROM is unprogrammed (placeholder address)",
        }
    }
}

/// The IO8's station address: in a version 0 or 1 area (type/length fields from offset 6; chips `platforms/ip35/ioc3-ethernet-address-source.md`,
/// established) the first twelve-character ASCII field after three four-byte binary fields, which skips the part number. Unknown: how the
/// nine bytes after the part number split into fields (chips and the model differ); this scan fits both.
pub fn bia_station_address(area: &[u8]) -> Result<[u8; 6], Bia> {
    let (&version, _) = area.split_first().ok_or(Bia::Short)?;
    if version > 1 {
        return Err(Bia::Version(version));
    }
    let end = (usize::from(*area.get(1).ok_or(Bia::Short)?) * 8).min(area.len());
    let mut at = 6;
    let mut run = 0;
    while at < end {
        let tl = area[at];
        if tl == 0xc1 {
            break;
        }
        let len = usize::from(tl & 0x3f);
        let field = area.get(at + 1..at + 1 + len).ok_or(Bia::Short)?;
        if tl == 0xcc && run >= 3 {
            return match hex12(field).ok_or(Bia::NotHex)? {
                PLACEHOLDER => Err(Bia::Unprogrammed),
                mac => Ok(mac),
            };
        }
        run = if tl == 0x04 { run + 1 } else { 0 };
        at += 1 + len;
    }
    Err(Bia::NoNetworkField)
}

fn hex12(t: &[u8]) -> Option<[u8; 6]> {
    if t.len() != 12 {
        return None;
    }
    let mut mac = [0u8; 6];
    for (i, pair) in t.chunks(2).enumerate() {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        mac[i] = (hi << 4 | lo) as u8;
    }
    Some(mac)
}

/// `123456789ABC`, which an unprogrammed MAC EEPROM carries (L1 1.44.0's default image).
const PLACEHOLDER: [u8; 6] = [0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc];

/// `aa:bb:cc:dd:ee:ff`, the form the PROM's `eaddr` variable has.
pub fn colon_form(mac: &[u8; 6]) -> [u8; 17] {
    let mut out = [b':'; 17];
    for (i, b) in mac.iter().enumerate() {
        out[3 * i] = b"0123456789abcdef"[usize::from(b >> 4)];
        out[3 * i + 1] = b"0123456789abcdef"[usize::from(b & 15)];
    }
    out
}

/// The brick-type letter of a tower Tezro's workstation board (`WS_INT_53`), which IRIX maps to the one chimera type that shows a
/// stop on the L1 display; the Origin 350 (`7`) and Onyx 350 (`8`) show nothing, a Fuel only an LED (chips `platforms/ip35/panic-text-on-l1-display.md`).
pub const TOWER_LETTER: u8 = b'9';
/// The L1 display's two lines are 12 characters each (requests 0x1004 and 0x1005).
pub const DISPLAY_WIDTH: usize = 12;

/// Two display lines for a bug check's text: `NT STOP` over the eight-digit code when `text` has one after `STOP: 0x`, else its first
/// 24 printable characters. Anything unprintable shows as `?`. The wording is ours: IRIX's panic text does not apply to NT.
pub fn stop_lines(text: &[u8]) -> [[u8; DISPLAY_WIDTH]; 2] {
    let mut lines = [[b' '; DISPLAY_WIDTH]; 2];
    // a hard error's STOP line writes the code without `0x`
    let code = text.windows(6).position(|w| w == b"STOP: ").map(|at| &text[at + 6..]).map(|c| c.strip_prefix(b"0x").unwrap_or(c)).and_then(|c| c.get(..8));
    if let Some(code) = code.filter(|c| c.iter().all(u8::is_ascii_hexdigit)) {
        lines[0][..7].copy_from_slice(b"NT STOP");
        lines[1][..8].copy_from_slice(code);
        return lines;
    }
    let printable = text.iter().copied().skip_while(|c| c.is_ascii_whitespace() || *c == b'*');
    for (i, c) in printable.take(2 * DISPLAY_WIDTH).enumerate() {
        lines[i / DISPLAY_WIDTH][i % DISPLAY_WIDTH] = if (0x20..0x7f).contains(&c) { c } else { b'?' };
    }
    lines
}

/// Shows a stop on the L1 display when this brick is a tower Tezro; any other brick is left alone. Returns whether it wrote.
pub fn show_stop<U: Uart>(u: &mut U, text: &[u8]) -> Result<bool, Error> {
    if brick_type(u)? != TOWER_LETTER {
        return Ok(false);
    }
    for (i, line) in stop_lines(text).iter().enumerate() {
        request(u, 0x1004 + i as u16, &[Arg::Text(line)])?;
    }
    // the LED code IRIX sets beside the text (0x102) goes in a request whose argument layout is unknown, so it is not sent
    Ok(true)
}

#[cfg(test)]
mod tests;
