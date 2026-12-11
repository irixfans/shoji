//! The five geometry-engine tables the client library loads when a context opens: two exponential tables it computes, and
//! three 156-word blocks it copies from a constant table of its own (gr4 `software/opengl/gl-commands.md`, `InitTables`).
//! Whether the board draws without them is unknown, so a context built without the real blocks keeps the CPU path.
use alloc::vec::Vec;

use mgras::ucode::{BLOCKS_BYTES, BLOCKS_SHA256};

use crate::board::{TableLoad, Tables};

pub const SMALL_WORDS: usize = 128;
pub const LARGE_WORDS: usize = 256;
pub const BLOCK_WORDS: usize = 156;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablesError {
    /// The blocks are not the library's table (wrong size or digest).
    Blocks,
    /// A destination word is zero: the listing did not give one.
    Destination,
}

/// `exp(x)` for `-16 <= x <= 0` to double precision, as libm's returns it for these arguments (the library stores the result as a float).
fn exp(x: f64) -> f64 {
    const LN2_HI: f64 = 0.693_147_180_369_123_816_490;
    const LN2_LO: f64 = 1.908_214_929_270_587_7e-10;
    const INV_LN2: f64 = 1.442_695_040_888_963_4;
    let k = (x * INV_LN2 - 0.5) as i32;
    let r = (x - k as f64 * LN2_HI) - k as f64 * LN2_LO;
    let (mut term, mut sum) = (1.0, 1.0);
    for n in 1..24 {
        term *= r / n as f64;
        sum += term;
    }
    sum * f64::from_bits(((1023 + k) as u64) << 52)
}

/// The data words of the two computed tables: `exp(-i / 16)` for 128 and `exp(-i / 4096)` for 256, as floats.
pub fn exp_tables() -> ([u32; SMALL_WORDS], [u32; LARGE_WORDS]) {
    let mut small = [0u32; SMALL_WORDS];
    let mut large = [0u32; LARGE_WORDS];
    for (i, w) in small.iter_mut().enumerate() {
        *w = (exp(-(i as f64) / 16.0) as f32).to_bits();
    }
    for (i, w) in large.iter_mut().enumerate() {
        *w = (exp(-(i as f64) / 4096.0) as f32).to_bits();
    }
    (small, large)
}

/// The five loads in the client's order. `dests` is `mgras::ucode::Listing::tables`; `blocks` is the library's 1,872-byte table.
pub fn init_tables(dests: [u32; 5], blocks: &[u8]) -> Result<Tables, TablesError> {
    if blocks.len() != BLOCKS_BYTES || file_core::sha256::sha256(blocks) != BLOCKS_SHA256 {
        return Err(TablesError::Blocks);
    }
    init_tables_unchecked(dests, blocks)
}

pub(crate) fn init_tables_unchecked(dests: [u32; 5], blocks: &[u8]) -> Result<Tables, TablesError> {
    if dests.contains(&0) {
        return Err(TablesError::Destination);
    }
    let (small, large) = exp_tables();
    let mut loads = Vec::with_capacity(5);
    loads.push(TableLoad { dest: dests[0], data: small.to_vec() });
    loads.push(TableLoad { dest: dests[1], data: large.to_vec() });
    for (i, block) in blocks.chunks_exact(BLOCK_WORDS * 4).enumerate() {
        let data = block.chunks_exact(4).map(|w| u32::from_be_bytes([w[0], w[1], w[2], w[3]])).collect();
        loads.push(TableLoad { dest: dests[2 + i], data });
    }
    Ok(Tables::Load(loads))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exponential_tables_are_libms_values_as_floats() {
        let (small, large) = exp_tables();
        for (i, &w) in small.iter().enumerate() {
            assert_eq!(w, ((-(i as f64) / 16.0).exp() as f32).to_bits(), "small {i}");
        }
        for (i, &w) in large.iter().enumerate() {
            assert_eq!(w, ((-(i as f64) / 4096.0).exp() as f32).to_bits(), "large {i}");
        }
        assert_eq!((small[0], large[0]), (1.0f32.to_bits(), 1.0f32.to_bits()));
    }

    fn blocks() -> Vec<u8> {
        (0..BLOCKS_BYTES).map(|i| (i * 7 + 1) as u8).collect()
    }

    #[test]
    fn five_loads_follow_in_the_clients_order_with_the_listings_destinations() {
        let Ok(Tables::Load(t)) = init_tables_unchecked([0x6c0, 0x740, 0x943, 0x9df, 0xa7b], &blocks()) else { panic!() };
        assert_eq!(t.iter().map(|l| (l.dest, l.data.len())).collect::<Vec<_>>(), [(0x6c0, 128), (0x740, 256), (0x943, 156), (0x9df, 156), (0xa7b, 156)]);
        // the blocks are the table's words read big-endian, in order
        assert_eq!(t[2].data[0], u32::from_be_bytes([1, 8, 15, 22]));
        assert_eq!(t[4].data[155], u32::from_be_bytes(blocks()[1868..].try_into().unwrap()));
    }

    #[test]
    fn a_missing_destination_or_a_table_that_is_not_the_librarys_gives_no_loads() {
        assert_eq!(init_tables_unchecked([0x6c0, 0, 0x943, 0x9df, 0xa7b], &blocks()), Err(TablesError::Destination));
        assert_eq!(init_tables([1, 2, 3, 4, 5], &blocks()), Err(TablesError::Blocks), "synthetic bytes have another digest");
        assert_eq!(init_tables([1, 2, 3, 4, 5], &blocks()[1..]), Err(TablesError::Blocks));
    }
}
