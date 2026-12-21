//! The NT hand-over of the little-endian build (feature `nt-handover`): in place of loading the base I/O monitor, which is
//! big-endian code, the PROM puts the ARC layer in RAM, writes the saved-data record `crates/chainload` defines, starts the
//! node's other processors in the layer as IRIX starts them, and enters it. The text above the board marker is the same in both ports.
#![allow(dead_code)]

/// Where the record and then the layer sit in RAM, the layer's entry and its stack: the chain loader's staging area
/// (`chainload::ip27`), so the layer cannot tell this route from the shim's.
pub const RECORD_PHYS: u32 = 0x0041_0000;
pub const RECORD_MAX: usize = 0x1000;
/// How much of the installer's record page the PROM reads: a record with eight ranges, four registers and no environment is 190 bytes,
/// and a page on the PROM's stack would be 4 KiB.
pub const READ_MAX: usize = 0x200;
pub const LAYER_PHYS: u32 = RECORD_PHYS + RECORD_MAX as u32;
pub const LAYER_MAX: u32 = 0x3_f000;
pub const ENTRY: u32 = 0xa000_0000 | LAYER_PHYS;
pub const STACK: u32 = 0xa006_0000;
/// ARC 1.2 `MemoryFree`.
pub const MEMORY_FREE: u8 = 7;
/// The staging area and the layer's data and stack below it must lie in RAM the node reports.
pub const NEEDED_BYTES: u64 = (LAYER_PHYS + LAYER_MAX) as u64;
/// Other processors one node can have.
pub const MAX_OTHERS: usize = 7;
pub const MAX_RANGES: usize = 8;
pub const MAX_REGS: usize = 4;

const MAGIC: u32 = u32::from_be_bytes(*b"NTCL");
const VERSION: u8 = 1;
const HEADER: usize = 28;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Header {
    pub entry: u32,
    pub stack: u32,
    pub layer_at: u32,
    pub layer_len: u32,
    pub layer_sum: u32,
}

/// The byte sum of a layer as a word, the integrity check the record carries.
pub fn sum32(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |s, b| s.wrapping_add(u32::from(*b)))
}

// The PROM build cannot place the compiler's panic helpers, `memcpy` or `memset`: nothing below indexes a slice, copies one in
// bulk or fills one at once.

/// The byte at `i`, or 0 past the end.
fn at(b: &[u8], i: usize) -> u8 {
    b.get(i).copied().unwrap_or(0)
}

/// Stores `v` at `i`, ignoring a store past the end. Volatile, so the loops that call it stay loops.
fn set(b: &mut [u8], i: usize, v: u8) {
    if let Some(x) = b.get_mut(i) {
        // SAFETY: `x` is a live reference.
        unsafe { core::ptr::write_volatile(x, v) };
    }
}

fn put(b: &mut [u8], to: usize, src: &[u8]) {
    for (i, v) in src.iter().enumerate() {
        set(b, to + i, *v);
    }
}

fn put32(b: &mut [u8], to: usize, v: u32) {
    put(b, to, &v.to_be_bytes());
}

fn get32(b: &[u8], from: usize) -> u32 {
    u32::from_be_bytes([at(b, from), at(b, from + 1), at(b, from + 2), at(b, from + 3)])
}

/// The byte sum of `b[..end]`.
fn sum8(b: &[u8], end: usize) -> u8 {
    let mut s = 0u8;
    for i in 0..end {
        s = s.wrapping_add(at(b, i));
    }
    s
}

/// The record, in the byte layout `chainload::saved` reads: a header, register pairs, memory ranges, an empty environment and a
/// balance byte that makes the byte sum zero, so either byte order reads it with byte loads.
pub struct Writer<'a> {
    buf: &'a mut [u8],
    len: usize,
    regs: u8,
    ranges: u8,
}

impl<'a> Writer<'a> {
    /// `None` when the buffer cannot hold even an empty record. Inlined so the `Option` is not copied out through a `memcpy`.
    #[inline(always)]
    pub fn new(buf: &'a mut [u8], board: u8, h: Header) -> Option<Self> {
        if buf.len() < HEADER + 2 {
            return None;
        }
        for i in 0..buf.len() {
            set(buf, i, 0);
        }
        put32(buf, 0, MAGIC);
        put(buf, 4, &[VERSION, board]);
        put32(buf, 8, h.entry);
        put32(buf, 12, h.stack);
        put32(buf, 16, h.layer_at);
        put32(buf, 20, h.layer_len);
        put32(buf, 24, h.layer_sum);
        Some(Self { buf, len: HEADER, regs: 0, ranges: 0 })
    }

    /// One byte for the environment's terminator and one for the balance stay free.
    fn room(&self, n: usize) -> bool {
        self.len + n + 2 <= self.buf.len()
    }

    /// Registers come first, then memory.
    pub fn reg(&mut self, addr: u64, value: u64) -> bool {
        if !self.room(16) || self.ranges != 0 {
            return false;
        }
        put(self.buf, self.len, &addr.to_be_bytes());
        put(self.buf, self.len + 8, &value.to_be_bytes());
        self.len += 16;
        self.regs += 1;
        true
    }

    pub fn range(&mut self, kind: u8, first_page: u32, pages: u32) -> bool {
        if !self.room(12) {
            return false;
        }
        set(self.buf, self.len, kind);
        put32(self.buf, self.len + 4, first_page);
        put32(self.buf, self.len + 8, pages);
        self.len += 12;
        self.ranges += 1;
        true
    }

    /// Ends the (empty) environment, sets the counts and the balance byte; gives the record's length.
    pub fn finish(self) -> usize {
        set(self.buf, 6, self.regs);
        set(self.buf, 7, self.ranges);
        set(self.buf, self.len, 0);
        let end = self.len + 1;
        set(self.buf, end, 0);
        let sum = sum8(self.buf, end + 1);
        set(self.buf, end, 0u8.wrapping_sub(sum));
        end + 1
    }
}

/// The header of a record that is whole: magic, version and byte sum right. The installer's record is read this way for
/// the layer's length and sum; everything else in the new record comes from the node as it is now.
pub fn read_header(b: &[u8]) -> Option<Header> {
    if b.len() < HEADER || get32(b, 0) != MAGIC || at(b, 4) != VERSION {
        return None;
    }
    let mut p = HEADER + 16 * at(b, 6) as usize + 12 * at(b, 7) as usize;
    // the environment ends at an empty string
    loop {
        if p + 2 > b.len() {
            return None;
        }
        if at(b, p) == 0 {
            break;
        }
        while at(b, p) != 0 {
            p += 1;
            if p >= b.len() {
                return None;
            }
        }
        p += 1;
    }
    let end = p + 2;
    if end > b.len() || sum8(b, end) != 0 {
        return None;
    }
    Some(Header { entry: get32(b, 8), stack: get32(b, 12), layer_at: get32(b, 16), layer_len: get32(b, 20), layer_sum: get32(b, 24) })
}

/// Why the PROM did not enter the layer. The board says it on the console, and the PROM goes on as it would without the hand-over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// The image carries no layer, or its record page does not read as a record.
    NoLayer,
    /// The layer's length is out of range, or its bytes do not add up to the record's sum.
    BadLayer,
    /// The node's memory configuration gives no RAM under the staging area.
    NoRam,
    /// The record did not fit its page.
    Full,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    Refused(Why),
    /// The board's `enter` returned, which only a test's does.
    Entered,
}

/// What the hand-over needs of a board. Every accessor of RAM works on bytes in the order the record names.
pub trait Board {
    /// The board number the record carries (`chainload::saved::Board`).
    const BOARD: u8;
    fn say(&mut self, text: &'static [u8]);
    /// The record page the installer left with the layer, copied into `rec` (`READ_MAX` bytes). False when the image has none.
    fn load_record_page(&mut self, rec: &mut [u8]) -> bool;
    /// Copies the layer to RAM at `LAYER_PHYS`, `len` bytes, and gives the bytes as RAM holds them; empty when the image has fewer.
    fn load_layer(&mut self, len: u32) -> &[u8];
    /// The RAM at `RECORD_PHYS`, `RECORD_MAX` bytes.
    fn record_ram(&mut self) -> &mut [u8];
    /// The Hub or Bedrock registers the layer writes back after a reset (`chainload`'s `RESTORE`), as (physical address, value).
    fn regs(&mut self, out: &mut dyn FnMut(u64, u64));
    /// The RAM the memory configuration describes, as (first page, pages).
    fn ranges(&mut self, out: &mut dyn FnMut(u32, u32));
    /// The node's other processors that are fitted: (node number, position).
    fn others(&mut self, out: &mut dyn FnMut(u64, u64));
    /// Posts a launch (entry, argument) to a processor waiting in the PROM's loop.
    fn launch(&mut self, node: u64, position: u64, entry: u64, arg: u64);
    /// Leaves the PROM for the layer. A board never comes back from it.
    fn enter(&mut self, entry: u32, arg: u32);
}

/// A short list that is never filled in advance: initialising an array would call `memset` or `memcpy`, which the PROM build lacks.
/// Counts what does not fit, so the caller can refuse instead of dropping it.
struct Fixed<T: Copy, const N: usize> {
    items: [core::mem::MaybeUninit<T>; N],
    kept: usize,
    seen: usize,
}

impl<T: Copy, const N: usize> Fixed<T, N> {
    fn new() -> Self {
        Self { items: [const { core::mem::MaybeUninit::uninit() }; N], kept: 0, seen: 0 }
    }

    fn push(&mut self, v: T) {
        if let Some(slot) = self.items.get_mut(self.kept) {
            *slot = core::mem::MaybeUninit::new(v);
            self.kept += 1;
        }
        self.seen += 1;
    }

    fn overflowed(&self) -> bool {
        self.seen > N
    }

    fn as_slice(&self) -> &[T] {
        // SAFETY: the first `kept` items were written by `push`.
        unsafe { core::slice::from_raw_parts(self.items.as_ptr().cast::<T>(), self.kept) }
    }
}

/// Where the packer keeps the layer in the PROM image: a table of the flash pieces that hold the record page and then the layer
/// (`tools/pack/layerslot.py`), so the layer can sit in whatever flash the image leaves idle. The table is big-endian bytes that sum to
/// zero: magic, version, piece count, a zero byte and the balance, then (flash offset, length) per piece.
pub const SLOT_MAGIC: u32 = u32::from_be_bytes(*b"NTLS");
pub const SLOT_VERSION: u8 = 1;
pub const SLOT_PIECES: usize = 8;
/// The record page's length in the slot; the layer follows it.
pub const SLOT_PAGE: u32 = READ_MAX as u32;

pub struct Slot {
    pieces: Fixed<(u32, u32), SLOT_PIECES>,
}

impl Slot {
    /// An empty slot, for `read` to fill: the PROM build has no `memcpy`, so a table is not built in a value and moved out.
    pub fn new() -> Slot {
        Slot { pieces: Fixed::new() }
    }

    /// Fills the slot from the table at flash offset `at`; false unless every field and the sum are right.
    pub fn read(&mut self, flash: &mut dyn FnMut(u32) -> u8, at: u32) -> bool {
        let mut magic = 0u32;
        for i in 0..4 {
            magic = magic << 8 | u32::from(flash(at + i));
        }
        let count = flash(at + 5) as usize;
        if magic != SLOT_MAGIC || flash(at + 4) != SLOT_VERSION || flash(at + 6) != 0 || count == 0 || count > SLOT_PIECES {
            return false;
        }
        let mut sum = 0u8;
        for i in 0..8 + 8 * count as u32 {
            sum = sum.wrapping_add(flash(at + i));
        }
        if sum != 0 {
            return false;
        }
        for k in 0..count as u32 {
            let mut word = |o: u32| {
                let mut v = 0u32;
                for i in 0..4 {
                    v = v << 8 | u32::from(flash(at + 8 + 8 * k + o + i));
                }
                v
            };
            let (off, n) = (word(0), word(4));
            if n == 0 || off.checked_add(n).is_none() {
                return false;
            }
            self.pieces.push((off, n));
        }
        true
    }

    /// The bytes the pieces hold together.
    pub fn total(&self) -> u32 {
        self.pieces.as_slice().iter().fold(0u32, |t, (_, n)| t.saturating_add(*n))
    }

    /// The flash offset of byte `i` of the slot's contents.
    fn locate(&self, mut i: u32) -> Option<u32> {
        for (off, n) in self.pieces.as_slice() {
            if i < *n {
                return Some(off + i);
            }
            i -= *n;
        }
        None
    }

    /// Fills `out` from byte `from` of the contents; false when the pieces end first.
    pub fn copy(&self, flash: &mut dyn FnMut(u32) -> u8, from: u32, out: &mut [u8]) -> bool {
        for (k, b) in out.iter_mut().enumerate() {
            let Some(at) = self.locate(from.wrapping_add(k as u32)) else { return false };
            *b = flash(at);
        }
        true
    }
}

/// The record page of the slot at `table` into `rec`.
pub fn slot_page(flash: &mut dyn FnMut(u32) -> u8, table: u32, rec: &mut [u8]) -> bool {
    let mut s = Slot::new();
    s.read(flash, table) && s.copy(flash, 0, rec)
}

/// The layer of the slot at `table` into `dst`; false when the slot holds fewer bytes than `dst` after the page.
pub fn slot_layer(flash: &mut dyn FnMut(u32) -> u8, table: u32, dst: &mut [u8]) -> bool {
    let mut s = Slot::new();
    s.read(flash, table) && s.total() >= SLOT_PAGE.saturating_add(dst.len() as u32) && s.copy(flash, SLOT_PAGE, dst)
}

/// The layer's bytes, its record and the processors it starts, in that order: a processor is never launched at a layer that is
/// not in RAM, and nothing is written to the node before every check has passed.
pub fn hand_over<B: Board>(b: &mut B, no_layer: &'static [u8], bad_layer: &'static [u8], no_ram: &'static [u8], full: &'static [u8]) -> Outcome {
    // Zeroed by volatile stores: the PROM build has no `memset`, which `[0u8; N]` would call.
    let mut slot = core::mem::MaybeUninit::<[u8; READ_MAX]>::uninit();
    let at = slot.as_mut_ptr().cast::<u8>();
    for i in 0..READ_MAX {
        // SAFETY: `i` is inside the array.
        unsafe { core::ptr::write_volatile(at.add(i), 0) };
    }
    // SAFETY: every byte was written above.
    let page = unsafe { &mut *slot.as_mut_ptr() };
    let installed = b.load_record_page(page).then(|| read_header(page)).flatten();
    let Some(h) = installed else {
        b.say(no_layer);
        return Outcome::Refused(Why::NoLayer);
    };
    if h.layer_at != LAYER_PHYS || h.layer_len == 0 || h.layer_len > LAYER_MAX {
        b.say(bad_layer);
        return Outcome::Refused(Why::BadLayer);
    }
    let mut found = Fixed::<(u32, u32), MAX_RANGES>::new();
    b.ranges(&mut |first, pages| {
        if pages != 0 {
            found.push((first, pages));
        }
    });
    if found.overflowed() {
        b.say(full);
        return Outcome::Refused(Why::Full);
    }
    let ranges = found.as_slice();
    if !covers(ranges, NEEDED_BYTES) {
        b.say(no_ram);
        return Outcome::Refused(Why::NoRam);
    }
    let layer = b.load_layer(h.layer_len);
    if layer.len() != h.layer_len as usize || sum32(layer) != h.layer_sum {
        b.say(bad_layer);
        return Outcome::Refused(Why::BadLayer);
    }
    let header = Header { entry: ENTRY, stack: STACK, layer_at: LAYER_PHYS, layer_len: h.layer_len, layer_sum: h.layer_sum };
    let mut kept = Fixed::<(u64, u64), MAX_REGS>::new();
    b.regs(&mut |pa, v| kept.push((pa, v)));
    let regs = kept.as_slice();
    let mut written = false;
    if !kept.overflowed() {
        if let Some(mut w) = Writer::new(b.record_ram(), B::BOARD, header) {
            written = regs.iter().all(|(pa, v)| w.reg(*pa, *v)) && ranges.iter().all(|(first, pages)| w.range(MEMORY_FREE, *first, *pages));
            if written {
                w.finish();
            }
        }
    }
    if !written {
        b.say(full);
        return Outcome::Refused(Why::Full);
    }
    let mut fitted = Fixed::<(u64, u64), MAX_OTHERS>::new();
    b.others(&mut |node, position| fitted.push((node, position)));
    let arg = 0xa000_0000 | RECORD_PHYS;
    for (node, position) in fitted.as_slice() {
        // sign-extended, as the stub's `lui` forms the same KSEG1 address
        b.launch(*node, *position, ENTRY as i32 as i64 as u64, arg as i32 as i64 as u64);
    }
    b.enter(ENTRY, arg);
    Outcome::Entered
}

/// Whether the ranges, taken from page 0 on, hold the first `bytes` bytes without a gap.
pub fn covers(ranges: &[(u32, u32)], bytes: u64) -> bool {
    let want = bytes.div_ceil(4096);
    let mut top = 0u64;
    loop {
        let next = ranges.iter().find(|(first, pages)| u64::from(*first) <= top && u64::from(*first) + u64::from(*pages) > top);
        match next {
            Some((first, pages)) => top = u64::from(*first) + u64::from(*pages),
            None => return top >= want,
        }
        if top >= want {
            return true;
        }
    }
}

/// Console lines, NUL-ended for the PROM's printf, kept in code pieces: `.rodata` lands past the end of the PROM's RAM copy.
macro_rules! nt_text {
    ($name:ident, $s:expr) => {
        #[cfg_attr(not(test), unsafe(link_section = ".text.ovf.fn_514c4.nthdata"))]
        pub static $name: [u8; $s.len()] = *$s;
    };
}
nt_text!(NO_LAYER, b"nt-handover: this image carries no ARC layer; staying with the PROM.\n\0");
nt_text!(BAD_LAYER, b"nt-handover: the ARC layer does not match its record; staying with the PROM.\n\0");
nt_text!(NO_RAM, b"nt-handover: the memory configuration gives no RAM under the staging area; staying with the PROM.\n\0");
nt_text!(FULL, b"nt-handover: the saved-data record does not fit its page; staying with the PROM.\n\0");

#[cfg(test)]
mod common_tests {
    extern crate chainload;
    extern crate std;
    use super::*;
    use std::string::String;
    use std::vec::Vec;

    /// A board that keeps what the hand-over asks of it, in order.
    struct Mock {
        page: Option<Vec<u8>>,
        layer: Vec<u8>,
        ram: Vec<u8>,
        config: u64,
        banks: Vec<(u32, u32)>,
        others: Vec<(u64, u64)>,
        log: Vec<String>,
        layer_in_ram: bool,
    }

    fn layer_bytes(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i * 7 + 3) as u8).collect()
    }

    /// The record page the installer would leave for `layer`, made with the chain loader's own writer.
    fn page_for(layer: &[u8]) -> Vec<u8> {
        let mut buf = std::vec![0u8; RECORD_MAX];
        let h = chainload::saved::Header { entry: ENTRY, stack: STACK, layer_at: LAYER_PHYS, layer_len: layer.len() as u32, layer_sum: chainload::saved::sum32(layer) };
        let mut w = chainload::saved::Writer::new(&mut buf, chainload::saved::Board::Ip35, h);
        w.reg(0x0178_0008, 0x31).unwrap();
        w.range(chainload::saved::Range { kind: 7, first_page: 0, pages: 0x1_0000 }).unwrap();
        w.finish();
        buf
    }

    impl Mock {
        fn new(layer: &[u8]) -> Mock {
            Mock { page: Some(page_for(layer)), layer: layer.to_vec(), ram: std::vec![0; RECORD_MAX], config: 0x31, banks: std::vec![(0, 0x1_0000)], others: std::vec![(0, 1)], log: Vec::new(), layer_in_ram: false }
        }
        fn said(&self, text: &'static [u8]) -> bool {
            self.log.iter().any(|l| l.as_bytes() == &text[..text.len() - 1])
        }
    }

    impl Board for Mock {
        const BOARD: u8 = 27;
        fn say(&mut self, text: &'static [u8]) {
            assert_eq!(text[text.len() - 1], 0, "the PROM's printf wants a NUL");
            self.log.push(String::from_utf8(text[..text.len() - 1].to_vec()).unwrap());
        }
        fn load_record_page(&mut self, rec: &mut [u8]) -> bool {
            match &self.page {
                Some(p) => {
                    rec.copy_from_slice(&p[..rec.len()]);
                    true
                }
                None => false,
            }
        }
        fn load_layer(&mut self, len: u32) -> &[u8] {
            self.log.push("load layer".into());
            self.layer_in_ram = true;
            &self.layer[..(len as usize).min(self.layer.len())]
        }
        fn record_ram(&mut self) -> &mut [u8] {
            self.log.push("record".into());
            &mut self.ram
        }
        fn regs(&mut self, out: &mut dyn FnMut(u64, u64)) {
            out(0x0178_0008, self.config);
        }
        fn ranges(&mut self, out: &mut dyn FnMut(u32, u32)) {
            for (first, pages) in &self.banks {
                out(*first, *pages);
            }
        }
        fn others(&mut self, out: &mut dyn FnMut(u64, u64)) {
            for (n, p) in &self.others {
                out(*n, *p);
            }
        }
        fn launch(&mut self, node: u64, position: u64, entry: u64, arg: u64) {
            assert!(self.layer_in_ram, "launched before the layer was in RAM");
            assert!(self.log.iter().any(|l| l == "record"), "launched before the record was written");
            // sign-extended KSEG1 addresses, as the stub's `lui` forms them
            assert_eq!((entry, arg), (0xffff_ffff_a041_1000, 0xffff_ffff_a041_0000));
            self.log.push(std::format!("launch {node} {position}"));
        }
        fn enter(&mut self, entry: u32, arg: u32) {
            self.log.push(std::format!("enter {entry:#x} {arg:#x}"));
        }
    }

    fn go(m: &mut Mock) -> Outcome {
        hand_over(m, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL)
    }

    #[test]
    fn the_record_it_writes_is_the_one_the_chain_loader_reads() {
        let layer = layer_bytes(5000);
        let mut m = Mock::new(&layer);
        assert_eq!(go(&mut m), Outcome::Entered);
        let r = chainload::saved::Record::parse(&m.ram).unwrap();
        assert_eq!(r.board, 27);
        assert_eq!((r.header.entry, r.header.stack, r.header.layer_at, r.header.layer_len), (ENTRY, STACK, LAYER_PHYS, 5000));
        assert_eq!(r.header.layer_sum, chainload::saved::sum32(&layer));
        assert_eq!(r.regs().collect::<Vec<_>>(), [(0x0178_0008, 0x31)]);
        assert_eq!(r.ranges().map(|x| (x.kind, x.first_page, x.pages)).collect::<Vec<_>>(), [(7, 0, 0x1_0000)]);
        assert_eq!(r.env().count(), 0);
        assert_eq!(r.ram_from_zero(|k| k == 7), 256 << 20);
    }

    #[test]
    fn the_node_is_described_as_it_is_now_not_as_the_installer_saw_it() {
        let mut m = Mock::new(&layer_bytes(64));
        m.config = 0x33;
        m.banks = std::vec![(0, 0x1_0000), (0x4_0000, 0x1_0000)];
        assert_eq!(go(&mut m), Outcome::Entered);
        let r = chainload::saved::Record::parse(&m.ram).unwrap();
        assert_eq!(r.regs().collect::<Vec<_>>(), [(0x0178_0008, 0x33)]);
        assert_eq!(r.ranges().count(), 2);
    }

    #[test]
    fn it_has_the_chain_loaders_constants() {
        assert_eq!((RECORD_PHYS, LAYER_PHYS, LAYER_MAX), (chainload::ip27::RECORD_PHYS, chainload::ip27::LAYER_PHYS, chainload::ip27::LAYER_MAX));
        assert_eq!(RECORD_MAX as u32, chainload::ip27::RECORD_MAX);
        assert_eq!(ENTRY, chainload::ip35::LAYER_ENTRY);
        assert_eq!(MEMORY_FREE, chainload::ip27::MEMORY_FREE);
        assert_eq!(chainload::saved::MAX, RECORD_MAX);
    }

    #[test]
    fn the_largest_record_fits_the_part_the_prom_reads() {
        assert!(HEADER + 16 * MAX_REGS + 12 * MAX_RANGES + 2 <= READ_MAX);
        let mut m = Mock::new(&layer_bytes(64));
        let mut page = page_for(&layer_bytes(64));
        // what lies past the part read does not matter to the PROM
        for b in &mut page[READ_MAX..] {
            *b = 0xa5;
        }
        m.page = Some(page);
        assert_eq!(go(&mut m), Outcome::Entered);
    }

    #[test]
    fn the_layer_is_in_ram_before_a_processor_is_launched_and_the_boot_processor_enters_last() {
        let mut m = Mock::new(&layer_bytes(64));
        m.others = std::vec![(0, 1), (0, 2), (0, 3)];
        assert_eq!(go(&mut m), Outcome::Entered);
        let order: Vec<&str> = m.log.iter().map(|s| s.as_str()).collect();
        assert_eq!(order, ["load layer", "record", "launch 0 1", "launch 0 2", "launch 0 3", "enter 0xa0411000 0xa0410000"]);
    }

    #[test]
    fn a_page_that_is_not_a_record_leaves_the_node_alone() {
        for page in [None, Some(std::vec![0u8; RECORD_MAX]), Some(std::vec![0xffu8; RECORD_MAX])] {
            let mut m = Mock::new(&layer_bytes(64));
            m.page = page;
            assert_eq!(go(&mut m), Outcome::Refused(Why::NoLayer));
            assert!(m.said(&NO_LAYER));
            assert_eq!(m.log.len(), 1, "{:?}", m.log);
        }
    }

    #[test]
    fn a_record_with_a_flipped_byte_is_not_believed() {
        let layer = layer_bytes(64);
        let page = page_for(&layer);
        for i in 0..40 {
            let mut m = Mock::new(&layer);
            let mut bad = page.clone();
            bad[i] ^= 0x04;
            m.page = Some(bad);
            assert_eq!(go(&mut m), Outcome::Refused(Why::NoLayer), "byte {i}");
        }
    }

    #[test]
    fn a_layer_that_does_not_add_up_is_refused_before_anything_is_written() {
        let layer = layer_bytes(64);
        let mut m = Mock::new(&layer);
        m.layer[10] ^= 1;
        assert_eq!(go(&mut m), Outcome::Refused(Why::BadLayer));
        assert!(m.said(&BAD_LAYER));
        assert!(!m.log.iter().any(|l| l == "record" || l.starts_with("launch") || l.starts_with("enter")), "{:?}", m.log);
    }

    #[test]
    fn a_layer_longer_than_its_staging_area_or_elsewhere_is_refused() {
        for (at, len) in [(LAYER_PHYS, LAYER_MAX + 1), (LAYER_PHYS, 0), (LAYER_PHYS + 0x1000, 64)] {
            let layer = layer_bytes(64);
            let mut m = Mock::new(&layer);
            let mut buf = std::vec![0u8; RECORD_MAX];
            let h = chainload::saved::Header { entry: ENTRY, stack: STACK, layer_at: at, layer_len: len, layer_sum: chainload::saved::sum32(&layer) };
            chainload::saved::Writer::new(&mut buf, chainload::saved::Board::Ip35, h).finish();
            m.page = Some(buf);
            assert_eq!(go(&mut m), Outcome::Refused(Why::BadLayer), "{at:#x} {len}");
            assert!(!m.log.iter().any(|l| l == "load layer"));
        }
    }

    #[test]
    fn no_ram_under_the_staging_area_is_refused_and_a_gap_counts() {
        for banks in [std::vec![], std::vec![(0x8000, 0x8000)], std::vec![(0, 0x100)], std::vec![(0, 0x200), (0x300, 0x1_0000)]] {
            let mut m = Mock::new(&layer_bytes(64));
            m.banks = banks;
            assert_eq!(go(&mut m), Outcome::Refused(Why::NoRam));
            assert!(m.said(&NO_RAM));
            assert!(!m.log.iter().any(|l| l == "load layer" || l == "record"));
        }
    }

    #[test]
    fn ranges_that_touch_cover_the_staging_area_together() {
        assert!(covers(&[(0, 0x200), (0x200, 0x300)], NEEDED_BYTES));
        assert!(covers(&[(0x200, 0x300), (0, 0x200)], NEEDED_BYTES));
        assert!(!covers(&[(0, 0x44f)], NEEDED_BYTES));
        assert!(covers(&[(0, 0x450)], NEEDED_BYTES));
    }

    #[test]
    fn eight_ranges_fit_and_a_ninth_is_refused_not_cut() {
        let mut m = Mock::new(&layer_bytes(64));
        m.banks = (0..8).map(|i| (i * 0x2_0000, 0x1_0000)).collect();
        assert_eq!(go(&mut m), Outcome::Entered);
        assert_eq!(chainload::saved::Record::parse(&m.ram).unwrap().ranges().count(), 8);
        let mut m = Mock::new(&layer_bytes(64));
        m.banks = (0..9).map(|i| (i * 0x2_0000, 0x1_0000)).collect();
        assert_eq!(go(&mut m), Outcome::Refused(Why::Full));
        assert!(!m.log.iter().any(|l| l == "load layer" || l.starts_with("launch") || l.starts_with("enter")));
    }

    #[test]
    fn a_page_too_small_for_the_record_is_refused() {
        struct Tiny(Mock, Vec<u8>);
        impl Board for Tiny {
            const BOARD: u8 = 27;
            fn say(&mut self, t: &'static [u8]) { self.0.say(t) }
            fn load_record_page(&mut self, r: &mut [u8]) -> bool { self.0.load_record_page(r) }
            fn load_layer(&mut self, l: u32) -> &[u8] { self.0.load_layer(l) }
            fn record_ram(&mut self) -> &mut [u8] { &mut self.1 }
            fn regs(&mut self, o: &mut dyn FnMut(u64, u64)) { self.0.regs(o) }
            fn ranges(&mut self, o: &mut dyn FnMut(u32, u32)) { self.0.ranges(o) }
            fn others(&mut self, o: &mut dyn FnMut(u64, u64)) { self.0.others(o) }
            fn launch(&mut self, n: u64, p: u64, e: u64, a: u64) { self.0.launch(n, p, e, a) }
            fn enter(&mut self, e: u32, a: u32) { self.0.enter(e, a) }
        }
        let mut b = Tiny(Mock::new(&layer_bytes(64)), std::vec![0u8; 40]);
        assert_eq!(hand_over(&mut b, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL), Outcome::Refused(Why::Full));
        assert!(b.0.said(&FULL));
        assert!(!b.0.log.iter().any(|l| l.starts_with("launch") || l.starts_with("enter")));
    }

    /// The table the packer writes for `pieces`: `tools/pack/layerslot.py`'s `table`.
    fn table_for(pieces: &[(u32, u32)]) -> Vec<u8> {
        let mut t = Vec::new();
        t.extend_from_slice(b"NTLS");
        t.extend_from_slice(&[1, pieces.len() as u8, 0, 0]);
        for (off, n) in pieces {
            t.extend_from_slice(&off.to_be_bytes());
            t.extend_from_slice(&n.to_be_bytes());
        }
        t[7] = 0u8.wrapping_sub(t.iter().fold(0u8, |s, b| s.wrapping_add(*b)));
        t
    }

    /// A flash with the table at `at` and the record page and layer cut into the pieces, which sit apart from each other.
    fn flash_with(layer: &[u8], at: usize, cuts: &[u32]) -> Vec<u8> {
        let mut blob = page_for(layer)[..SLOT_PAGE as usize].to_vec();
        blob.extend_from_slice(layer);
        let mut flash = std::vec![0xffu8; 0x4_0000];
        let (mut pieces, mut from, mut place) = (Vec::new(), 0usize, 0x1_0000u32);
        for cut in cuts.iter().map(|c| *c as usize).chain([blob.len()]) {
            flash[place as usize..place as usize + (cut - from)].copy_from_slice(&blob[from..cut]);
            pieces.push((place, (cut - from) as u32));
            from = cut;
            place += 0x8000;
        }
        let t = table_for(&pieces);
        flash[at..at + t.len()].copy_from_slice(&t);
        flash
    }

    fn reader(flash: &[u8]) -> impl FnMut(u32) -> u8 + '_ {
        move |o| flash[o as usize]
    }

    #[test]
    fn the_packers_table_for_two_pieces_reads_back() {
        // the bytes tools/pack/test_layerslot.py asserts its table for the same pieces is
        let golden: [u8; 24] = [0x4e, 0x54, 0x4c, 0x53, 1, 2, 0, 0xa7, 0, 5, 0xc0, 0, 0, 0, 3, 0, 0, 7, 0, 0, 0, 0, 0x12, 0x34];
        assert_eq!(table_for(&[(0x5c000, 0x300), (0x70000, 0x1234)]), golden);
        let mut flash = std::vec![0xffu8; 0x100];
        flash[0x20..0x38].copy_from_slice(&golden);
        let mut s = Slot::new();
        assert!(s.read(&mut reader(&flash), 0x20));
        assert_eq!(s.total(), 0x300 + 0x1234);
        assert_eq!((s.locate(0), s.locate(0x2ff), s.locate(0x300), s.locate(0x1533), s.locate(0x1534)), (Some(0x5c000), Some(0x5c2ff), Some(0x70000), Some(0x71233), None));
    }

    #[test]
    fn a_table_that_is_not_whole_is_not_read() {
        let good = table_for(&[(0x1000, 0x40), (0x2000, 0x40)]);
        let read = |t: &[u8]| {
            let mut flash = std::vec![0xffu8; 0x100];
            flash[..t.len()].copy_from_slice(t);
            Slot::new().read(&mut reader(&flash), 0)
        };
        assert!(read(&good));
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x10;
            assert!(!read(&bad), "byte {i}");
        }
        assert!(!read(&table_for(&[])), "no pieces");
        assert!(!read(&table_for(&[(0, 0x40); SLOT_PIECES + 1])), "too many pieces");
        assert!(read(&table_for(&[(0, 0x40); SLOT_PIECES])));
        assert!(!read(&table_for(&[(0x1000, 0)])), "an empty piece");
        assert!(!read(&table_for(&[(0xffff_fff0, 0x20)])), "a piece that runs off the end of the offsets");
        assert!(!read(&[0xff; 80]), "erased flash");
    }

    #[test]
    fn the_record_page_and_layer_come_out_of_pieces_that_cut_them_anywhere() {
        let layer = layer_bytes(5000);
        // the first cut falls inside the record page, the second inside the layer
        let flash = flash_with(&layer, 0x300, &[100, 0x200, 3000]);
        let mut page = std::vec![0u8; READ_MAX];
        assert!(slot_page(&mut reader(&flash), 0x300, &mut page));
        assert_eq!(page, page_for(&layer)[..READ_MAX]);
        assert_eq!(read_header(&page).map(|h| (h.layer_len, h.layer_sum)), Some((5000, chainload::saved::sum32(&layer))));
        let mut out = std::vec![0u8; 5000];
        assert!(slot_layer(&mut reader(&flash), 0x300, &mut out));
        assert_eq!(out, layer);
    }

    #[test]
    fn a_slot_shorter_than_the_record_says_gives_no_layer() {
        let layer = layer_bytes(5000);
        let flash = flash_with(&layer, 0, &[]);
        let mut out = std::vec![0u8; 5001];
        assert!(!slot_layer(&mut reader(&flash), 0, &mut out));
        let mut none = std::vec![0u8; 4];
        assert!(!slot_layer(&mut reader(&[0xff; 0x100]), 0, &mut none), "erased flash holds no slot");
        assert!(!slot_page(&mut reader(&[0xff; 0x100]), 0, &mut none));
    }

    /// The slot as a board reads it: the record page and the layer out of flash through the shared readers.
    struct Slotted(Mock, Vec<u8>, Vec<u8>);
    impl Board for Slotted {
        const BOARD: u8 = 27;
        fn say(&mut self, t: &'static [u8]) { self.0.say(t) }
        fn load_record_page(&mut self, r: &mut [u8]) -> bool { slot_page(&mut reader(&self.1), 0x300, r) }
        fn load_layer(&mut self, l: u32) -> &[u8] {
            self.0.log.push("load layer".into());
            self.0.layer_in_ram = true;
            self.2 = std::vec![0u8; l as usize];
            if !slot_layer(&mut reader(&self.1), 0x300, &mut self.2) {
                self.2.clear();
            }
            &self.2
        }
        fn record_ram(&mut self) -> &mut [u8] { self.0.record_ram() }
        fn regs(&mut self, o: &mut dyn FnMut(u64, u64)) { self.0.regs(o) }
        fn ranges(&mut self, o: &mut dyn FnMut(u32, u32)) { self.0.ranges(o) }
        fn others(&mut self, o: &mut dyn FnMut(u64, u64)) { self.0.others(o) }
        fn launch(&mut self, n: u64, p: u64, e: u64, a: u64) { self.0.launch(n, p, e, a) }
        fn enter(&mut self, e: u32, a: u32) { self.0.enter(e, a) }
    }

    #[test]
    fn a_layer_held_in_a_slot_is_entered_and_one_damaged_there_is_not() {
        let layer = layer_bytes(5000);
        let mut b = Slotted(Mock::new(&layer), flash_with(&layer, 0x300, &[100, 3000]), Vec::new());
        assert_eq!(hand_over(&mut b, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL), Outcome::Entered);
        let mut b = Slotted(Mock::new(&layer), flash_with(&layer, 0x300, &[100, 3000]), Vec::new());
        b.1[0x1_8000 + SLOT_PAGE as usize + 7 - 100] ^= 1;
        assert_eq!(hand_over(&mut b, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL), Outcome::Refused(Why::BadLayer));
        assert!(!b.0.log.iter().any(|l| l == "record" || l.starts_with("launch") || l.starts_with("enter")), "{:?}", b.0.log);
        let mut b = Slotted(Mock::new(&layer), std::vec![0xffu8; 0x4_0000], Vec::new());
        assert_eq!(hand_over(&mut b, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL), Outcome::Refused(Why::NoLayer));
    }

    #[test]
    fn a_board_that_has_no_bytes_for_the_layer_is_refused_even_when_the_sum_is_zero() {
        // the byte sum of an empty layer is zero, which a record of all-zero bytes also claims
        let layer = std::vec![0u8; 64];
        let mut m = Mock::new(&layer);
        m.layer.clear();
        assert_eq!(go(&mut m), Outcome::Refused(Why::BadLayer));
        assert!(!m.log.iter().any(|l| l == "record" || l.starts_with("enter")), "{:?}", m.log);
    }

    #[test]
    fn the_packers_record_page_is_a_record_the_hand_over_believes() {
        // tools/pack/test_layerslot.py asserts `record_page("ip27", layer)` begins with these bytes for the same 64-byte layer
        let mut page = std::vec![0u8; READ_MAX];
        page[..30].copy_from_slice(&[0x4e, 0x54, 0x43, 0x4c, 0x01, 0x1b, 0x00, 0x00, 0xa0, 0x41, 0x10, 0x00, 0xa0, 0x06, 0x00, 0x00, 0x00, 0x41, 0x10, 0x00, 0x00, 0x00, 0x00, 0x40, 0x00, 0x00, 0x1c, 0xe0, 0x00, 0x8f]);
        let layer = layer_bytes(64);
        assert_eq!(read_header(&page), Some(Header { entry: ENTRY, stack: STACK, layer_at: LAYER_PHYS, layer_len: 64, layer_sum: sum32(&layer) }));
    }
}

// ---- the board: Origin 200 and 2000

/// Size of one bank from its 3-bit code: 4 MiB shifted left by the code, 0 meaning empty.
pub const fn bank_bytes(code: u64) -> u64 {
    if code == 0 { 0 } else { 4 << 20 << code }
}

/// One bank per 512 MiB of node address space (address bits 31:29 select it).
pub const BANK_STRIDE: u64 = 512 << 20;

/// The `(first page, pages)` of each populated bank in the memory configuration word: eight 3-bit size codes in bits 23:0
/// (`chainload::ip27::banks`).
pub fn banks(config: u64, mut out: impl FnMut(u32, u32)) {
    for i in 0..8u64 {
        let bytes = bank_bytes(config >> (3 * i) & 7);
        if bytes != 0 {
            out(((i * BANK_STRIDE) >> 12) as u32, (bytes >> 12) as u32);
        }
    }
}

/// Polls `state` until it stops reading 1 (the processor has not taken its request) or `limit` ticks of `now` pass; true when taken.
fn wait_taken(mut state: impl FnMut() -> u64, mut now: impl FnMut() -> u32, limit: u32) -> bool {
    let t0 = now();
    while state() == 1 {
        if now().wrapping_sub(t0) >= limit {
            return false;
        }
    }
    true
}

/// At least a second of Count, which runs at half the pipeline clock: 200 ticks a microsecond covers any R10000 or R12000 part.
const TAKE_TICKS: u32 = 200_000_000;

#[cfg(not(test))]
mod board {
    use super::*;
    use crate::hw::rd_hub;

    /// The node's own Hub registers through the uncached I/O window, as the PROM's reset code reaches them.
    const LOCAL: u64 = 0x9200_0000_0100_0000;
    /// Uncached node memory.
    const RAM: u64 = 0x9000_0000_0000_0000;
    /// The boot flash through the reset vector's window (kseg1), the one a little-endian CPU's flash lane (`hw::FLASH_LANE`) describes.
    const FLASH: u64 = 0xffff_ffff_bfc0_0000;
    const MD_MEMORY_CONFIG: u64 = LOCAL + 0x20_0018;
    const NI_STATUS_REV_ID: u64 = LOCAL + 0x60_0000;
    const CPU_NUM: u64 = 0x20;
    const CPU_PRESENT_B: u64 = 0x48;
    const BOARD_IP27: u8 = 27;
    /// Where `tools/pack/ip27pack.py` writes the slot table (`SLOT_TABLE` there): the 72 bytes between the unpacker's patch and its code.
    const SLOT_TABLE: u32 = 0x5_b1b8;
    /// The PROM's launch interface, slot 0x38 of its reset-vector jump table: `(node, slice, entry, arg, sp, gp)`, which IRIX calls to
    /// start its other processors (chips `platforms/ip27/prom-node-numbering.md`, "The slave loop and the launch handshake").
    const LAUNCH_SLOT: u64 = 0xffff_ffff_bfc0_0038;
    /// Slot 0x48: `(node, slice)` gives 1 while the processor has not taken its request, 2 while it runs it, else 0.
    const STATE_SLOT: u64 = 0xffff_ffff_bfc0_0048;

    pub struct Ip27;

    fn ram(phys: u32, len: usize) -> &'static mut [u8] {
        unsafe { core::slice::from_raw_parts_mut((RAM + u64::from(phys)) as *mut u8, len) }
    }

    fn flash(off: u32) -> u8 {
        unsafe { crate::hw::rd_flash8(FLASH + u64::from(off)) }
    }

    /// Index Writeback Invalidate on both ways of `size / 256 + 1` lines of the secondary cache, as the IP35 PROM does before it
    /// jumps: dirty lines left over the staging area must not be written back over the layer stored uncached next.
    unsafe fn write_back_scache() {
        let lines = unsafe { crate::names::secondary_cache_size() } / 256 + 1;
        let mut at: u64 = 21 << 59;
        unsafe { core::arch::asm!("mtc0 $zero, $28", "mtc0 $zero, $29", "mtc0 $zero, $26", options(nostack)) };
        for _ in 0..lines {
            unsafe { core::arch::asm!("cache 0x3, 0({a})", "cache 0x3, 1({a})", a = in(reg) at, options(nostack)) };
            at += 128;
        }
    }

    impl Board for Ip27 {
        const BOARD: u8 = BOARD_IP27;
        fn say(&mut self, text: &'static [u8]) {
            unsafe { crate::names::console_printf(text.as_ptr() as u64) };
        }
        fn load_record_page(&mut self, rec: &mut [u8]) -> bool {
            slot_page(&mut flash, SLOT_TABLE, rec)
        }
        fn load_layer(&mut self, len: u32) -> &[u8] {
            unsafe { write_back_scache() };
            let dst = ram(LAYER_PHYS, len as usize);
            if slot_layer(&mut flash, SLOT_TABLE, dst) { dst } else { &[] }
        }
        fn record_ram(&mut self) -> &mut [u8] {
            ram(RECORD_PHYS, RECORD_MAX)
        }
        fn regs(&mut self, out: &mut dyn FnMut(u64, u64)) {
            out(MD_MEMORY_CONFIG & 0x0fff_ffff, unsafe { rd_hub(MD_MEMORY_CONFIG) });
        }
        fn ranges(&mut self, out: &mut dyn FnMut(u32, u32)) {
            banks(unsafe { rd_hub(MD_MEMORY_CONFIG) }, |first, pages| out(first, pages));
        }
        /// The node's other slice, when the Hub says it is fitted (the stage reads CPU_PRESENT_B the same way).
        fn others(&mut self, out: &mut dyn FnMut(u64, u64)) {
            let node = (unsafe { rd_hub(NI_STATUS_REV_ID) } >> 8) & 0xff;
            let me = unsafe { rd_hub(LOCAL + CPU_NUM) } & 1;
            if me == 1 || unsafe { rd_hub(LOCAL + CPU_PRESENT_B) } & 1 != 0 {
                out(node, 1 - me);
            }
        }
        fn launch(&mut self, node: u64, position: u64, entry: u64, arg: u64) {
            let launch: unsafe extern "C" fn(u64, u64, u64, u64, u64, u64) = unsafe { core::mem::transmute(LAUNCH_SLOT) };
            unsafe { launch(node, position, entry, arg, 0, 0) };
            // the layer lays its firmware pages over the launch blocks at once, so the processor must have taken its request first
            let state: unsafe extern "C" fn(u64, u64) -> u64 = unsafe { core::mem::transmute(STATE_SLOT) };
            wait_taken(|| unsafe { state(node, position) }, || crate::mfc0!("9") as u32, TAKE_TICKS);
        }
        fn enter(&mut self, entry: u32, arg: u32) {
            // no cache clean-up flags: the layer runs uncached
            unsafe { crate::names::jump_to_program(entry as i32 as i64 as u64, arg as i32 as i64 as u64, 0, 0, 0) };
        }
    }

    /// Called from the start-up sequence in place of loading the base I/O PROM; it returns only when it refused.
    #[inline(never)]
    #[unsafe(export_name = "rb_nt_handover")]
    #[unsafe(link_section = ".text.ovf.fn_514c4.nthand")]
    pub extern "C" fn enter_layer() {
        hand_over(&mut Ip27, &NO_LAYER, &BAD_LAYER, &NO_RAM, &FULL);
    }
}

#[cfg(not(test))]
pub use board::enter_layer;

#[cfg(test)]
mod tests {
    extern crate chainload;
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn decode(config: u64) -> Vec<(u32, u32)> {
        let mut v = Vec::new();
        banks(config, |first, pages| v.push((first, pages)));
        v
    }

    #[test]
    fn the_banks_are_the_chain_loaders() {
        for config in [0, 5, 5 | 6 << 3, 0o7777_7777, 0x0123_4567_89ab_cdef, 0x00ff_ffff] {
            assert_eq!(decode(config), chainload::ip27::banks(config).collect::<Vec<_>>(), "{config:#x}");
        }
    }

    #[test]
    fn a_128_mib_bank_zero_is_one_range_from_page_zero_and_bank_one_starts_at_512_mib() {
        assert_eq!(decode(5), [(0, 0x8000)]);
        assert_eq!(decode(5 | 6 << 3), [(0, 0x8000), (0x2_0000, 0x1_0000)]);
    }

    /// A clock that advances `step` ticks a read, and a state that reads 1 for the first `polls` reads and `after` from then on.
    fn run(polls: u32, after: u64, step: u32, start: u32, limit: u32) -> (bool, u32) {
        let (mut reads, mut t) = (0u32, start);
        let taken = wait_taken(
            || {
                reads += 1;
                if reads <= polls { 1 } else { after }
            },
            || {
                t = t.wrapping_add(step);
                t
            },
            limit,
        );
        (taken, reads)
    }

    #[test]
    fn the_wait_ends_when_the_processor_has_taken_its_request() {
        assert_eq!(run(5, 2, 1, 0, 1000), (true, 6));
        assert_eq!(run(5, 0, 1, 0, 1000), (true, 6));
        assert_eq!(run(0, 2, 1, 0, 1000), (true, 1));
    }

    #[test]
    fn a_processor_that_never_answers_ends_the_wait_at_the_limit() {
        let (taken, reads) = run(u32::MAX, 0, 10, 0, 1000);
        assert!(!taken);
        assert!((100..=102).contains(&reads), "{reads}");
    }

    #[test]
    fn the_limit_holds_across_the_counters_wrap() {
        let (taken, reads) = run(u32::MAX, 0, 10, u32::MAX - 500, 1000);
        assert!(!taken);
        assert!((100..=102).contains(&reads), "{reads}");
    }

    #[test]
    fn the_registers_the_layer_restores_are_the_chain_loaders() {
        assert_eq!(0x0100_0000 + 0x20_0018, chainload::ip27::MD_MEMORY_CONFIG);
    }
}
