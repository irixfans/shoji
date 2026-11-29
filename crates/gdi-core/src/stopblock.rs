//! The STOP-screen hand-back block: non-paged memory the miniport allocates at attach and the display DLL learns of
//! through one private request at `DrvEnablePDEV`. `HwResetHw` reads it at a bug check to finish or undo what the
//! DLL left half done. A fixed common header, then a head tail of bounded size. Plain data, so host tests cover it.

/// Layout version the miniport and the DLL must agree on; a block with another is left alone.
pub const VERSION: u32 = 1;
/// Words the head tail may use.
pub const TAIL_WORDS: usize = 16;
/// Header words before the tail.
pub const HEADER_WORDS: usize = 14;
/// The block's size in bytes.
pub const BYTES: usize = (HEADER_WORDS + TAIL_WORDS) * 4;

/// The private video request every miniport answers (the next function number after `IOCTL_SAY`): no input, a
/// [`Reply`] out.
pub const IOCTL_STOP_BLOCK: u32 = 0x0023_2008;

/// `state`: the DLL has not started, or is drawing; it stopped; `HwResetHw` took the board back.
pub const STATE_UNSET: u32 = 0;
pub const STATE_ALIVE: u32 = 1;
pub const STATE_DEAD: u32 = 2;
pub const STATE_TAKEN_BACK: u32 = 3;

/// `owner`: the desktop; any other value is a context handle.
pub const OWNER_DESKTOP: u32 = 0;

/// What the private request answers: the block's kernel address and its size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub addr: u32,
    pub len: u32,
}

/// One word per field, in this order, then the tail: the memory is the struct.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopBlock {
    pub version: u32,
    pub head_id: u32,
    pub state: u32,
    pub owner: u32,
    /// Bumped when GL state changed under the desktop: the DLL resends its 2D state.
    pub generation: u32,
    /// The command open on the board: its first word, the words it still owes, whether a burst is open, the words sent.
    pub open_first: u32,
    pub open_owed: u32,
    pub open_burst: u32,
    pub open_sent: u32,
    pub mid_command: u32,
    pub lane_rule: u32,
    pub boot_mode: u32,
    pub takeovers: u32,
    /// Words of `tail` that mean something.
    pub tail_len: u32,
    pub tail: [u32; TAIL_WORDS],
}

const _: () = assert!(core::mem::size_of::<StopBlock>() == BYTES);

impl StopBlock {
    pub const fn new(head_id: u32) -> StopBlock {
        StopBlock {
            version: VERSION,
            head_id,
            state: STATE_UNSET,
            owner: OWNER_DESKTOP,
            generation: 0,
            open_first: 0,
            open_owed: 0,
            open_burst: 0,
            open_sent: 0,
            mid_command: 0,
            lane_rule: 0,
            boot_mode: 0,
            takeovers: 0,
            tail_len: 0,
            tail: [0; TAIL_WORDS],
        }
    }

    /// The words in memory order.
    pub fn to_words(&self) -> [u32; HEADER_WORDS + TAIL_WORDS] {
        let mut w = [0u32; HEADER_WORDS + TAIL_WORDS];
        w[..HEADER_WORDS].copy_from_slice(&[
            self.version,
            self.head_id,
            self.state,
            self.owner,
            self.generation,
            self.open_first,
            self.open_owed,
            self.open_burst,
            self.open_sent,
            self.mid_command,
            self.lane_rule,
            self.boot_mode,
            self.takeovers,
            self.tail_len,
        ]);
        w[HEADER_WORDS..].copy_from_slice(&self.tail);
        w
    }

    /// None: too short, another layout version, or a tail length past [`TAIL_WORDS`].
    pub fn from_words(w: &[u32]) -> Option<StopBlock> {
        if w.len() < HEADER_WORDS + TAIL_WORDS || w[0] != VERSION || w[13] as usize > TAIL_WORDS {
            return None;
        }
        let mut tail = [0u32; TAIL_WORDS];
        tail.copy_from_slice(&w[HEADER_WORDS..HEADER_WORDS + TAIL_WORDS]);
        Some(StopBlock {
            version: w[0],
            head_id: w[1],
            state: w[2],
            owner: w[3],
            generation: w[4],
            open_first: w[5],
            open_owed: w[6],
            open_burst: w[7],
            open_sent: w[8],
            mid_command: w[9],
            lane_rule: w[10],
            boot_mode: w[11],
            takeovers: w[12],
            tail_len: w[13],
            tail,
        })
    }

    /// The block `reply` names, if it is the right size and layout.
    ///
    /// # Safety
    /// `reply.addr` is the block the miniport made, valid and word-aligned for as long as the pointer is used.
    pub unsafe fn at(reply: Reply) -> Option<*mut StopBlock> {
        let p = reply.addr as usize as *mut StopBlock;
        if p.is_null() || (reply.len as usize) < BYTES || reply.addr % 4 != 0 {
            return None;
        }
        (core::ptr::addr_of!((*p).version).read_volatile() == VERSION).then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> StopBlock {
        let mut b = StopBlock::new(7);
        (b.state, b.owner, b.generation) = (STATE_ALIVE, 3, 9);
        (b.open_first, b.open_owed, b.open_burst, b.open_sent) = (0xdead_0001, 5, 1, 2);
        (b.mid_command, b.lane_rule, b.boot_mode, b.takeovers) = (1, 2, 4, 6);
        b.tail_len = 13;
        for (i, t) in b.tail.iter_mut().enumerate() {
            *t = 0x100 + i as u32;
        }
        b
    }

    #[test]
    fn the_words_round_trip_and_match_the_struct_in_memory() {
        let b = sample();
        assert_eq!(StopBlock::from_words(&b.to_words()), Some(b));
        // SAFETY: StopBlock is repr(C) words
        let mem: [u32; HEADER_WORDS + TAIL_WORDS] = unsafe { core::mem::transmute(b) };
        assert_eq!(mem, b.to_words());
        assert_eq!(core::mem::size_of::<StopBlock>(), BYTES);
    }

    #[test]
    fn another_version_a_short_slice_or_an_overlong_tail_is_refused() {
        let w = sample().to_words();
        let mut v = w;
        v[0] = VERSION + 1;
        assert_eq!(StopBlock::from_words(&v), None);
        assert_eq!(StopBlock::from_words(&w[..w.len() - 1]), None);
        let mut t = w;
        t[13] = TAIL_WORDS as u32 + 1;
        assert_eq!(StopBlock::from_words(&t), None);
    }

    #[test]
    fn a_reply_must_name_a_whole_block_of_this_version() {
        let mut b = sample();
        let at = &mut b as *mut StopBlock;
        let ok = Reply { addr: at as usize as u32, len: BYTES as u32 };
        // host pointers may not fit the reply's 32 bits, so only the refusals are checked through `at`
        if at as usize <= u32::MAX as usize {
            assert_eq!(unsafe { StopBlock::at(ok) }, Some(at));
            b.version = 0;
            assert_eq!(unsafe { StopBlock::at(ok) }, None);
        }
        assert_eq!(unsafe { StopBlock::at(Reply { addr: 0, len: BYTES as u32 }) }, None);
        assert_eq!(unsafe { StopBlock::at(Reply { addr: 4, len: BYTES as u32 - 1 }) }, None);
    }
}
