//! The IMPACT GL command stream: the words the IRIX OpenGL client stores to the board's command port, from gr4
//! `software/opengl/gl-commands.md` and `icd-sequences.md` (software expectations, not board measurements). A header is a class, an opcode and
//! a payload byte count (bit 31 clear), or an inline block's byte count and offset (bit 31 set). Left out: what the pages do not give (see the README).
use mgras_defs::hq3::{
    CFIFO_CMD_CLEAR_COLOUR, CFIFO_CMD_CLEAR_DEPTH, CFIFO_CMD_CONTEXT_CONFIG, CFIFO_CMD_CONTEXT_OPEN, CFIFO_CMD_FLUSH, CFIFO_CMD_GE_TABLE_LOAD,
    CFIFO_CMD_INIT_FORMAT_VALUES, CFIFO_CMD_INIT_RGB_CONTEXT, CFIFO_CMD_SCHEDULE_SWAP, CFIFO_CMD_SCISSOR, CFIFO_CMD_SCISSOR_TEST_ENABLE, CFIFO_CMD_VIEWPORT, TOKEN_SECOND_TEXMODE, TOKEN_TEX_BASE_WRITE,
};

/// Where a stream's words go.
pub trait Emit {
    fn word(&mut self, w: u32);
}

impl Emit for &mut [u32] {
    /// Fills the slice from the front; a write past the end is a bug in the caller's sizing and panics.
    fn word(&mut self, w: u32) {
        let (head, rest) = core::mem::take(self).split_first_mut().expect("stream buffer full");
        *head = w;
        *self = rest;
    }
}

/// A general header: `opcode` with `words` payload words, class zero.
pub const fn header(opcode: u32, words: u32) -> u32 {
    opcode << 8 | words * 4
}

/// An inline block header: `bytes` of payload starting `offset` (0 to 3) bytes into its first word.
pub const fn inline_header(bytes: u32, offset: u32) -> u32 {
    0x8000_0000 | (offset & 3) << 22 | (bytes & 0xf_ffff)
}

/// The words of the command a header starts, itself included. The general form takes its payload bytes rounded up to words, the inline
/// form its offset plus its bytes rounded up.
pub const fn frame_len(first: u32) -> usize {
    if first & 0x8000_0000 != 0 {
        let (bytes, offset) = (first & 0xf_ffff, (first >> 22) & 3);
        1 + ((offset + bytes + 3) / 4) as usize
    } else {
        1 + ((first & 0xff) as usize + 3) / 4
    }
}

/// A stream that stops inside a command, found by [`check`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Truncated {
    /// Index of the word that starts the command.
    pub at: usize,
}

/// Walks the stream by its own framing and refuses one that ends mid-command, which the board would take the next words as the rest of.
pub fn check(words: &[u32]) -> Result<(), Truncated> {
    let mut at = 0;
    while at < words.len() {
        let n = frame_len(words[at]);
        if n > words.len() - at {
            return Err(Truncated { at });
        }
        at += n;
    }
    Ok(())
}

// ---- opcodes the pinned definitions do not name (gl-commands.md "Commands")

const MATRIX_MODE: u32 = 0x2a;
const LOAD_MATRIX: u32 = 0x2b;
const LOAD_IDENTITY: u32 = 0x2c;
const SHADE_MODEL: u32 = 0x47;
const DEPTH_FUNC: u32 = 0x43;
const DEPTH_MASK: u32 = 0x3c;
const DEPTH_RANGE: u32 = 0x48;
const CULL_FACE: u32 = 0x74;
const FRONT_FACE: u32 = 0x56;
const CULL_ON: u32 = 0x72;
const CULL_OFF: u32 = 0x73;
const POINT_SIZE: u32 = 0x4d;
const LIGHTING_ON: u32 = 0x0d;
const LIGHTING_OFF: u32 = 0x0e;
const LIGHT_ON: u32 = 0x71;
const LIGHT_OFF: u32 = 0xa0;
const NORMALIZE: u32 = 0xa3;
const LIGHT_AMBIENT: u32 = 0x12;
const LIGHT_DIFFUSE: u32 = 0x13;
const LIGHT_SPECULAR: u32 = 0x14;
const LIGHT_POSITION: u32 = 0x4f;
const LIGHT_ATT_CONSTANT: u32 = 0x53;
const LIGHT_ATT_LINEAR: u32 = 0x54;
const LIGHT_ATT_QUADRATIC: u32 = 0x55;
const LIGHT_MODEL_AMBIENT: u32 = 0x57;
const MATERIAL: u32 = 0x11;
const COLOR_MATERIAL_BOTH: u32 = 0xc1;
const COLOR_MATERIAL_ON: u32 = 0xc2;
const COLOR_MATERIAL_OFF: u32 = 0xc3;
const CLEAR_COLOR_VALUE: u32 = 0xba;
const CLEAR_DEPTH_VALUE: u32 = 0xbc;
const DRAW_BUFFER: u32 = 0x49;
const READ_BUFFER: u32 = 0x44;
const VERTEX_2F: u32 = 0x4000_0008;
const VERTEX_3F: u32 = 0x2000_000c;
const VERTEX_4F: u32 = 0x0000_0010;
const COLOR_3F: u32 = 0x2000_020c;
const COLOR_4F: u32 = 0x0000_0210;
const NORMAL_3F: u32 = 0x0000_070c;

/// The enable token of each switch the stream sets: depth test `0x66`, blend `0x65`, scissor `0x6e`, each with 1 or 0.
const ENABLE_DEPTH_TEST: u32 = 0x66;
const ENABLE_BLEND: u32 = 0x65;
/// `glBlendFunc` is `0x3f` with two words, the source and destination factors as the GL enumerants (gl-commands.md, "Context setup and state").
const BLEND_FUNC: u32 = 0x3f;

/// The only visual the stream is built for: 8-bit RGBA, with the format code the client computes for 8-bit components (gl-commands.md
/// "Format words": a component size of 8 gives `0x2200`).
pub const FORMAT_RGBA8: u32 = 0x2200;

fn put<E: Emit + ?Sized>(e: &mut E, opcode: u32, payload: &[u32]) {
    e.word(header(opcode, payload.len() as u32));
    for &w in payload {
        e.word(w);
    }
}

fn floats<E: Emit + ?Sized>(e: &mut E, opcode: u32, lead: &[u32], f: &[f32]) {
    e.word(header(opcode, (lead.len() + f.len()) as u32));
    for &w in lead {
        e.word(w);
    }
    for v in f {
        e.word(v.to_bits());
    }
}

// ---- context

/// The context opener, then the configuration int: the raster-engine count shifted right by one (the kernel's start sends it so; which
/// byte the client shifts is inferred to be the same count).
pub fn context_open<E: Emit + ?Sized>(e: &mut E, engines: u32) {
    put(e, CFIFO_CMD_CONTEXT_OPEN, &[]);
    put(e, CFIFO_CMD_CONTEXT_CONFIG, &[engines >> 1]);
}

/// `glRGBA` setup (`0x900`). Where it sits among the first-context words is inferred from the colour-index setup's place.
pub fn rgba_setup<E: Emit + ?Sized>(e: &mut E) {
    put(e, CFIFO_CMD_INIT_RGB_CONTEXT, &[]);
}

/// The two buffer format codes the client sends at context set-up.
pub fn format_values<E: Emit + ?Sized>(e: &mut E, first: u32, second: u32) {
    put(e, CFIFO_CMD_INIT_FORMAT_VALUES, &[first, second]);
}

/// The draw and read buffer words the 6.5.0 client computes for a double-buffered, non-stereo visual with 8-bit green and no auxiliary buffers
/// (gr4 `questions/README.md`, answer 2: draw back `[4, 1, 0]`, front `[1, 4, 0]`; read back `[2, 0, 0x405]`, front `[0, 2, 0x404]`). The
/// library produced them in a run with no board, so a board's answer is not recorded.
pub fn buffers<E: Emit + ?Sized>(e: &mut E, double_buffered: bool) {
    if double_buffered {
        put(e, DRAW_BUFFER, &[4, 1, 0]);
        put(e, READ_BUFFER, &[2, 0, 0x405]);
    } else {
        put(e, DRAW_BUFFER, &[1, 4, 0]);
        put(e, READ_BUFFER, &[0, 2, 0x404]);
    }
}

/// One geometry-engine table load as the client's `InitTables` sends it: the load command with the size word (data words over four), an
/// inline block of five descriptor words (0, the data bytes, `dest`, 0, the data word count) and the data, then a zero word. What the
/// destination words and the contents are is not known; the caller supplies both.
pub fn table_load<E: Emit + ?Sized>(e: &mut E, dest: u32, data: &[u32]) {
    let n = data.len() as u32;
    put(e, CFIFO_CMD_GE_TABLE_LOAD, &[n / 4]);
    e.word(inline_header((5 + n) * 4, 0));
    for w in [0, n * 4, dest, 0, n] {
        e.word(w);
    }
    for &w in data {
        e.word(w);
    }
    e.word(0);
}

// ---- texture bracketing

/// The second texture-mode word (`0x5f`, one operand): the client sends 0 three times around each texture load, and `0xe0100` or 0 when
/// an enable or disable switches texturing. What the board does with it is inferred to be "a second texture-mode word, cleared during a
/// load" (gr4 `devices/hq3/HQ3.h`, `registers.md`).
pub fn second_texmode<E: Emit + ?Sized>(e: &mut E, word: u32) {
    put(e, TOKEN_SECOND_TEXMODE, &[word]);
}

/// The texture base write (`0xeb`, one operand): the client sends 0 twice before every texture load. Its meaning is unknown.
pub fn texture_base_write<E: Emit + ?Sized>(e: &mut E, word: u32) {
    put(e, TOKEN_TEX_BASE_WRITE, &[word]);
}

// ---- matrices

pub const MODELVIEW: u32 = 0x1700;
pub const PROJECTION: u32 = 0x1701;

pub fn matrix_mode<E: Emit + ?Sized>(e: &mut E, mode: u32) {
    put(e, MATRIX_MODE, &[mode]);
}

pub fn load_matrix<E: Emit + ?Sized>(e: &mut E, m: &[f32; 16]) {
    floats(e, LOAD_MATRIX, &[], m);
}

pub fn load_identity<E: Emit + ?Sized>(e: &mut E) {
    put(e, LOAD_IDENTITY, &[]);
}

// ---- state

pub fn viewport<E: Emit + ?Sized>(e: &mut E, v: [i32; 4]) {
    put(e, CFIFO_CMD_VIEWPORT, &v.map(|x| x as u32));
}

pub fn depth_range<E: Emit + ?Sized>(e: &mut E, near: f32, far: f32) {
    floats(e, DEPTH_RANGE, &[], &[near, far]);
}

/// The box as the client sends it: x, width less one, y, height less one. `None` for an empty box, which the words cannot say.
pub fn scissor<E: Emit + ?Sized>(e: &mut E, b: [i32; 4]) -> Option<()> {
    if b[2] <= 0 || b[3] <= 0 {
        return None;
    }
    put(e, CFIFO_CMD_SCISSOR, &[b[0] as u32, (b[2] - 1) as u32, b[1] as u32, (b[3] - 1) as u32]);
    Some(())
}

pub fn scissor_test<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, CFIFO_CMD_SCISSOR_TEST_ENABLE, &[on as u32]);
}

pub fn depth_test<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, ENABLE_DEPTH_TEST, &[on as u32]);
}

/// `func` is the GL enumerant (`GL_NEVER` to `GL_ALWAYS`); the board's number is the enumerant less `0x200`.
pub fn depth_func<E: Emit + ?Sized>(e: &mut E, func: u32) {
    put(e, DEPTH_FUNC, &[func.wrapping_sub(0x200)]);
}

/// The mask's word is the boolean itself (inferred: the page gives the header only, and the enable tokens and the colour mask take 0 and 1).
pub fn depth_mask<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, DEPTH_MASK, &[on as u32]);
}

/// Blending on or off. With `GL_LOGIC_OP` on the client enables the colour logic op instead; `gl-core` has no logic op, so that case does not arise.
pub fn blend_enable<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, ENABLE_BLEND, &[on as u32]);
}

/// The blend factors, `GL_ZERO` to `GL_SRC_ALPHA_SATURATE`, sent as they are.
pub fn blend_func<E: Emit + ?Sized>(e: &mut E, src: u32, dst: u32) {
    put(e, BLEND_FUNC, &[src, dst]);
}

pub fn shade_model<E: Emit + ?Sized>(e: &mut E, smooth: bool) {
    put(e, SHADE_MODEL, &[if smooth { 0x1d01 } else { 0x1d00 }]);
}

pub fn cull_enable<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, if on { CULL_ON } else { CULL_OFF }, &[]);
}

/// `face` is the GL enumerant (`GL_FRONT`, `GL_BACK`, `GL_FRONT_AND_BACK`), sent as it is.
pub fn cull_face<E: Emit + ?Sized>(e: &mut E, face: u32) {
    put(e, CULL_FACE, &[face]);
}

/// `ccw` selects `GL_CCW` (`0x901`) over `GL_CW` (`0x900`).
pub fn front_face<E: Emit + ?Sized>(e: &mut E, ccw: bool) {
    put(e, FRONT_FACE, &[if ccw { 0x901 } else { 0x900 }]);
}

pub fn point_size<E: Emit + ?Sized>(e: &mut E, size: f32) {
    floats(e, POINT_SIZE, &[], &[size]);
}

pub fn clear_color_value<E: Emit + ?Sized>(e: &mut E, c: [f32; 4]) {
    floats(e, CLEAR_COLOR_VALUE, &[], &c);
}

/// The depth scaled to 24 bits (`d * 16777215`, rounded to nearest: the page says scaled, not how it rounds; 0 and 1 are exact either way).
pub fn clear_depth_value<E: Emit + ?Sized>(e: &mut E, d: f32) {
    put(e, CLEAR_DEPTH_VALUE, &[(d.clamp(0.0, 1.0) as f64 * 16_777_215.0 + 0.5) as u32]);
}

// ---- lighting

pub fn lighting<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, if on { LIGHTING_ON } else { LIGHTING_OFF }, &[]);
}

pub fn normalize<E: Emit + ?Sized>(e: &mut E, on: bool) {
    put(e, NORMALIZE, &[on as u32]);
}

/// `n` is the light number (the enumerant less `GL_LIGHT0`).
pub fn light_enable<E: Emit + ?Sized>(e: &mut E, n: u32, on: bool) {
    put(e, if on { LIGHT_ON } else { LIGHT_OFF }, &[n]);
}

/// Which light colour [`light_color`] sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightColor {
    Ambient,
    Diffuse,
    Specular,
}

pub fn light_color<E: Emit + ?Sized>(e: &mut E, n: u32, which: LightColor, c: [f32; 4]) {
    let op = match which {
        LightColor::Ambient => LIGHT_AMBIENT,
        LightColor::Diffuse => LIGHT_DIFFUSE,
        LightColor::Specular => LIGHT_SPECULAR,
    };
    floats(e, op, &[n], &c);
}

/// The position goes out as the application gave it: the board transforms it by the modelview matrix it holds when the word arrives
/// (inferred from the GL rule; no client code transforms it, gl-commands.md "Light position is not transformed by the client").
pub fn light_position<E: Emit + ?Sized>(e: &mut E, n: u32, p: [f32; 4]) {
    floats(e, LIGHT_POSITION, &[n], &p);
}

/// Constant, linear and quadratic attenuation, one word each.
pub fn light_attenuation<E: Emit + ?Sized>(e: &mut E, n: u32, att: [f32; 3]) {
    for (op, v) in [LIGHT_ATT_CONSTANT, LIGHT_ATT_LINEAR, LIGHT_ATT_QUADRATIC].into_iter().zip(att) {
        floats(e, op, &[n], &[v]);
    }
}

pub fn light_model_ambient<E: Emit + ?Sized>(e: &mut E, c: [f32; 3]) {
    floats(e, LIGHT_MODEL_AMBIENT, &[], &c);
}

/// The material property enumerants of `glMaterial` (`GL_AMBIENT` and the rest), which the stream carries as they are.
pub const MATERIAL_AMBIENT: u32 = 0x1200;
pub const MATERIAL_DIFFUSE: u32 = 0x1201;
pub const MATERIAL_SPECULAR: u32 = 0x1202;
pub const MATERIAL_EMISSION: u32 = 0x1600;
pub const MATERIAL_SHININESS: u32 = 0x1601;
/// `GL_FRONT_AND_BACK`, the face word the stream uses for the one material gl-core keeps.
pub const FACE_BOTH: u32 = 0x408;

/// Four floats of a property; a one-value property (`GL_SHININESS`) sends the value then three zeros, as the client does.
pub fn material<E: Emit + ?Sized>(e: &mut E, face: u32, param: u32, v: [f32; 4]) {
    floats(e, MATERIAL, &[face, param], &v);
}

/// `mode` is the GL enumerant of the property the colour follows; both faces, as gl-core keeps one material.
pub fn color_material<E: Emit + ?Sized>(e: &mut E, on: bool, mode: u32) {
    if on {
        put(e, COLOR_MATERIAL_BOTH, &[mode]);
        put(e, COLOR_MATERIAL_ON, &[]);
    } else {
        put(e, COLOR_MATERIAL_OFF, &[]);
    }
}

// ---- primitives

/// The begin and end tokens of a GL primitive mode (`GL_POINTS` 0 to `GL_POLYGON` 9): `0x1600 + 0x100 * mode` and `0x2000 + 0x100 * mode`.
pub const fn begin_end(mode: u32) -> Option<(u32, u32)> {
    if mode > 9 {
        return None;
    }
    Some((header(0x16 + mode, 0), header(0x20 + mode, 0)))
}

/// A command whose header is a fixed attribute form and whose payload is floats.
fn attribute<E: Emit + ?Sized>(e: &mut E, h: u32, f: &[f32]) {
    e.word(h);
    for v in f {
        e.word(v.to_bits());
    }
}

/// A vertex: the 2-, 3- or 4-float form by what the position needs (`z` of 0 and `w` of 1 are the defaults of the shorter forms).
pub fn vertex<E: Emit + ?Sized>(e: &mut E, p: [f32; 4]) {
    if p[3] != 1.0 {
        attribute(e, VERTEX_4F, &p);
    } else if p[2] != 0.0 {
        attribute(e, VERTEX_3F, &p[..3]);
    } else {
        attribute(e, VERTEX_2F, &p[..2]);
    }
}

/// A colour: the three-float form when alpha is 1 (`glColor3f` sets it to 1), else four.
pub fn color<E: Emit + ?Sized>(e: &mut E, c: [f32; 4]) {
    if c[3] == 1.0 {
        attribute(e, COLOR_3F, &c[..3]);
    } else {
        attribute(e, COLOR_4F, &c);
    }
}

pub fn normal<E: Emit + ?Sized>(e: &mut E, n: [f32; 3]) {
    attribute(e, NORMAL_3F, &n);
}

// ---- clear, flush, swap

pub fn clear_color<E: Emit + ?Sized>(e: &mut E) {
    put(e, CFIFO_CMD_CLEAR_COLOUR, &[]);
}

pub fn clear_depth<E: Emit + ?Sized>(e: &mut E) {
    put(e, CFIFO_CMD_CLEAR_DEPTH, &[]);
}

/// `glFlush`. The client also sets flag bit 20 itself afterwards; that is the host side's, not a stream word.
pub fn flush<E: Emit + ?Sized>(e: &mut E) {
    put(e, CFIFO_CMD_FLUSH, &[]);
}

/// The swap token `0x3700` the IRIX kernel sends after a frame's last word (gl-commands.md, icd-sequences.md section 6). The rest of a
/// swap (the buffer-select write at retrace) is not part of the stream and is not done here.
pub fn swap<E: Emit + ?Sized>(e: &mut E) {
    put(e, CFIFO_CMD_SCHEDULE_SWAP, &[]);
}
