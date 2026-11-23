//! A recording backend: host tests run HAL code against it and assert what it did.
use crate::{rule, Backend};
use std::collections::{BTreeMap, VecDeque};
use std::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Load8(u32, u8),
    Load32(u32, u32),
    Load64(u32, u64),
    Store8(u32, u8),
    Store32(u32, u32),
    Store64(u32, u64),
    RamStore32(u32, u32),
    Sync,
    Cache(u8, u32),
    SetStatus(u32),
    Tlb { index: u32, hi: u32, lo0: u32, lo1: u32 },
    SetCompare(u32),
}

#[derive(Default)]
pub struct Recorder {
    pub ops: Vec<Op>,
    pub status: u32,
    pub wired: u32,
    pub entry_hi: u32,
    pub count: u32,
    /// Added to Count on every read.
    pub count_step: u32,
    sticky: BTreeMap<(u8, u32), u64>,
    queued: BTreeMap<(u8, u32), VecDeque<u64>>,
}

impl Recorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// What loads of `width` bits at `addr` return from now on, as the CPU sees the raw bytes.
    pub fn set_raw(&mut self, width: u8, addr: u32, v: u64) {
        self.sticky.insert((width, addr), v);
    }

    /// A value that the next load of `width` bits at `addr` returns, then the sticky one.
    pub fn queue_raw(&mut self, width: u8, addr: u32, v: u64) {
        self.queued.entry((width, addr)).or_default().push_back(v);
    }

    /// The register at `addr` holds logical value `v`: stores what a little-endian CPU reads.
    pub fn set_reg64(&mut self, addr: u32, v: u64) {
        self.set_raw(64, addr, rule::wire64(v));
    }
    pub fn set_reg32(&mut self, addr: u32, v: u32) {
        self.set_raw(32, addr, rule::wire32(v) as u64);
    }
    pub fn set_reg8(&mut self, addr: u32, v: u8) {
        self.set_raw(8, addr, v as u64);
    }

    fn load(&mut self, width: u8, addr: u32) -> u64 {
        if let Some(v) = self.queued.get_mut(&(width, addr)).and_then(|q| q.pop_front()) {
            return v;
        }
        self.sticky.get(&(width, addr)).copied().unwrap_or(0)
    }

    pub fn cache_ops(&self) -> Vec<(u8, u32)> {
        self.ops
            .iter()
            .filter_map(|o| if let Op::Cache(op, a) = o { Some((*op, *a)) } else { None })
            .collect()
    }

    pub fn stores64(&self) -> Vec<(u32, u64)> {
        self.ops
            .iter()
            .filter_map(|o| if let Op::Store64(a, v) = o { Some((*a, *v)) } else { None })
            .collect()
    }

    pub fn stores8(&self) -> Vec<(u32, u8)> {
        self.ops
            .iter()
            .filter_map(|o| if let Op::Store8(a, v) = o { Some((*a, *v)) } else { None })
            .collect()
    }
}

impl Backend for Recorder {
    fn load8(&mut self, addr: u32) -> u8 {
        let v = self.load(8, addr) as u8;
        self.ops.push(Op::Load8(addr, v));
        v
    }
    fn load32(&mut self, addr: u32) -> u32 {
        let v = self.load(32, addr) as u32;
        self.ops.push(Op::Load32(addr, v));
        v
    }
    fn load64(&mut self, addr: u32) -> u64 {
        let v = self.load(64, addr);
        self.ops.push(Op::Load64(addr, v));
        v
    }
    fn store8(&mut self, addr: u32, v: u8) {
        self.ops.push(Op::Store8(addr, v));
    }
    fn store32(&mut self, addr: u32, v: u32) {
        self.ops.push(Op::Store32(addr, v));
    }
    fn store64(&mut self, addr: u32, v: u64) {
        self.ops.push(Op::Store64(addr, v));
    }
    fn sync(&mut self) {
        self.ops.push(Op::Sync);
    }
    fn ram_store32(&mut self, addr: u32, v: u32) {
        self.ops.push(Op::RamStore32(addr, v));
    }
    fn cache(&mut self, op: u8, addr: u32) {
        self.ops.push(Op::Cache(op, addr));
    }
    fn status(&mut self) -> u32 {
        self.status
    }
    fn set_status(&mut self, v: u32) {
        self.status = v;
        self.ops.push(Op::SetStatus(v));
    }
    fn wired(&mut self) -> u32 {
        self.wired
    }
    fn entry_hi(&mut self) -> u32 {
        self.entry_hi
    }
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32) {
        self.ops.push(Op::Tlb { index, hi, lo0, lo1 });
    }
    fn count(&mut self) -> u32 {
        let c = self.count;
        self.count = self.count.wrapping_add(self.count_step);
        c
    }
    fn set_compare(&mut self, v: u32) {
        self.ops.push(Op::SetCompare(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_registers_swap_and_bytes_do_not() {
        let mut r = Recorder::new();
        r.set_reg64(0x100, 0x0102_0304_0506_0708);
        r.set_reg32(0x200, 0x1122_3344);
        r.set_reg8(0x300, 0xab);
        assert_eq!(rule::read64(&mut r, 0x100), 0x0102_0304_0506_0708);
        assert_eq!(rule::read32(&mut r, 0x200), 0x1122_3344);
        assert_eq!(rule::read8(&mut r, 0x300), 0xab);
        rule::write64(&mut r, 0x108, 0x0102_0304_0506_0708);
        rule::write32(&mut r, 0x204, 0x1122_3344);
        rule::write8(&mut r, 0x301, 0xcd);
        assert_eq!(r.ops[3..], [
            Op::Store64(0x108, rule::wire64(0x0102_0304_0506_0708)),
            Op::Store32(0x204, rule::wire32(0x1122_3344)),
            Op::Store8(0x301, 0xcd),
        ]);
    }

    #[test]
    fn byte_device_registers_sit_in_lane_seven() {
        assert_eq!(rule::dev_byte(0xbf3a_0000, 0), 0xbf3a_0007);
        assert_eq!(rule::dev_byte(0xbf3a_0000, 0x0b), 0xbf3a_0b07);
    }

    #[test]
    fn descriptor_fields_are_big_endian_by_byte_address() {
        let v = rule::be32(0x1122_3344);
        assert_eq!(v.to_le_bytes(), [0x11, 0x22, 0x33, 0x44]);
        assert_eq!(rule::be64(1).to_le_bytes(), [0, 0, 0, 0, 0, 0, 0, 1]);
    }

    #[test]
    fn queued_loads_come_before_the_sticky_value() {
        let mut r = Recorder::new();
        r.set_reg8(0x10, 1);
        r.queue_raw(8, 0x10, 0x80);
        assert_eq!(r.load8(0x10), 0x80);
        assert_eq!(r.load8(0x10), 1);
    }
}
