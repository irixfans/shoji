//! Prompted text input helpers: the dotted-address parser and printer, the host-part picker, the word
//! counter, the key wait with a timeout, the line reader and the tab drawer. The tab pane's own routines
//! are in `text_prompts_panes`.

use crate::libc_string_mem::ctype_flags;
use crate::rt::Global;
use crate::text_prompts_regs::*;

/// ctype flag bits: decimal digit, lower case, white space, hexadecimal digit.
const CT_DIGIT: u32 = 0x04;
const CT_LOWER: u32 = 0x02;
const CT_SPACE: u32 = 0x08;
const CT_HEX: u32 = 0x80;

/// An address's host part by class: the low 24 bits when the top bit is clear (class A), the low 16
/// when the top two bits are 10 (B), else the low 8 (C).
pub fn host_part(addr: u32) -> u32 {
    if addr & CLASS_TOP_BIT == 0 {
        addr & HOST_A
    } else if addr & CLASS_TOP_BITS == CLASS_TOP_BIT {
        addr & HOST_B
    } else {
        addr & HOST_C
    }
}

/// Convert dotted-number text (`a.b.c.d` with up to four parts, a `0` prefix for octal and `0x` for
/// hexadecimal) to an address word: one part is the whole word, the last part fills the low bytes
/// the shorter forms leave. Returns -1 for text the stock parser does not accept: more than four
/// parts, or a character after the number that is neither a dot nor white space. Octal parts
/// accept the digits 8 and 9, and the character after a `0` prefix is skipped without a check, as
/// in the stock routine.
pub fn parse_address_value(text: *const u8) -> u32 {
    let at = |i: usize| unsafe { *text.add(i) };
    let mut parts = [0u32; 4];
    let mut count = 0usize;
    let mut i = 0usize;
    let mut value = 0u32;
    let mut base = 10u32;
    loop {
        let mut c = at(i);
        if c == b'0' {
            c = at(i + 1);
            base = 8;
            i += 1;
        }
        if c == b'x' || c == b'X' {
            base = 16;
            i += 1;
            c = at(i);
        }
        while c != 0 {
            let flags = ctype_flags(i32::from(c));
            if flags & CT_DIGIT != 0 {
                i += 1;
                value = value.wrapping_mul(base).wrapping_add(u32::from(c)).wrapping_sub(u32::from(b'0'));
            } else if base == 16 && flags & CT_HEX != 0 {
                i += 1;
                let first = if flags & CT_LOWER != 0 { b'a' } else { b'A' };
                value = value.wrapping_mul(16).wrapping_add(u32::from(c.wrapping_sub(first))).wrapping_add(10);
            } else {
                break;
            }
            c = at(i);
        }
        i += 1;
        if c == b'.' {
            base = 10;
            if count >= parts.len() {
                return u32::MAX;
            }
            parts[count] = value;
            count += 1;
            value = 0;
            continue;
        }
        if c != 0 && ctype_flags(i32::from(c)) & CT_SPACE == 0 {
            return u32::MAX;
        }
        break;
    }
    if count >= parts.len() {
        // The stock routine stores the last part past its four-word array, then reads the array.
        return u32::MAX;
    }
    parts[count] = value;
    count += 1;
    let [a, b, c, d] = parts;
    match count {
        1 => a,
        2 => (b & HOST_A) | (a << 24),
        3 => (c & HOST_B) | (a << 24) | ((b & HOST_C) << 16),
        4 => (d & HOST_C) | (a << 24) | ((b & HOST_C) << 16) | ((c & HOST_C) << 8),
        _ => u32::MAX,
    }
}

/// The stock routine returns its answer through `out`, and `out` itself.
pub fn parse_dotted_address(out: *mut u32, text: *const u8) -> *mut u32 {
    unsafe { out.write(parse_address_value(text)) };
    out
}

/// How many words (runs of non-white-space characters) `text` holds; the first one is copied to
/// `first` with a zero after it.
pub fn count_words(text: *const u8, first: *mut u8) -> u32 {
    let mut p = text;
    let mut q = first;
    let mut words = 0u32;
    let mut c = unsafe { *p };
    loop {
        while ctype_flags(i32::from(c)) & CT_SPACE != 0 {
            p = unsafe { p.add(1) };
            c = unsafe { *p };
        }
        if c == 0 {
            return words;
        }
        while c != 0 && ctype_flags(i32::from(c)) & CT_SPACE == 0 {
            if words == 0 {
                unsafe { *q = c };
                q = unsafe { q.add(1) };
            }
            p = unsafe { p.add(1) };
            c = unsafe { *p };
        }
        if words == 0 {
            unsafe { *q = 0 };
        }
        words += 1;
    }
}

/// `addr` as `a.b.c.d`, most significant byte first, with the end after it.
pub fn dotted_quad(addr: u32, out: &mut [u8; ADDRESS_TEXT_SIZE]) {
    let mut n = 0;
    for (i, byte) in addr.to_be_bytes().into_iter().enumerate() {
        if i > 0 {
            out[n] = b'.';
            n += 1;
        }
        let digits = [byte / 100, byte / 10 % 10, byte % 10];
        let skip = if byte >= 100 { 0 } else if byte >= 10 { 1 } else { 2 };
        for d in &digits[skip..] {
            out[n] = b'0' + d;
            n += 1;
        }
    }
    out[n] = 0;
}

/// Where `address_text` builds its answer.
static ADDRESS_TEXT: Global<[u8; ADDRESS_TEXT_SIZE]> = Global::new([0; ADDRESS_TEXT_SIZE]);

/// 0x81042cf0: `addr` as dotted-quad text in a buffer the next call overwrites.
pub fn address_text(addr: u32) -> *const u8 {
    let out = ADDRESS_TEXT.get();
    dotted_quad(addr, out);
    out.as_ptr()
}

/// What the key wait asks of the clock and the console.
pub trait KeyInput {
    /// ARCS `GetRelativeTime`, in seconds.
    fn now(&mut self) -> u32;
    /// Whether console input is waiting (`GetReadStatus` of the console descriptor succeeds).
    fn ready(&mut self) -> bool;
    /// One byte from the console, or `None` when the read fails.
    fn read_byte(&mut self) -> Option<u8>;
    /// Called once per poll while it waits; the ship build animates the boot art here.
    fn idle(&mut self) {}
}

fn in_set(set: *const u8, c: u8) -> bool {
    if set.is_null() {
        return false;
    }
    let mut p = set;
    while unsafe { *p } != 0 {
        if unsafe { *p } == c {
            return true;
        }
        p = unsafe { p.add(1) };
    }
    false
}

/// Poll the console for a byte of `yes` (answer 1) or `no` (0), the first set winning a tie; with a `timeout`
/// in seconds from `start`, answer 2 once it has passed.
pub fn poll_key(io: &mut impl KeyInput, start: u32, timeout: u32, yes: *const u8, no: *const u8) -> u32 {
    let deadline = start.wrapping_add(timeout);
    if timeout != 0 && io.now() >= deadline {
        return KEY_TIMEOUT;
    }
    loop {
        io.idle();
        if io.ready() {
            if let Some(c) = io.read_byte() {
                if in_set(yes, c) {
                    return KEY_YES;
                }
                if in_set(no, c) {
                    return KEY_NO;
                }
            }
        }
        if timeout != 0 && io.now() >= deadline {
            return KEY_TIMEOUT;
        }
    }
}

/// What the line reader asks of the console.
pub trait LineConsole {
    fn show_cursor(&mut self);
    fn getchar(&mut self) -> i32;
    fn putchar(&mut self, c: u32);
    /// Leave for the menu: a `longjmp` to the menu's jump buffer, which does not return on the target.
    fn abort(&mut self);
}

/// 0x81047090: read a line of up to `LINE_MAX` characters into `buf`, echoing as it goes. Backspace, delete and
/// `^U` take characters back, return and newline end the line, `^D` and escape leave for the menu. Returns 0.
pub fn read_line(con: &mut impl LineConsole, buf: *mut u8) -> u32 {
    let put = |i: usize, b: u8| unsafe { *buf.add(i) = b };
    let erase = |con: &mut dyn LineConsole| {
        con.putchar(CHAR_BACKSPACE as u32);
        con.putchar(CHAR_SPACE);
        con.putchar(CHAR_BACKSPACE as u32);
    };
    con.show_cursor();
    let mut len = 0usize;
    while len < LINE_MAX {
        let c = con.getchar();
        match c {
            CHAR_NEWLINE | CHAR_RETURN => {
                con.putchar(CHAR_NEWLINE as u32);
                put(len, 0);
                return 0;
            }
            CHAR_EOT | CHAR_ESCAPE => {
                con.abort();
                return 0;
            }
            CHAR_KILL => {
                for i in 0..len {
                    put(i, 0);
                    erase(con);
                }
                len = 0;
            }
            CHAR_BACKSPACE | CHAR_DELETE => {
                if len > 0 {
                    erase(con);
                    len -= 1;
                }
                put(len, 0);
            }
            _ => {
                put(len, c as u8);
                len += 1;
                put(len, 0);
                con.putchar(c as u32);
            }
        }
    }
    put(LINE_MAX, 0);
    0
}

/// The draw of one tab, by the stock sequence of colour, move and bitmap calls: its body, then the
/// four corner pieces picked by the tab's state, then, on the current tab, its marker.
pub fn draw_tab_on(p: &mut impl crate::gui_toolkit::device::Pen, x0: i32, y0: i32, state: u32, flags: u16, current: bool) {
    use crate::gui_toolkit::text::plain_blit;
    let data = |a: u32| crate::assets::at(a) as usize;
    p.colour(if state & 1 != 0 { COLOUR_BODY_SELECTED } else { COLOUR_BODY });
    p.move_to(x0, y0);
    plain_blit(p, data(TAB_BODY), BODY_SIZE, BODY_SIZE);
    if flags & TAB_PLAIN != 0 {
        return;
    }
    let pick = (state & 3) * 4;
    let lists = [
        (crate::assets::word(LISTS_Y12 + pick), 12, [(0, PIECES_Y12_LEFT), (12, PIECES_Y12_RIGHT)]),
        (crate::assets::word(LISTS_Y0 + pick), 0, [(0, PIECES_Y0_LEFT), (12, PIECES_Y0_RIGHT)]),
    ];
    for (list, dy, sides) in lists {
        for (dx, table) in sides {
            p.move_to(x0 + dx, y0 + dy);
            let mut i = 0;
            loop {
                let colour = crate::assets::byte(list + i);
                if colour == LIST_END {
                    break;
                }
                p.colour(u32::from(colour));
                plain_blit(p, data(crate::assets::word(table + 4 * i)), PIECE_SIZE, PIECE_SIZE);
                i += 1;
            }
        }
    }
    if current {
        p.move_to(x0 + 12, y0 + 13);
        p.colour(COLOUR_MARK_LIGHT);
        plain_blit(p, data(MARK_LIGHT), 6, 6);
        p.move_to(x0 + 12, y0 + 8);
        p.colour(COLOUR_MARK_FACE);
        plain_blit(p, data(MARK_FACE), 5, 8);
        p.colour(COLOUR_MARK_DARK);
        plain_blit(p, data(MARK_DARK), 6, 5);
        p.move_to(x0 + 13, y0 + 7);
        p.colour(COLOUR_MARK_SHADOW);
        plain_blit(p, data(MARK_SHADOW), 6, 6);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Recorder;

    const STOCK: &str = include_str!("../tests/text_prompts_stock.txt");

    fn unhex(s: &str) -> Vec<u8> {
        if s == "-" {
            return vec![];
        }
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    fn lines(kind: &str) -> impl Iterator<Item = (Vec<&str>, Vec<&str>)> {
        STOCK.lines().filter(move |l| l.starts_with(kind)).map(|l| {
            let (head, tail) = l.split_once(": ").unwrap();
            (head.split(' ').skip(1).collect(), tail.split(' ').collect())
        })
    }

    #[test]
    fn addresses_parse_as_the_stock_routine_does() {
        let mut n = 0;
        for (h, t) in lines("parse ") {
            let text = [unhex(h[0]), vec![0]].concat();
            let mut out = 0xdead_beefu32;
            let back = parse_dotted_address(&mut out, text.as_ptr());
            assert_eq!(back as *const u32, &out as *const u32);
            assert_eq!(out, u32::from_str_radix(t[0], 16).unwrap(), "{h:?}");
            n += 1;
        }
        assert_eq!(n, 25);
    }

    #[test]
    fn host_parts_and_word_counts_match_the_stock_routines() {
        for (h, t) in lines("host ") {
            let addr = u32::from_str_radix(h[0].trim_end_matches(':'), 16).unwrap();
            assert_eq!(host_part(addr), u32::from_str_radix(t[0], 16).unwrap());
        }
        for (h, t) in lines("words ") {
            let text = [unhex(h[0]), vec![0]].concat();
            let mut first = [0xaau8; 16];
            assert_eq!(count_words(text.as_ptr(), first.as_mut_ptr()), t[0].parse::<u32>().unwrap(), "{h:?}");
            let got: Vec<u8> = first.iter().copied().take_while(|b| *b != 0).collect();
            let want = unhex(t[1]);
            assert_eq!(if got.len() == 16 { vec![] } else { got }, if t[1].starts_with("aa") { vec![] } else { want }, "{h:?}");
        }
    }

    #[test]
    fn a_tab_draws_what_the_stock_routine_draws() {
        if !crate::assets::PRESENT {
            return;
        }
        let shift = (crate::assets::at(TAB_BODY) as usize).wrapping_sub(TAB_BODY as usize);
        let mut n = 0;
        for (h, t) in lines("tab ") {
            let flags = u16::from_str_radix(h[0], 16).unwrap();
            let state: u32 = h[1].parse().unwrap();
            let current = h[2].trim_end_matches(':') == "1";
            let mut r = Recorder::default();
            draw_tab_on(&mut r, 100, 200, state, flags, current);
            let got: Vec<String> = r
                .0
                .iter()
                .map(|e| match e.strip_prefix("b 0x") {
                    Some(rest) => {
                        let (data, tail) = rest.split_once(' ').unwrap();
                        let data = usize::from_str_radix(data, 16).unwrap().wrapping_sub(shift);
                        format!("b {data:#x} {tail}")
                    }
                    None => e.clone(),
                })
                .collect();
            let want = t.join(" ");
            assert_eq!(got.join(";"), want, "{h:?}");
            n += 1;
        }
        assert_eq!(n, 64);
    }
}
