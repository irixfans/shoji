//! The loader heap: a bump allocator over pages the memory list calls loader heap (type 7). The kernel reads what is built
//! here after the jump, so every address handed out is the KSEG0 alias and nothing is ever freed.

pub struct Heap {
    base: u32,
    size: u32,
    used: u32,
}

pub fn put32(addr: u32, v: u32) {
    unsafe { core::ptr::write_unaligned(addr as *mut u32, v) }
}

pub fn put16(addr: u32, v: u16) {
    unsafe { core::ptr::write_unaligned(addr as *mut u16, v) }
}

pub fn get32(addr: u32) -> u32 {
    unsafe { core::ptr::read_unaligned(addr as *const u32) }
}

impl Heap {
    /// `size` bytes at the KSEG0 address `base`, zeroed.
    pub fn new(base: u32, size: u32) -> Self {
        unsafe { core::ptr::write_bytes(base as *mut u8, 0, size as usize) };
        Heap { base, size, used: 0 }
    }

    pub fn used(&self) -> u32 {
        self.used
    }

    /// `size` zeroed bytes aligned to `align` (a power of two); `None` when the heap is full.
    pub fn alloc(&mut self, size: u32, align: u32) -> Option<u32> {
        let at = self.used.checked_add(align - 1)? & !(align - 1);
        let end = at.checked_add(size)?;
        if end > self.size {
            return None;
        }
        self.used = end;
        Some(self.base + at)
    }

    pub fn bytes(&mut self, data: &[u8]) -> Option<u32> {
        let a = self.alloc(data.len() as u32, 4)?;
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), a as *mut u8, data.len()) };
        Some(a)
    }

    /// `s` as a NUL-terminated byte string.
    pub fn cstr(&mut self, s: &[u8]) -> Option<u32> {
        let a = self.alloc(s.len() as u32 + 1, 4)?;
        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), a as *mut u8, s.len()) };
        Some(a)
    }

    /// `s` (ASCII) widened to UTF-16 with a NUL after it, stored as a `UNICODE_STRING` at `at`: length and maximum length are
    /// both the byte count without the NUL (the form the shipped loaders leave).
    pub fn unicode_at(&mut self, at: u32, s: &[u8]) -> Option<()> {
        let buf = self.alloc(2 * s.len() as u32 + 2, 4)?;
        for (i, &c) in s.iter().enumerate() {
            put16(buf + 2 * i as u32, u16::from(c));
        }
        let n = 2 * s.len() as u32;
        put32(at, n | n << 16);
        put32(at + 4, buf);
        Some(())
    }

    /// Like `unicode_at` for UTF-16 text already in memory (a hive value, with the NUL it carries if `keep_nul`).
    pub fn unicode_raw_at(&mut self, at: u32, utf16: &[u8]) -> Option<()> {
        let buf = self.bytes(utf16)?;
        let _ = self.alloc(2, 1)?;
        let n = utf16.len() as u32;
        put32(at, n | n << 16);
        put32(at + 4, buf);
        Some(())
    }
}
