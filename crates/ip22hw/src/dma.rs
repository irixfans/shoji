//! HPC3 DMA descriptor chains: three words (buffer, count and flags, next
//! descriptor) padded to a quadword, chained through physical addresses.
//! Words are plain `u32`: the descriptor-endian bit in GIO_MISC is set for a
//! little-endian CPU, so nothing is swapped here.

pub const DESC_BYTES: u32 = 16;
const PAGE: u32 = 4096;
/// Last descriptor of a chain. On the Ethernet channels the same bit ends the
/// transmit chain and the receive ring.
pub const EOX: u32 = 1 << 31;
/// Ethernet: this buffer ends a packet (transmit) or holds exactly one (receive).
pub const EOXP: u32 = 1 << 30;
/// Ethernet: interrupt after the buffer is done.
pub const XIE: u32 = 1 << 29;
/// Ethernet transmit: the HPC3 sets it in the first descriptor of a packet
/// once the Seeq has sent it, and zeroes bits 14:0 with it (HPC3 2.4.2.1).
pub const TXD: u32 = 1 << 15;
/// Byte count field; on a received frame the HPC3 writes the residual here.
pub const BCNT: u32 = 0x3fff;
/// Ethernet receive: set on a buffer handed to the HPC3, clear once it is written
/// back. Bit 14 is reserved in the spec: a software expectation (Linux `sgiseeq`).
pub const RX_OWN: u32 = 1 << 14;
/// Ethernet transmit: set by software on a queued buffer, a software marker
/// in a reserved bit (Linux `sgiseeq`).
pub const TX_QUEUED: u32 = 1 << 24;

/// One descriptor as stored.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C, align(16))]
pub struct Desc {
    pub buf: u32,
    pub cnt: u32,
    pub next: u32,
    pub _pad: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ChainError {
    TooLong,
    Unaligned,
}

/// Build a chain for `runs` of (physical address, length) into `out`, whose
/// first element sits at physical `base` (quadword aligned and physically
/// contiguous). A descriptor never crosses a 4 KiB page, so runs split at
/// page boundaries. A zero-length end-of-chain descriptor is always appended:
/// the HPC3 refuses the last bytes of a receive otherwise (HPC3
/// specification, SCSI section). Returns the descriptors used.
pub fn build(
    out: &mut [Desc],
    base: u32,
    runs: impl Iterator<Item = (u32, u32)>,
) -> Result<usize, ChainError> {
    if base % DESC_BYTES != 0 {
        return Err(ChainError::Unaligned);
    }
    let mut n = 0usize;
    for (mut pa, mut len) in runs {
        while len > 0 {
            let c = len.min(PAGE - (pa % PAGE));
            // room for this descriptor and the final one
            if n + 1 >= out.len() {
                return Err(ChainError::TooLong);
            }
            if let Some(slot) = out.get_mut(n) {
                *slot = Desc { buf: pa, cnt: c, next: 0, _pad: 0 };
            }
            n += 1;
            pa = pa.wrapping_add(c);
            len -= c;
        }
    }
    match out.get_mut(n) {
        Some(slot) => *slot = Desc { buf: 0, cnt: EOX, next: 0, _pad: 0 },
        None => return Err(ChainError::TooLong),
    }
    n += 1;
    for (i, d) in out.iter_mut().take(n - 1).enumerate() {
        d.next = base + (i as u32 + 1) * DESC_BYTES;
    }
    Ok(n)
}
