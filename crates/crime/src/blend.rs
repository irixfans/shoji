//! `Blend.func` (`+0x21a8`) from OpenGL's blend state, the way the shipped library's blend routine maps it (crime
//! `devices/re/pixel-arithmetic.md`, "Blending"). The map is a software expectation read from the library; the engine's own
//! multiply, rounding and clamp are unknown there, so this crate only chooses the word and never computes a blended pixel.
use crime_defs::re::blend_func as bf;

/// GL's blend equations and factors, as the enumerants an application passes.
pub mod gl {
    pub const ZERO: u32 = 0;
    pub const ONE: u32 = 1;
    pub const SRC_COLOR: u32 = 0x0300;
    pub const ONE_MINUS_SRC_COLOR: u32 = 0x0301;
    pub const SRC_ALPHA: u32 = 0x0302;
    pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
    pub const DST_ALPHA: u32 = 0x0304;
    pub const ONE_MINUS_DST_ALPHA: u32 = 0x0305;
    pub const DST_COLOR: u32 = 0x0306;
    pub const ONE_MINUS_DST_COLOR: u32 = 0x0307;
    pub const SRC_ALPHA_SATURATE: u32 = 0x0308;
    pub const CONSTANT_COLOR: u32 = 0x8001;
    pub const ONE_MINUS_CONSTANT_COLOR: u32 = 0x8002;
    pub const CONSTANT_ALPHA: u32 = 0x8003;
    pub const ONE_MINUS_CONSTANT_ALPHA: u32 = 0x8004;
    pub const FUNC_ADD: u32 = 0x8006;
    pub const MIN: u32 = 0x8007;
    pub const MAX: u32 = 0x8008;
    pub const FUNC_SUBTRACT: u32 = 0x800a;
    pub const FUNC_REVERSE_SUBTRACT: u32 = 0x800b;
}

/// The equation's code (Blend.func bits 11:8), or None for an enumerant the engine has no equation for (the index logic-op
/// equation writes nothing in the library, so it is not one either).
pub const fn equation(e: u32) -> Option<u32> {
    Some(match e {
        gl::FUNC_ADD => bf::op::ADD,
        gl::MIN => bf::op::MIN,
        gl::MAX => bf::op::MAX,
        gl::FUNC_SUBTRACT => bf::op::SUBTRACT,
        gl::FUNC_REVERSE_SUBTRACT => bf::op::REVERSE_SUBTRACT,
        _ => return None,
    })
}

/// The source factor's code (bits 7:4) in the order of the library's table: the colour and alpha factors 0 to 7, the constant
/// ones 8 to 11 and SRC_ALPHA_SATURATE 12. SRC_COLOR and ONE_MINUS_SRC_COLOR are not source factors.
pub const fn source(f: u32) -> Option<u32> {
    Some(match f {
        gl::ZERO => bf::src::ZERO,
        gl::ONE => bf::src::ONE,
        gl::DST_COLOR => bf::src::DST_COLOR,
        gl::ONE_MINUS_DST_COLOR => bf::src::ONE_MINUS_DST_COLOR,
        gl::SRC_ALPHA => bf::src::SRC_ALPHA,
        gl::ONE_MINUS_SRC_ALPHA => bf::src::ONE_MINUS_SRC_ALPHA,
        gl::DST_ALPHA => bf::src::DST_ALPHA,
        gl::ONE_MINUS_DST_ALPHA => bf::src::ONE_MINUS_DST_ALPHA,
        gl::CONSTANT_COLOR => bf::src::CONSTANT_COLOR,
        gl::ONE_MINUS_CONSTANT_COLOR => bf::src::ONE_MINUS_CONSTANT_COLOR,
        gl::CONSTANT_ALPHA => bf::src::CONSTANT_ALPHA,
        gl::ONE_MINUS_CONSTANT_ALPHA => bf::src::ONE_MINUS_CONSTANT_ALPHA,
        gl::SRC_ALPHA_SATURATE => bf::src::SRC_ALPHA_SATURATE,
        _ => return None,
    })
}

/// The destination factor's code (bits 3:0): the same numbering, with SRC_COLOR and ONE_MINUS_SRC_COLOR at 2 and 3, and no
/// saturate. DST_COLOR, ONE_MINUS_DST_COLOR and SRC_ALPHA_SATURATE are not destination factors.
pub const fn destination(f: u32) -> Option<u32> {
    Some(match f {
        gl::ZERO => bf::src::ZERO,
        gl::ONE => bf::src::ONE,
        gl::SRC_COLOR => 2,
        gl::ONE_MINUS_SRC_COLOR => 3,
        gl::SRC_ALPHA => bf::src::SRC_ALPHA,
        gl::ONE_MINUS_SRC_ALPHA => bf::src::ONE_MINUS_SRC_ALPHA,
        gl::DST_ALPHA => bf::src::DST_ALPHA,
        gl::ONE_MINUS_DST_ALPHA => bf::src::ONE_MINUS_DST_ALPHA,
        gl::CONSTANT_COLOR => bf::src::CONSTANT_COLOR,
        gl::ONE_MINUS_CONSTANT_COLOR => bf::src::ONE_MINUS_CONSTANT_COLOR,
        gl::CONSTANT_ALPHA => bf::src::CONSTANT_ALPHA,
        gl::ONE_MINUS_CONSTANT_ALPHA => bf::src::ONE_MINUS_CONSTANT_ALPHA,
        _ => return None,
    })
}

/// A drawable without destination alpha, as the library rewrites a factor that would read it: DST_ALPHA reads as ONE, and
/// ONE_MINUS_DST_ALPHA as ZERO, on either side; SRC_ALPHA_SATURATE (`min(As, 1 - Ad)`) is ZERO as a source and stays invalid
/// as a destination.
const fn without_dest_alpha(f: u32, is_source: bool) -> u32 {
    match f {
        gl::DST_ALPHA => gl::ONE,
        gl::ONE_MINUS_DST_ALPHA => gl::ZERO,
        gl::SRC_ALPHA_SATURATE if is_source => gl::ZERO,
        _ => f,
    }
}

/// Whether a factor is one of the constant-colour ones, which need `Blend.color` (`+0x21a0`) loaded.
pub const fn is_constant(f: u32) -> bool {
    matches!(f, gl::CONSTANT_COLOR | gl::ONE_MINUS_CONSTANT_COLOR | gl::CONSTANT_ALPHA | gl::ONE_MINUS_CONSTANT_ALPHA)
}

/// `Blend.func` for `equation` with source factor `src` and destination factor `dst`, all GL enumerants. `dest_alpha` is
/// whether the drawable has alpha bits. Bits 31:12 are written zero (the engine ignores them, inferred). None for a
/// combination the library maps to nothing (an invalid enumerant for its side): its result is undefined there, so the caller
/// keeps the draw off the engine rather than send a word. MIN and MAX ignore the factors, which are still checked.
pub const fn func_word(equation_gl: u32, src: u32, dst: u32, dest_alpha: bool) -> Option<u32> {
    let (src, dst) = if dest_alpha { (src, dst) } else { (without_dest_alpha(src, true), without_dest_alpha(dst, false)) };
    let (Some(op), Some(s), Some(d)) = (equation(equation_gl), source(src), destination(dst)) else { return None };
    Some(bf::op::set(bf::src::set(bf::dst::set(0, d), s), op))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gl::*;

    #[test]
    fn the_equations_are_codes_zero_to_four() {
        let eqs = [FUNC_ADD, MIN, MAX, FUNC_SUBTRACT, FUNC_REVERSE_SUBTRACT];
        for (code, e) in eqs.into_iter().enumerate() {
            assert_eq!(equation(e), Some(code as u32));
            assert_eq!(func_word(e, ONE, ZERO, true), Some((code as u32) << 8 | 1 << 4));
        }
        assert_eq!(equation(0x0bf1), None, "the index logic-op equation has no code");
    }

    #[test]
    fn source_factors_follow_the_libraries_table() {
        let f = [ZERO, ONE, DST_COLOR, ONE_MINUS_DST_COLOR, SRC_ALPHA, ONE_MINUS_SRC_ALPHA, DST_ALPHA, ONE_MINUS_DST_ALPHA];
        for (code, e) in f.into_iter().enumerate() {
            assert_eq!(source(e), Some(code as u32), "{e:#x}");
        }
        let c = [CONSTANT_COLOR, ONE_MINUS_CONSTANT_COLOR, CONSTANT_ALPHA, ONE_MINUS_CONSTANT_ALPHA];
        for (k, e) in c.into_iter().enumerate() {
            assert_eq!((source(e), destination(e)), (Some(8 + k as u32), Some(8 + k as u32)));
            assert!(is_constant(e));
        }
        assert_eq!(source(SRC_ALPHA_SATURATE), Some(12));
    }

    #[test]
    fn destination_factors_put_the_source_colour_where_the_source_table_has_the_destination_colour() {
        assert_eq!((destination(SRC_COLOR), destination(ONE_MINUS_SRC_COLOR)), (Some(2), Some(3)));
        assert_eq!((destination(SRC_ALPHA), destination(ONE_MINUS_DST_ALPHA)), (Some(4), Some(7)));
    }

    #[test]
    fn a_factor_valid_on_the_other_side_only_has_no_word() {
        for bad in [SRC_COLOR, ONE_MINUS_SRC_COLOR] {
            assert_eq!(func_word(FUNC_ADD, bad, ZERO, true), None, "{bad:#x} as source");
        }
        for bad in [DST_COLOR, ONE_MINUS_DST_COLOR, SRC_ALPHA_SATURATE] {
            assert_eq!(func_word(FUNC_ADD, ONE, bad, true), None, "{bad:#x} as destination");
        }
        assert_eq!(func_word(FUNC_ADD, 0x1234, ZERO, true), None);
        assert_eq!(func_word(0x1234, ONE, ZERO, true), None);
    }

    #[test]
    fn the_usual_alpha_blend_is_equation_add_with_factors_four_and_five() {
        assert_eq!(func_word(FUNC_ADD, SRC_ALPHA, ONE_MINUS_SRC_ALPHA, true), Some(0x45));
    }

    #[test]
    fn without_destination_alpha_dst_alpha_reads_as_one_and_its_complement_and_saturate_as_zero() {
        assert_eq!(func_word(FUNC_ADD, DST_ALPHA, ONE_MINUS_DST_ALPHA, false), Some(0x10));
        assert_eq!(func_word(FUNC_ADD, SRC_ALPHA_SATURATE, DST_ALPHA, false), Some(0x01));
        assert_eq!(func_word(FUNC_ADD, ONE, SRC_ALPHA_SATURATE, false), None, "saturate is no destination factor");
        // with alpha the codes go through
        assert_eq!(func_word(FUNC_ADD, DST_ALPHA, ONE_MINUS_DST_ALPHA, true), Some(0x67));
        assert_eq!(func_word(FUNC_ADD, SRC_ALPHA_SATURATE, ONE, true), Some(0xc1));
        // factors that do not read destination alpha are untouched
        assert_eq!(func_word(FUNC_ADD, SRC_ALPHA, ONE_MINUS_SRC_ALPHA, false), Some(0x45));
    }
}
