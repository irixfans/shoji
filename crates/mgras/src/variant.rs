//! Which IMPACT board the window holds, from the two board-version words: product, engine counts and texture memory (gr4
//! `devices/mgras/board-identity.md` and `two-re.md`). Every rule is inferred from IRIX's reading of the words, not measured on a board.
use mgras_defs::mgras::{bdvers1, bdvers2, BOARD_CONFIG_OFFSET};
use mmio::{Io, Lane};

use crate::layout::Host;
use crate::ucode::BDVERS2_OFFSET;

/// `bdvers1::rb_revision` values of product 0 that leave one raster engine (board-identity, "Product ID and what it decides").
const ONE_RE_RB_REVISIONS: [u32; 2] = [3, 7];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variant {
    pub product: u32,
    pub ge_count: u32,
    pub re_count: u32,
    /// TRAMs on each raster engine's path; path 1 is 0 on a one-engine board.
    pub trams: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariantError {
    /// The engine count field reads 3; no IMPACT board has more than two.
    GeCount,
}

impl Variant {
    pub fn decode(bdvers2_word: u32, board_config_word: u32) -> Result<Variant, VariantError> {
        let product = bdvers2::product::get(bdvers2_word);
        let ge_count = bdvers2::ge_count::get(bdvers2_word);
        if ge_count > 2 {
            return Err(VariantError::GeCount);
        }
        let fields = [bdvers1::tram_field_0::get(board_config_word), bdvers1::tram_field_1::get(board_config_word)];
        let (re_count, trams) = match product {
            bdvers2::product::INDIGO2_GIO => {
                let one = ONE_RE_RB_REVISIONS.contains(&bdvers1::rb_revision::get(board_config_word));
                // a field is the power of two a board has, so a one-engine board's second path is empty
                (if one { 1 } else { 2 }, [1 << fields[0], if one { 0 } else { 1 << fields[1] }])
            }
            bdvers2::product::SOLID_IMPACT => (1, [0, 0]),
            // products 2 and 3: a field of 3 is a path with no TRAMs, any other value four (the kernel treats 2 and 3 alike)
            _ => {
                let four = |f: u32| if f == 3 { 0 } else { 4 };
                (ge_count, [four(fields[0]), if ge_count == 2 { four(fields[1]) } else { 0 }])
            }
        };
        Ok(Variant { product, ge_count, re_count, trams })
    }

    /// The SSI, MXI and their kin: two raster engines share the screen, so the board needs the engine count told to its pixel
    /// processors and both engines selected for a command to reach both.
    pub const fn two_raster_engines(&self) -> bool {
        self.re_count == 2
    }
}

/// The line the boot stage prints, so a check can tell the board's variants apart: `product 3, 2 geometry engines, 2 raster engines, TRAMs 4+4`.
impl core::fmt::Display for Variant {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "product {}, {} geometry engines, {} raster engines, TRAMs {}+{}", self.product, self.ge_count, self.re_count, self.trams[0], self.trams[1])
    }
}

/// Reads the two words where the host puts them (the display-bus windows sit 0x10000 lower on a GIO board) and decodes them.
pub fn read_variant<B: Io>(b: &mut B, host: Host, lane: Lane, base: u64) -> Result<Variant, VariantError> {
    let l = host.layout();
    let word = |b: &mut B, xio: u32| lane.read32(b, base + l.dcb(xio) as u64);
    let v2 = word(b, BDVERS2_OFFSET);
    let v1 = word(b, BOARD_CONFIG_OFFSET);
    Variant::decode(v2, v1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two words as the board reports them: product in 30:29, GE count in 25:24 of the first; the top byte of the second.
    fn words(product: u32, ge: u32, top: u32) -> (u32, u32) {
        (product << 29 | ge << 24, top << 24)
    }

    fn variant(product: u32, ge: u32, top: u32) -> Variant {
        let (a, b) = words(product, ge, top);
        Variant::decode(a, b).unwrap()
    }

    #[test]
    fn a_two_engine_board_has_two_raster_engines_and_texture_on_each_path() {
        let v = variant(3, 2, 0x00);
        assert_eq!(v, Variant { product: 3, ge_count: 2, re_count: 2, trams: [4, 4] });
        assert!(v.two_raster_engines());
        // an ESSI-class board reads field 3 on both paths: two engines, no texture
        assert_eq!(variant(3, 2, 0x0f).trams, [0, 0]);
    }

    #[test]
    fn a_one_engine_textured_board_has_one_path() {
        let v = variant(2, 1, 0x00);
        assert_eq!((v.re_count, v.trams), (1, [4, 0]));
        assert!(!v.two_raster_engines());
        assert_eq!(variant(2, 1, 0x03).trams, [0, 0]);
    }

    #[test]
    fn a_solid_board_has_one_engine_and_no_texture_whatever_its_engine_count() {
        assert_eq!(variant(1, 2, 0x70), Variant { product: 1, ge_count: 2, re_count: 1, trams: [0, 0] });
    }

    #[test]
    fn the_indigo2_board_gets_its_engines_and_texture_from_the_second_word() {
        // path 0 has 1 << 2 TRAMs, path 1 has 1 << 1
        assert_eq!(variant(0, 1, 0x06).trams, [4, 2]);
        assert_eq!(variant(0, 1, 0x06).re_count, 2);
        for rb in [3, 7] {
            let v = variant(0, 1, rb << 4 | 0x02);
            assert_eq!((v.re_count, v.trams), (1, [4, 0]), "rb revision {rb}");
        }
    }

    #[test]
    fn the_stage_line_tells_the_ssi_from_the_mxi() {
        // the words QEMU's sgi-mgras answers: SSI 0x46 and 0x0f, MXI 0x66 and 0x00
        let ssi = Variant::decode(0x46 << 24, 0x0f << 24).unwrap();
        let mxi = Variant::decode(0x66 << 24, 0x00).unwrap();
        assert_eq!(std::format!("{ssi}"), "product 2, 2 geometry engines, 2 raster engines, TRAMs 0+0");
        assert_eq!(std::format!("{mxi}"), "product 3, 2 geometry engines, 2 raster engines, TRAMs 4+4");
    }

    #[test]
    fn three_geometry_engines_are_refused() {
        let (a, b) = words(3, 3, 0);
        assert_eq!(Variant::decode(a, b), Err(VariantError::GeCount));
    }

    #[test]
    fn the_words_are_read_where_the_host_puts_them() {
        use mmio::rec::Recorder;
        let (a, b) = words(3, 2, 0);
        for (host, v2, v1) in [(Host::Xio, 0x7_2488, 0x7_2408), (Host::Gio, 0x6_2488, 0x6_2408)] {
            let mut r = Recorder::new();
            r.regs.insert(v2, a as u64);
            r.regs.insert(v1, b as u64);
            assert_eq!(read_variant(&mut r, host, Lane::Through, 0).unwrap().re_count, 2, "{host:?}");
            assert_eq!(r.io_reads(), [(v2, 4), (v1, 4)]);
            assert!(r.io_writes().is_empty());
        }
    }
}
