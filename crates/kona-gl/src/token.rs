//! The token words an ICD's sender writes for the calls the back end uses. Each encoder says what the library's sender checks: where
//! it sends the error token (0xe4) for a value, the encoder returns `false` and writes nothing, and the caller refuses the state.
//! Doubles go high word first, matrices as sixteen floats in memory order.
//!
//! Sources: kona `software/opengl/libglcore-functions.md` and `libglcore-driver-functions.md`, one reading per sender (the immediate-mode
//! senders named in each function's note); token numbers from `kona-defs`.
use alloc::vec::Vec;
use kona_defs::token as t;

/// Where the words go.
pub trait Emit {
    fn word(&mut self, w: u32);
}

impl Emit for Vec<u32> {
    fn word(&mut self, w: u32) {
        self.push(w);
    }
}

fn put<E: Emit + ?Sized>(e: &mut E, token: u32, payload: &[u32]) {
    e.word(token);
    for w in payload {
        e.word(*w);
    }
}

fn floats<E: Emit + ?Sized>(e: &mut E, token: u32, head: &[u32], v: &[f32]) {
    e.word(token);
    for w in head {
        e.word(*w);
    }
    for f in v {
        e.word(f.to_bits());
    }
}

fn double<E: Emit + ?Sized>(e: &mut E, v: f64) {
    let b = v.to_bits();
    e.word((b >> 32) as u32);
    e.word(b as u32);
}

/// `GL_POINTS` to `GL_POLYGON` as `glBegin` takes them; anything else is the library's invalid-enumerant.
pub fn begin<E: Emit + ?Sized>(e: &mut E, mode: u32) -> bool {
    if mode >= 10 {
        return false;
    }
    put(e, t::BEGIN_PRIMITIVE_057 + mode, &[0]);
    true
}

pub fn end<E: Emit + ?Sized>(e: &mut E) {
    put(e, t::END_OPEN_PRIMITIVE, &[0]);
}

pub fn color4f<E: Emit + ?Sized>(e: &mut E, c: [f32; 4]) {
    floats(e, t::SET_CURRENT_COLOUR_06B, &[], &c);
}

pub fn normal3f<E: Emit + ?Sized>(e: &mut E, n: [f32; 3]) {
    floats(e, t::SET_CURRENT_NORMAL_078, &[], &n);
}

pub fn vertex4f<E: Emit + ?Sized>(e: &mut E, v: [f32; 4]) {
    floats(e, t::SUBMIT_VERTEX_094, &[], &v);
}

pub fn vertex3f<E: Emit + ?Sized>(e: &mut E, v: [f32; 3]) {
    floats(e, t::SUBMIT_VERTEX_090, &[], &v);
}

/// Modelview, projection, texture and colour only.
pub fn matrix_mode<E: Emit + ?Sized>(e: &mut E, mode: u32) -> bool {
    if !matches!(mode, 0x1700..=0x1702 | 0x1800) {
        return false;
    }
    put(e, t::SELECT_CURRENT_MATRIX_STACK, &[mode]);
    true
}

pub fn load_identity<E: Emit + ?Sized>(e: &mut E) {
    put(e, t::LOAD_IDENTITY_MATRIX, &[0]);
}

pub fn load_matrix<E: Emit + ?Sized>(e: &mut E, m: &[f32; 16]) {
    floats(e, t::LOAD_MATRIX, &[], m);
}

/// A negative width or height is the library's invalid-value.
pub fn viewport<E: Emit + ?Sized>(e: &mut E, v: [i32; 4]) -> bool {
    if v[2] < 0 || v[3] < 0 {
        return false;
    }
    put(e, t::SET_VIEWPORT, &v.map(|x| x as u32));
    true
}

pub fn scissor<E: Emit + ?Sized>(e: &mut E, v: [i32; 4]) -> bool {
    if v[2] < 0 || v[3] < 0 {
        return false;
    }
    put(e, t::SET_SCISSOR_BOX, &v.map(|x| x as u32));
    true
}

/// The capability goes out as the GL enumerant, for every one the back end enables.
pub fn enable<E: Emit + ?Sized>(e: &mut E, cap: u32, on: bool) {
    put(e, if on { t::ENABLE_CAPABILITY } else { t::DISABLE_CAPABILITY }, &[cap]);
}

/// `GL_NEVER` to `GL_ALWAYS`.
pub fn depth_func<E: Emit + ?Sized>(e: &mut E, f: u32) -> bool {
    if !(0x200..=0x207).contains(&f) {
        return false;
    }
    put(e, t::SET_DEPTH_TEST, &[f]);
    true
}

pub fn depth_mask<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, t::SET_DEPTH_WRITE_MASK_TOKEN, &[on as u32]);
}

pub fn color_mask<E: Emit + ?Sized>(e: &mut E, m: [bool; 4]) {
    put(e, t::SET_COLOUR_WRITE_MASK_TOKEN, &m.map(|b| b as u32));
}

/// Front, back and front-and-back.
pub fn cull_face<E: Emit + ?Sized>(e: &mut E, mode: u32) -> bool {
    if !matches!(mode, 0x404 | 0x405 | 0x408) {
        return false;
    }
    put(e, t::SET_FACE_CULLING, &[mode]);
    true
}

/// `GL_CW` and `GL_CCW`.
pub fn front_face<E: Emit + ?Sized>(e: &mut E, mode: u32) -> bool {
    if !matches!(mode, 0x900 | 0x901) {
        return false;
    }
    put(e, t::SET_FRONT_FACE_WINDING, &[mode]);
    true
}

/// Whether the sender accepts the pair: source 0, 1, 0x302 to 0x308 or 0x8001 to 0x8004, destination 0, 1, 0x300 to 0x305 or 0x8001 to 0x8004.
pub fn blend_ok(src: u32, dst: u32) -> bool {
    matches!(src, 0 | 1 | 0x302..=0x308 | 0x8001..=0x8004) && matches!(dst, 0 | 1 | 0x300..=0x305 | 0x8001..=0x8004)
}

pub fn blend_func<E: Emit + ?Sized>(e: &mut E, src: u32, dst: u32) -> bool {
    if !blend_ok(src, dst) {
        return false;
    }
    put(e, t::SET_BLEND_FACTORS, &[src, dst]);
    true
}

/// The mode word goes out unchecked.
pub fn shade_model<E: Emit + ?Sized>(e: &mut E, mode: u32) {
    put(e, t::SET_FLAT_SMOOTH_SHADING, &[mode]);
}

/// The buffer mask goes out unchanged.
pub fn clear<E: Emit + ?Sized>(e: &mut E, mask: u32) {
    put(e, t::CLEAR_SELECTED_BUFFERS, &[mask]);
}

/// Each component is clamped to 0.0 up to 1.0 before it is stored, and a NaN goes through (inferred: the ceiling is the float the library
/// sets at context creation, which the readings only ever set to 1.0).
pub fn clear_color<E: Emit + ?Sized>(e: &mut E, c: [f32; 4]) {
    let clamp = |v: f32| if v < 0.0 { 0.0 } else if v > 1.0 { 1.0 } else { v };
    floats(e, t::SET_COLOUR_CLEAR_VALUE, &[], &c.map(clamp));
}

pub fn clear_depth<E: Emit + ?Sized>(e: &mut E, d: f64) {
    e.word(t::SET_DEPTH_CLEAR_VALUE);
    double(e, d);
}

pub fn depth_range<E: Emit + ?Sized>(e: &mut E, near: f64, far: f64) {
    e.word(t::SET_DEPTH_RANGE);
    double(e, near);
    double(e, far);
}

/// A four-component light parameter: `light` is the enumerant (`GL_LIGHT0` and up).
pub fn light4<E: Emit + ?Sized>(e: &mut E, light: u32, pname: u32, v: [f32; 4]) {
    floats(e, t::SET_LIGHT_PARAMETER, &[light, pname], &v);
}

/// A one-value light parameter: the value, then three zero words.
pub fn light1<E: Emit + ?Sized>(e: &mut E, light: u32, pname: u32, v: f32) {
    floats(e, t::SET_LIGHT_PARAMETER, &[light, pname], &[v, 0.0, 0.0, 0.0]);
}

pub fn material4<E: Emit + ?Sized>(e: &mut E, face: u32, pname: u32, v: [f32; 4]) {
    floats(e, t::SET_MATERIAL_PARAMETER, &[face, pname], &v);
}

pub fn shininess<E: Emit + ?Sized>(e: &mut E, face: u32, v: f32) {
    material4(e, face, 0x1601, [v, 0.0, 0.0, 0.0]);
}

/// `GL_LIGHT_MODEL_AMBIENT` with its four floats.
pub fn light_model_ambient<E: Emit + ?Sized>(e: &mut E, v: [f32; 4]) {
    floats(e, t::SET_LIGHTING_MODEL_PARAMETER, &[0xb53], &v);
}

/// Face and mode, unchecked.
pub fn color_material<E: Emit + ?Sized>(e: &mut E, face: u32, mode: u32) {
    put(e, t::SET_COLOUR_MATERIAL_TRACKING, &[face, mode]);
}

pub fn flush<E: Emit + ?Sized>(e: &mut E) {
    put(e, t::FLUSH_VERTEX_PIPELINE, &[0]);
}

/// `glFinish`: token and the word 1. The library then waits for the pipe's reply word; whoever sends this must do that.
pub fn finish<E: Emit + ?Sized>(e: &mut E) {
    put(e, t::FINISH, &[1]);
}

/// The buffer configuration token and its ten payload words, which the caller supplies.
pub fn buffer_config<E: Emit + ?Sized>(e: &mut E, words: &[u32; 10]) {
    put(e, t::CONFIGURE_FRAME_BUFFER_LAYOUT, words);
}

/// The pack token, one payload word of 0, which IRIX's sender writes straight after the buffer configuration (`HP_PACK`, token 2).
pub fn pack<E: Emit + ?Sized>(e: &mut E) {
    put(e, t::FLUSH_REBUILD_HARDWARE_TOKEN_MAP_PACKED, &[0]);
}

/// `glTexGeni`: the mode word goes out as the integer the caller gave, then six zeros (token 0x14, nine words).
pub fn texgen_mode<E: Emit + ?Sized>(e: &mut E, coord: u32, mode: i32) {
    put(e, t::TEXTURE_COORDINATE_GENERATION_014, &[coord, MODE_NAME, mode as u32, 0, 0, 0, 0, 0, 0]);
}

/// The texgen parameter that carries a mode.
const MODE_NAME: u32 = 0x2500;

/// `glTexGeniv`: the mode name takes its first integer unchanged; the plane names send their integers through an exact int-to-float
/// conversion with no scaling, four of them for `GL_OBJECT_PLANE`, `GL_EYE_PLANE` and the two point forms, seven for the two line forms,
/// zero-padded to seven words. False (nothing written) for another name or a short vector. Established for the mode word and
/// the four-integer forms by the library's readings; the seven-integer forms are inferred from the sibling code.
pub fn texgen_iv<E: Emit + ?Sized>(e: &mut E, coord: u32, name: u32, v: &[i32]) -> bool {
    let n = match name {
        MODE_NAME => {
            let Some(&m) = v.first() else { return false };
            texgen_mode(e, coord, m);
            return true;
        }
        0x2501 | 0x2502 | 0x81f4 | 0x81f5 => 4,
        0x81f6 | 0x81f7 => 7,
        _ => return false,
    };
    if v.len() < n {
        return false;
    }
    e.word(t::TEXTURE_COORDINATE_GENERATION_014);
    e.word(coord);
    e.word(name);
    for i in 0..7 {
        e.word(if i < n { (v[i] as f32).to_bits() } else { 0 });
    }
    true
}

/// `glColorTableParameteriv`: the four integers go through an exact int-to-float conversion with no scaling or normalisation, in the
/// words the float form uses (token 0xeb; established from the sender's reading).
pub fn color_table_parameter_iv<E: Emit + ?Sized>(e: &mut E, target: u32, pname: u32, v: [i32; 4]) {
    floats(e, t::SET_COLOUR_TABLE_PARAMETERS, &[target, pname], &v.map(|i| i as f32));
}
