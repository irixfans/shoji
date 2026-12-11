//! The OpenGL 1.1 enumerants the implementation uses, by their published values.
#![allow(dead_code)]

pub const POINTS: u32 = 0;
pub const LINES: u32 = 1;
pub const LINE_LOOP: u32 = 2;
pub const LINE_STRIP: u32 = 3;
pub const TRIANGLES: u32 = 4;
pub const TRIANGLE_STRIP: u32 = 5;
pub const TRIANGLE_FAN: u32 = 6;
pub const QUADS: u32 = 7;
pub const QUAD_STRIP: u32 = 8;
pub const POLYGON: u32 = 9;

pub const NEVER: u32 = 0x200;
pub const LESS: u32 = 0x201;
pub const EQUAL: u32 = 0x202;
pub const LEQUAL: u32 = 0x203;
pub const GREATER: u32 = 0x204;
pub const NOTEQUAL: u32 = 0x205;
pub const GEQUAL: u32 = 0x206;
pub const ALWAYS: u32 = 0x207;

pub const ZERO: u32 = 0;
pub const ONE: u32 = 1;
pub const SRC_COLOR: u32 = 0x300;
pub const ONE_MINUS_SRC_COLOR: u32 = 0x301;
pub const SRC_ALPHA: u32 = 0x302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x303;
pub const DST_ALPHA: u32 = 0x304;
pub const ONE_MINUS_DST_ALPHA: u32 = 0x305;
pub const DST_COLOR: u32 = 0x306;
pub const ONE_MINUS_DST_COLOR: u32 = 0x307;

pub const FRONT: u32 = 0x404;
pub const BACK: u32 = 0x405;
pub const FRONT_AND_BACK: u32 = 0x408;
pub const CW: u32 = 0x900;
pub const CCW: u32 = 0x901;

pub const INVALID_ENUM: u32 = 0x500;
pub const INVALID_VALUE: u32 = 0x501;
pub const INVALID_OPERATION: u32 = 0x502;
pub const STACK_OVERFLOW: u32 = 0x503;
pub const STACK_UNDERFLOW: u32 = 0x504;
pub const OUT_OF_MEMORY: u32 = 0x505;

pub const MODELVIEW: u32 = 0x1700;
pub const PROJECTION: u32 = 0x1701;
pub const TEXTURE: u32 = 0x1702;

pub const FLAT: u32 = 0x1D00;
pub const SMOOTH: u32 = 0x1D01;

pub const EMISSION: u32 = 0x1600;
pub const SHININESS: u32 = 0x1601;
pub const AMBIENT_AND_DIFFUSE: u32 = 0x1602;
pub const AMBIENT: u32 = 0x1200;
pub const DIFFUSE: u32 = 0x1201;
pub const SPECULAR: u32 = 0x1202;
pub const POSITION: u32 = 0x1203;
pub const CONSTANT_ATTENUATION: u32 = 0x1207;
pub const LINEAR_ATTENUATION: u32 = 0x1208;
pub const QUADRATIC_ATTENUATION: u32 = 0x1209;
pub const LIGHT_MODEL_AMBIENT: u32 = 0x0B53;
pub const LIGHT0: u32 = 0x4000;

pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const DEPTH_BUFFER_BIT: u32 = 0x100;

pub const CULL_FACE: u32 = 0x0B44;
pub const LIGHTING: u32 = 0x0B50;
pub const COLOR_MATERIAL: u32 = 0x0B57;
pub const NORMALIZE: u32 = 0x0BA1;
pub const DEPTH_TEST: u32 = 0x0B71;
pub const SCISSOR_TEST: u32 = 0x0C11;
pub const BLEND: u32 = 0x0BE2;
pub const TEXTURE_2D: u32 = 0x0DE1;

pub const VIEWPORT: u32 = 0x0BA2;
pub const MODELVIEW_MATRIX: u32 = 0x0BA6;
pub const PROJECTION_MATRIX: u32 = 0x0BA7;
pub const MAX_TEXTURE_SIZE: u32 = 0x0D33;
pub const MAX_MODELVIEW_STACK_DEPTH: u32 = 0x0D36;
pub const MAX_PROJECTION_STACK_DEPTH: u32 = 0x0D38;
pub const MAX_LIGHTS: u32 = 0x0D31;
pub const RED_BITS: u32 = 0x0D52;
pub const GREEN_BITS: u32 = 0x0D53;
pub const BLUE_BITS: u32 = 0x0D54;
pub const ALPHA_BITS: u32 = 0x0D55;
pub const DEPTH_BITS: u32 = 0x0D56;
pub const MATRIX_MODE: u32 = 0x0BA0;
pub const DOUBLEBUFFER: u32 = 0x0C32;

pub const VENDOR: u32 = 0x1F00;
pub const RENDERER: u32 = 0x1F01;
pub const VERSION: u32 = 0x1F02;
pub const EXTENSIONS: u32 = 0x1F03;

pub const BYTE: u32 = 0x1400;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const SHORT: u32 = 0x1402;
pub const UNSIGNED_SHORT: u32 = 0x1403;
pub const INT: u32 = 0x1404;
pub const UNSIGNED_INT: u32 = 0x1405;
pub const FLOAT: u32 = 0x1406;

pub const ALPHA: u32 = 0x1906;
pub const RGB: u32 = 0x1907;
pub const RGBA: u32 = 0x1908;
pub const LUMINANCE: u32 = 0x1909;
pub const LUMINANCE_ALPHA: u32 = 0x190A;

pub const TEXTURE_ENV: u32 = 0x2300;
pub const TEXTURE_ENV_MODE: u32 = 0x2200;
pub const TEXTURE_ENV_COLOR: u32 = 0x2201;
pub const MODULATE: u32 = 0x2100;
pub const DECAL: u32 = 0x2101;
pub const REPLACE: u32 = 0x1E01;
pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const TEXTURE_WRAP_S: u32 = 0x2802;
pub const TEXTURE_WRAP_T: u32 = 0x2803;
pub const NEAREST: u32 = 0x2600;
pub const LINEAR: u32 = 0x2601;
pub const REPEAT: u32 = 0x2901;
pub const CLAMP: u32 = 0x2900;

pub const PACK_ALIGNMENT: u32 = 0x0D05;
pub const UNPACK_ALIGNMENT: u32 = 0x0CF5;

pub const VERTEX_ARRAY: u32 = 0x8074;
pub const NORMAL_ARRAY: u32 = 0x8075;
pub const COLOR_ARRAY: u32 = 0x8076;
pub const TEXTURE_COORD_ARRAY: u32 = 0x8078;
pub const DOUBLE: u32 = 0x140A;
