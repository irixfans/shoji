//! The start-up checks that need no hardware: the two register windows the HAL assigned, and whether a ring is addressable.

/// One register window of a `CM_RESOURCE_LIST`: its start (low word) and whether it is I/O port space (the chip's BARs are I/O
/// space) or memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bar {
    pub start: u32,
    pub port: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bars {
    pub ccs: Bar,
    pub mt: Bar,
}

const TYPE_PORT: u32 = 1;
const TYPE_MEMORY: u32 = 3;

/// The two windows in a `CM_RESOURCE_LIST` (five header words, then four a descriptor: type, start low, start high, length): BAR0
/// (32 bytes) comes first, then BAR1 (128 bytes). Descriptors of other types, such as the interrupt, are skipped. Start high is
/// ignored, as the MIPS drivers always have.
pub fn bars(words: &[u32]) -> Option<Bars> {
    let count = *words.get(4)? as usize;
    let mut found = words.get(5..)?.chunks_exact(4).take(count).filter_map(|d| match d[0] & 0xff {
        t @ (TYPE_PORT | TYPE_MEMORY) => Some((Bar { start: d[1], port: t == TYPE_PORT }, d[3])),
        _ => None,
    });
    let (ccs, n) = found.next()?;
    let (mt, m) = found.next()?;
    (n >= crate::CCS_BYTES && m >= crate::MT_BYTES).then_some(Bars { ccs, mt })
}

/// The engines' address registers are 32 bits (64-bit addressing is inferred unsupported), so a ring must end at or below 4 GiB.
pub fn dma_fits(logical: u64, bytes: usize) -> bool {
    logical + bytes as u64 <= 1 << 32
}
