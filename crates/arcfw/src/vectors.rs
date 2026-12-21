//! The exception vectors a front-end borrows from the PROM it runs behind.
//! The PROM's vectors at the bottom of RAM stay the PROM's: a front-end puts its own over them
//! only while it probes, then gives them back.

/// The four RAM vectors (TLB refill, XTLB refill, cache error, general), as offsets from the bottom of RAM.
pub const SLOTS: [u32; 4] = [0x0, 0x80, 0x100, 0x180];
/// Words a front-end's vector stub takes at each slot.
pub const STUB_WORDS: usize = 4;

/// What the PROM left in the slots, as the words the front-end wrote over.
pub struct Borrowed([u32; SLOTS.len() * STUB_WORDS]);

impl Borrowed {
    pub const fn new() -> Self {
        Self([0; SLOTS.len() * STUB_WORDS])
    }

    /// Keeps the PROM's words and writes `stub` in each slot. `read` and `write` take a word's offset from the bottom of RAM.
    pub fn borrow(&mut self, stub: [u32; STUB_WORDS], mut read: impl FnMut(u32) -> u32, mut write: impl FnMut(u32, u32)) {
        for (s, slot) in SLOTS.iter().enumerate() {
            for (w, word) in stub.iter().enumerate() {
                let at = slot + 4 * w as u32;
                self.0[s * STUB_WORDS + w] = read(at);
                write(at, *word);
            }
        }
    }

    /// Writes the PROM's words back and says whether every one reads back as it was.
    pub fn give_back(&self, mut read: impl FnMut(u32) -> u32, mut write: impl FnMut(u32, u32)) -> bool {
        let mut same = true;
        for (s, slot) in SLOTS.iter().enumerate() {
            for w in 0..STUB_WORDS {
                let at = slot + 4 * w as u32;
                write(at, self.0[s * STUB_WORDS + w]);
                same &= read(at) == self.0[s * STUB_WORDS + w];
            }
        }
        same
    }
}

impl Default for Borrowed {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const STUB: [u32; STUB_WORDS] = [0x3c1a_a001, 0x375a_0000, 0x0340_0008, 0];

    fn ram() -> RefCell<[u32; 0x200 / 4]> {
        RefCell::new(core::array::from_fn(|i| 0x9000_0000 + i as u32))
    }

    #[test]
    fn the_stub_is_in_every_slot_while_borrowed_and_the_proms_words_are_back_after() {
        let mem = ram();
        let before = *mem.borrow();
        let mut b = Borrowed::new();
        b.borrow(STUB, |a| mem.borrow()[a as usize / 4], |a, v| mem.borrow_mut()[a as usize / 4] = v);
        for slot in SLOTS {
            assert_eq!(&mem.borrow()[slot as usize / 4..][..STUB_WORDS], &STUB, "slot {slot:#x}");
        }
        assert!(b.give_back(|a| mem.borrow()[a as usize / 4], |a, v| mem.borrow_mut()[a as usize / 4] = v));
        assert_eq!(*mem.borrow(), before);
    }

    #[test]
    fn words_between_the_stubs_are_never_touched() {
        let mem = ram();
        let mut b = Borrowed::new();
        b.borrow(STUB, |a| mem.borrow()[a as usize / 4], |a, v| mem.borrow_mut()[a as usize / 4] = v);
        let hole = 0x10 / 4;
        assert_eq!(mem.borrow()[hole], 0x9000_0000 + hole as u32);
    }

    #[test]
    fn a_word_that_does_not_read_back_is_reported() {
        let mem = ram();
        let mut b = Borrowed::new();
        b.borrow(STUB, |a| mem.borrow()[a as usize / 4], |a, v| mem.borrow_mut()[a as usize / 4] = v);
        // a write to the general vector that does not stick
        let stuck = |a, v| if a != 0x184 { mem.borrow_mut()[a as usize / 4] = v };
        assert!(!b.give_back(|a| mem.borrow()[a as usize / 4], stuck));
    }
}
