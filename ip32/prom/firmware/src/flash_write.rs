//! Flash programming: the word writer the flash area's table points at, the write-enable bit, and
//! the two routines that lay a segment down, create one and rewrite one in place.

use crate::flash_segment_find::{FlashArea, segment_header_ok};

// 0x81052970, 0x810529a0, 0x810529b0
const NAME_LENGTH_CHECK: &[u8] = b"strlen(segName)< 255 && strlen(vsnData) < 255\0";
const SOURCE_FILE: &[u8] = b"flashwrite.c\0";
const NO_VALID_SEGMENT: &[u8] = b"<fw> <rewriteFlashSegment> NO VALID FLASH SEGMENT\n\0";

/// Bytes the flash takes before it must be given time to finish a program cycle.
const PAGE_BYTES: u32 = 0x100;
/// Spin count between a page's last write and the read-back that checks it.
const PAGE_SPIN: u32 = 0x800;
/// Names and versions must be shorter than this.
const NAME_LIMIT: u32 = 0xff;
const ASSERT_LINE: u32 = 0x2d;
/// A segment header is sixteen words, the last being its balance; the name and version sit at
/// 0x14 and 0x34, and a created segment's header buffer is 0x220 bytes.
const HEADER_WORDS: usize = 16;
const HEADER_BUFFER: usize = 0x220;
const OFF_MAGIC: usize = 8;
const OFF_LENGTH: usize = 12;
const OFF_NAME_LEN: usize = 0x10;
const OFF_VERSION_LEN: usize = 0x11;
const OFF_NAME: usize = 0x14;
const OFF_VERSION: usize = 0x34;
const SHDR: u32 = u32::from_be_bytes(*b"SHDR");
/// Header and trailer take this much on top of the body, rounded as the body is.
const SEGMENT_OVERHEAD: u32 = 0x44;
/// The value the rewrite routine returns when it did not complete.
const FAILED: u32 = 6;

/// The area table's word programmer (0x81003450): `word` goes out most significant byte first,
/// and the byte that makes `*state` 256 is read back after a wait until it matches.
pub fn write_word(dst: usize, word: u32, state: *mut u32) {
    let mut count = unsafe { state.read() };
    for (i, byte) in word.to_be_bytes().into_iter().enumerate() {
        let at = (dst + i) as *mut u8;
        count = count.wrapping_add(1);
        unsafe { at.write_volatile(byte) };
        if count == PAGE_BYTES {
            loop {
                let mut spin = PAGE_SPIN;
                while spin > 0 {
                    spin = core::hint::black_box(spin) - 1;
                }
                if unsafe { at.read_volatile() } == byte {
                    count = 0;
                    break;
                }
            }
        }
    }
    unsafe { state.write(count) };
}

/// The table's second routine (0x810034e0): an empty finish step.
pub fn finish() {}

/// The table's third routine (0x810034e8): sets or clears the flash write-enable bit in the MACE
/// ISA ring's miscellaneous word.
pub fn set_write_enable(on: u32) {
    ext::write_enable(on != 0);
}

/// One header or body word at `at`, read as the flash holds it (big-endian).
fn be_word(at: *const u8) -> u32 {
    u32::from_be_bytes(unsafe { at.cast::<[u8; 4]>().read_unaligned() })
}

/// Program the body words from `src` up to `end`, then their balance word.
fn program_body(area: &FlashArea, mut ptr: usize, end: usize, mut src: *const u8, state: *mut u32) {
    let mut sum = 0u32;
    if ptr != end {
        loop {
            let w = be_word(src);
            src = unsafe { src.add(4) };
            sum = sum.wrapping_add(w);
            (area.write_word)(ptr, w, state);
            ptr += 4;
            if ptr == end {
                break;
            }
        }
    }
    (area.write_word)(ptr, sum.wrapping_neg(), state);
}

/// Create a segment of `length` body bytes at `address` (0x810394d0, `strlen` in the module map).
/// Always returns 0; a failed name check asserts and goes on.
#[inline(never)]
pub fn create_segment(
    area: &FlashArea,
    address: usize,
    name: *const u8,
    version: *const u8,
    pool: *const u8,
    length: u32,
) -> u32 {
    let saved = ext::nofault();
    if ext::strlen(name) >= NAME_LIMIT || ext::strlen(version) >= NAME_LIMIT {
        ext::assert_fail(NAME_LENGTH_CHECK.as_ptr(), SOURCE_FILE.as_ptr(), ASSERT_LINE);
    }
    let mut jump = [0u32; crate::libc_setjmp::JMP_BUF_WORDS];
    if ext::setjmp(jump.as_mut_ptr()) == 0 {
        let mut hdr = [0u8; HEADER_BUFFER];
        hdr[OFF_MAGIC..OFF_MAGIC + 4].copy_from_slice(&SHDR.to_be_bytes());
        hdr[OFF_NAME_LEN] = ext::strlen(name) as u8;
        hdr[OFF_VERSION_LEN] = ext::strlen(version) as u8;
        let total = ((length + 3) & !3) + SEGMENT_OVERHEAD;
        hdr[OFF_LENGTH..OFF_LENGTH + 4].copy_from_slice(&total.to_be_bytes());
        ext::memmove(name, hdr[OFF_NAME..].as_mut_ptr(), u32::from(hdr[OFF_NAME_LEN]));
        ext::memmove(version, hdr[OFF_VERSION..].as_mut_ptr(), u32::from(hdr[OFF_VERSION_LEN]));
        let end = address.wrapping_add(total as usize).wrapping_add(3) & !3;
        let end = end.wrapping_sub(4);
        (area.write_enable)(1);
        let mut state = 0u32;
        let mut sum = 0u32;
        let mut ptr = address;
        for i in 0..HEADER_WORDS - 1 {
            let w = be_word(hdr[i * 4..].as_ptr());
            sum = sum.wrapping_add(w);
            (area.write_word)(ptr, w, &mut state);
            ptr += 4;
        }
        (area.write_word)(ptr, sum.wrapping_neg(), &mut state);
        ptr += 4;
        program_body(area, ptr, end, pool, &mut state);
        (area.finish)();
        (area.write_enable)(0);
    }
    ext::set_nofault(saved);
    0
}

/// Rewrite the segment at `seg` with the body at `body`, keeping its header (0x810396f0): 0 when
/// done, 6 when the header is not valid. Unlike `create_segment` it skips the finish step.
#[inline(never)]
pub fn update_segment(area: &FlashArea, seg: *const u8, body: *const u8) -> u32 {
    let saved = ext::nofault();
    let mut result = FAILED;
    let mut jump = [0u32; crate::libc_setjmp::JMP_BUF_WORDS];
    if ext::setjmp(jump.as_mut_ptr()) == 0 {
        if segment_header_ok(area, seg) {
            let mut head = [0u32; HEADER_WORDS];
            for (i, w) in head.iter_mut().enumerate() {
                *w = be_word(unsafe { seg.add(i * 4) });
            }
            let length = be_word(unsafe { seg.add(OFF_LENGTH) });
            let end = (seg as usize).wrapping_add(length as usize).wrapping_add(3) & !3;
            let end = end.wrapping_sub(4);
            (area.write_enable)(1);
            let mut state = 0u32;
            let mut ptr = seg as usize;
            for w in head {
                (area.write_word)(ptr, w, &mut state);
                ptr += 4;
            }
            program_body(area, ptr, end, body, &mut state);
            (area.write_enable)(0);
            result = 0;
        } else {
            ext::print(NO_VALID_SEGMENT.as_ptr());
        }
    }
    ext::set_nofault(saved);
    result
}

/// The module map's names for the routines above.
pub use create_segment as strlen;
pub use update_segment as flash_write_fn_0396f0;
pub use write_word as unlisted_code_003450;

#[cfg(not(test))]
mod ext {
    use crate::regs::MACE_ISA_MISC;

    /// Bit 0 of the ISA ring's miscellaneous word enables flash writes.
    const WRITE_ENABLE: u64 = 1;

    pub use crate::libc_setjmp::setjmp;
    pub use crate::libc_string_mem::strlen_046cc4 as strlen;

    /// The exception record's word the segment routines save and restore around their `setjmp`.
    const NOFAULT_WORD: usize = 0x13;

    pub fn nofault() -> u32 {
        crate::trap_vectors::EXCEPTION_RECORD.get().words[NOFAULT_WORD]
    }

    pub fn set_nofault(v: u32) {
        crate::trap_vectors::EXCEPTION_RECORD.get().words[NOFAULT_WORD] = v;
    }

    pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) {
        crate::assert_panic::assert_fail(expr, file, line);
    }

    pub fn memmove(src: *const u8, dst: *mut u8, n: u32) {
        crate::libc_string_mem::memmove(src, dst, n);
    }

    pub fn print(fmt: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt) };
    }

    pub fn write_enable(on: bool) {
        let word = crate::hw::r64(MACE_ISA_MISC);
        crate::hw::w64(MACE_ISA_MISC, if on { word | WRITE_ENABLE } else { word & !WRITE_ENABLE });
    }
}

#[cfg(test)]
mod ext {
    use std::cell::RefCell;

    pub fn nofault() -> u32 {
        0
    }
    pub fn set_nofault(_: u32) {}
    pub fn setjmp(_: *mut u32) -> i32 {
        0
    }
    pub fn strlen(s: *const u8) -> u32 {
        unsafe { core::ffi::CStr::from_ptr(s.cast()) }.to_bytes().len() as u32
    }
    pub fn memmove(src: *const u8, dst: *mut u8, n: u32) {
        unsafe { core::ptr::copy(src, dst, n as usize) }
    }

    thread_local! {
        pub static ASSERTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        pub static PRINTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        pub static ENABLED: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    }

    fn text(p: *const u8) -> String {
        unsafe { core::ffi::CStr::from_ptr(p.cast()) }.to_str().unwrap().to_string()
    }
    pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) {
        ASSERTS.with(|a| a.borrow_mut().push(format!("{}@{}:{line}", text(expr), text(file))));
    }
    pub fn print(fmt: *const u8) {
        PRINTED.with(|p| p.borrow_mut().push(text(fmt).replace('\n', "\\n")));
    }
    pub fn write_enable(on: bool) {
        ENABLED.with(|e| e.borrow_mut().push(on));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const STOCK: &str = include_str!("../tests/flash_write_stock.txt");
    const SEGMENT_SPACE: usize = 0x4000;
    const SEG_AT: usize = 0x100;

    #[repr(align(256))]
    struct Flash([u8; SEGMENT_SPACE]);

    thread_local! {
        /// The calls the area table's entries saw: `E1`, `W<offset>:<word>`, `F`, `E0`.
        static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static FLASH_BASE: RefCell<usize> = const { RefCell::new(0) };
    }

    fn spy_enable(on: u32) {
        EVENTS.with(|e| e.borrow_mut().push(format!("E{on}")));
    }
    fn spy_finish() {
        EVENTS.with(|e| e.borrow_mut().push("F".into()));
    }
    fn spy_write(at: usize, word: u32, state: *mut u32) {
        let base = FLASH_BASE.with(|b| *b.borrow());
        EVENTS.with(|e| e.borrow_mut().push(format!("W{:x}:{word:08x}", at - base)));
        write_word(at, word, state);
    }
    /// Logs every programmed word and leaves the flash alone.
    fn spy_write_only(at: usize, word: u32, _: *mut u32) {
        let base = FLASH_BASE.with(|b| *b.borrow());
        EVENTS.with(|e| e.borrow_mut().push(format!("W{:x}:{word:08x}", at - base)));
    }

    fn area(flash: &mut Flash, writer: fn(usize, u32, *mut u32)) -> FlashArea {
        let base = flash.0.as_mut_ptr() as usize;
        FLASH_BASE.with(|b| *b.borrow_mut() = base);
        FlashArea { write_word: writer, finish: spy_finish, write_enable: spy_enable, ..FlashArea::new(base, base + SEGMENT_SPACE, 0x100, SEGMENT_SPACE) }
    }

    fn pattern(mul: usize, add: usize) -> Vec<u8> {
        (0..0x400).map(|i| ((i * mul + add) & 0xff) as u8).collect()
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// `-` is the empty string and `c*n` is n copies of c.
    fn text(token: &str) -> String {
        match token.split_once('*') {
            _ if token == "-" => String::new(),
            Some((c, n)) => c.repeat(n.parse().unwrap()),
            None => token.to_string(),
        }
    }

    fn cstr(s: &str) -> Vec<u8> {
        let mut v = s.as_bytes().to_vec();
        v.push(0);
        v
    }

    /// Everything the table's entries and the externals saw since the last call, as the recording prints it.
    fn seen() -> (String, String, String) {
        let calls = EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut())).join(" ");
        let asserts = ext::ASSERTS.with(|a| std::mem::take(&mut *a.borrow_mut())).join(";");
        let printed = ext::PRINTED.with(|p| std::mem::take(&mut *p.borrow_mut())).join(";");
        (calls, asserts, printed)
    }

    fn lines<'a>(kind: &'a str) -> impl Iterator<Item = (Vec<&'static str>, Vec<&'static str>)> + 'a {
        STOCK.lines().filter(move |l| l.starts_with(kind)).map(|l| {
            let (head, tail) = l.split_once(": ").unwrap();
            (head.split(' ').skip(kind.split(' ').count() - 1).collect(), tail.split(" | ").collect())
        })
    }

    fn field<'a>(parts: &[&'a str], key: &str) -> &'a str {
        parts.iter().find_map(|p| p.strip_prefix(key)).unwrap().trim_start()
    }

    fn create(a: &FlashArea, f: &mut Flash, head: &[&str], pool: &[u8]) -> u32 {
        let (name, version) = (cstr(&text(head[0])), cstr(&text(head[1])));
        let at = f.0.as_mut_ptr() as usize + SEG_AT;
        create_segment(a, at, name.as_ptr(), version.as_ptr(), pool.as_ptr(), head[2].parse().unwrap())
    }

    #[test]
    fn byte_writer_matches_the_stock_routine() {
        for (head, tail) in lines("word ") {
            let start = u32::from_str_radix(head[0], 16).unwrap();
            let word = u32::from_str_radix(head[1], 16).unwrap();
            let t: Vec<&str> = tail[0].split(' ').collect();
            let mut flash = Flash([0; SEGMENT_SPACE]);
            let mut state = start;
            write_word(flash.0.as_mut_ptr() as usize, word, &mut state);
            assert_eq!(hex(&flash.0[..4]), t[0], "word {head:?}");
            assert_eq!(state, u32::from_str_radix(t[1], 16).unwrap(), "word {head:?}");
        }
    }

    #[test]
    fn create_and_rewrite_match_the_stock_routines() {
        seen();
        let mut checked = 0;
        for (head, tail) in lines("create ") {
            let mut flash = Flash([0xff; SEGMENT_SPACE]);
            let a = area(&mut flash, write_word);
            assert_eq!(format!("{:x}", create(&a, &mut flash, &head, &pattern(7, 3))), field(&tail, "ret"), "{head:?}");
            let (calls, asserts, _) = seen();
            assert_eq!(calls, field(&tail, "calls"), "{head:?}");
            assert_eq!(asserts, field(&tail, "asserts"), "{head:?}");
            let flash_hex = field(&tail, "flash");
            assert_eq!(hex(&flash.0[SEG_AT..SEG_AT + flash_hex.len() / 2]), flash_hex, "create {head:?}");
            // the rewrite lines follow for every segment whose name and version fit
            let Some((uhead, utail)) = lines("update ").find(|(h, _)| *h == head) else { continue };
            let seg = flash.0.as_mut_ptr() as usize + SEG_AT;
            let ret = update_segment(&a, seg as *const u8, pattern(11, 5).as_ptr());
            assert_eq!(format!("{ret:x}"), field(&utail, "ret"), "{uhead:?}");
            assert_eq!(seen().0, field(&utail, "calls"), "{uhead:?}");
            let flash_hex = field(&utail, "flash");
            assert_eq!(hex(&flash.0[SEG_AT..SEG_AT + flash_hex.len() / 2]), flash_hex, "update {uhead:?}");
            checked += 1;
        }
        assert!(checked >= 10);
    }

    #[test]
    fn words_are_programmed_in_the_stock_order() {
        seen();
        for (head, tail) in lines("order create ") {
            let mut flash = Flash([0xff; SEGMENT_SPACE]);
            let a = area(&mut flash, spy_write_only);
            create(&a, &mut flash, &head, &pattern(7, 3));
            assert_eq!(seen().0, tail[0], "create {head:?}");
            // rewrite a real segment, with the programmer's calls logged
            let mut real = Flash([0xff; SEGMENT_SPACE]);
            let ra = area(&mut real, write_word);
            create(&ra, &mut real, &head, &pattern(7, 3));
            seen();
            let a = area(&mut real, spy_write);
            let seg = real.0.as_mut_ptr() as usize + SEG_AT;
            assert_eq!(update_segment(&a, seg as *const u8, pattern(11, 5).as_ptr()), 0);
            let (uhead, utail) = lines("order update ").find(|(h, _)| *h == head).unwrap();
            assert_eq!(seen().0, utail[0], "update {uhead:?}");
        }
    }

    #[test]
    fn rewrite_refuses_a_segment_without_a_valid_header() {
        seen();
        for (head, tail) in STOCK.lines().filter(|l| l.starts_with("update-invalid ")).map(|l| {
            let (h, t) = l.split_once(": ").unwrap();
            (h.strip_prefix("update-invalid ").unwrap(), t.split(" | ").collect::<Vec<_>>())
        }) {
            let mut flash = Flash([0xff; SEGMENT_SPACE]);
            let a = area(&mut flash, write_word);
            let mut at = flash.0.as_mut_ptr() as usize;
            if head != "erased" {
                create(&a, &mut flash, &["a", "b", "4"], &pattern(7, 3));
                seen();
                at += SEG_AT;
                let hdr = &mut flash.0[SEG_AT..SEG_AT + 0x40];
                let balance = |h: &mut [u8]| {
                    let sum: u32 = (0..15).map(|i| u32::from_be_bytes(h[i * 4..i * 4 + 4].try_into().unwrap())).fold(0, u32::wrapping_add);
                    h[60..64].copy_from_slice(&sum.wrapping_neg().to_be_bytes());
                };
                match head {
                    "misaligned" => at += 4,
                    "damaged" => hdr[0x14] ^= 1,
                    "odd-length" => {
                        hdr[12..16].copy_from_slice(&0x49u32.to_be_bytes());
                        balance(hdr);
                    }
                    "no-magic" => {
                        hdr[8..12].copy_from_slice(&0x5348_4445u32.to_be_bytes());
                        balance(hdr);
                    }
                    other => panic!("unknown case {other}"),
                }
            }
            let before = flash.0;
            assert_eq!(update_segment(&a, at as *const u8, pattern(11, 5).as_ptr()), 6, "{head}");
            let (calls, _, printed) = seen();
            assert_eq!(format!("{:x}", 6), field(&tail, "ret"), "{head}");
            assert_eq!(calls, field(&tail, "calls"), "{head}");
            assert_eq!(printed, field(&tail, "print"), "{head}");
            let flash_hex = field(&tail, "flash");
            let from = if head == "erased" { 0 } else { SEG_AT };
            assert_eq!(hex(&flash.0[from..from + flash_hex.len() / 2]), flash_hex, "{head}");
            assert!(flash.0 == before, "{head}: a refused rewrite programmed the flash");
        }
    }

    #[test]
    fn write_enable_follows_the_argument() {
        ext::ENABLED.with(|e| e.borrow_mut().clear());
        set_write_enable(1);
        set_write_enable(0);
        set_write_enable(7);
        assert_eq!(ext::ENABLED.with(|e| e.borrow().clone()), [true, false, true]);
    }
}
