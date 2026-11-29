//! The block the miniport allocates at attach and hands to the display driver in one private request. The common header's
//! layout and the head tails are a later change; this is the allocation and the hand-over.
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;

use crate::req::out_buf;

/// Where non-paged memory comes from: the kernel's pool in a miniport, a recording one in a host test.
pub trait NonPagedPool {
    /// `bytes` of non-paged memory, or null.
    fn alloc(&mut self, bytes: u32) -> *mut u8;
}

/// What the hand-over request answers.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handover {
    /// The block's kernel address.
    pub base: u32,
    pub len: u32,
}

pub struct SharedBlock {
    base: *mut u8,
    len: u32,
}

impl SharedBlock {
    pub const EMPTY: SharedBlock = SharedBlock { base: ptr::null_mut(), len: 0 };

    /// Allocates and zeroes `len` bytes; `None` when the pool has none.
    pub fn alloc(pool: &mut impl NonPagedPool, len: u32) -> Option<SharedBlock> {
        let base = pool.alloc(len);
        if base.is_null() {
            return None;
        }
        // SAFETY: the pool returned `len` writable bytes.
        unsafe { ptr::write_bytes(base, 0, len as usize) };
        Some(SharedBlock { base, len })
    }

    pub fn base(&self) -> *mut u8 {
        self.base
    }

    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.base.is_null()
    }

    /// Answers the hand-over request into its output buffer and returns the bytes written, or `None` when the buffer is
    /// too small or there is no block.
    ///
    /// # Safety
    /// `out` must be valid for `out_len` bytes and aligned for [`Handover`].
    pub unsafe fn hand_over(&self, out: *mut c_void, out_len: u32) -> Option<u32> {
        if self.is_empty() {
            return None;
        }
        let o = out_buf::<Handover>(out, out_len)?;
        *o = Handover { base: self.base as usize as u32, len: self.len };
        Some(size_of::<Handover>() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Heap(Option<[u8; 64]>);
    impl NonPagedPool for Heap {
        fn alloc(&mut self, _bytes: u32) -> *mut u8 {
            // dirty bytes, so the test sees the zeroing
            self.0 = Some([0xAA; 64]);
            self.0.as_mut().unwrap().as_mut_ptr()
        }
    }
    struct Empty;
    impl NonPagedPool for Empty {
        fn alloc(&mut self, _bytes: u32) -> *mut u8 {
            ptr::null_mut()
        }
    }

    #[test]
    fn alloc_zeroes_and_hands_over() {
        let mut heap = Heap(None);
        let b = SharedBlock::alloc(&mut heap, 48).unwrap();
        assert!(heap.0.unwrap()[..48].iter().all(|&x| x == 0));
        assert_eq!(heap.0.unwrap()[48], 0xAA);
        let mut h = Handover { base: 0, len: 0 };
        let n = unsafe { b.hand_over((&mut h as *mut Handover).cast(), 8) };
        assert_eq!(n, Some(8));
        assert_eq!((h.base, h.len), (b.base() as usize as u32, 48));
    }

    #[test]
    fn hand_over_refuses_small_buffer_and_no_block() {
        let mut heap = Heap(None);
        let b = SharedBlock::alloc(&mut heap, 16).unwrap();
        let mut h = Handover { base: 0, len: 0 };
        assert_eq!(unsafe { b.hand_over((&mut h as *mut Handover).cast(), 7) }, None);
        assert!(SharedBlock::alloc(&mut Empty, 16).is_none());
        assert_eq!(unsafe { SharedBlock::EMPTY.hand_over((&mut h as *mut Handover).cast(), 8) }, None);
    }
}
