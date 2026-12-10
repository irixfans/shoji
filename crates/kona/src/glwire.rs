//! The wire lengths of the GL tokens an ICD sends, and the check a submitted run passes before a word reaches the FIFO: whole commands of
//! tokens this table holds. Privileged tokens (context, memory, DMA, select feedback) are absent, so a run carrying one is refused.
//!
//! Sources: kona `formats/token/command-table.md` sections 2 and 3 (payload words), `software/opengl/gl-command-map.tsv` and the
//! `libglcore*-functions.md` readings. The packed byte and short forms are left out: the map's count is the number of components, not
//! the words the sender stores, and which is right is unknown.

/// `GL_POINTS`'s begin token; `GL_POLYGON`'s is [`BEGIN_LAST`], one more per mode.
pub const BEGIN_FIRST: u32 = 0x57;
pub const BEGIN_LAST: u32 = 0x60;
pub const END: u32 = 0x71;

/// Token and the payload words after it, in token order.
const TABLE: &[(u32, u32)] = &[
    (0x001, 10), // buffer configuration
    (0x002, 1), // pack
    (0x007, 6), // glLightfv
    (0x008, 6), // glLightiv
    (0x009, 5), // glLightModelfv
    (0x00a, 5), // glLightModeliv
    (0x00c, 4), // scissor
    (0x014, 9), // glTexGend, glTexGenf
    (0x01a, 1), // glClear
    (0x01c, 1), // glClearIndex
    (0x01d, 4), // clear colour
    (0x01e, 1), // glClearStencil
    (0x01f, 2), // clear depth
    (0x020, 1), // glStencilMask
    (0x021, 4), // glColorMask
    (0x022, 1), // glDepthMask
    (0x023, 1), // glIndexMask
    (0x024, 1), // enable
    (0x025, 1), // disable
    (0x037, 1), // glReadBuffer
    (0x057, 1), // begin
    (0x058, 1), // begin
    (0x059, 1), // begin
    (0x05a, 1), // begin
    (0x05b, 1), // begin
    (0x05c, 1), // begin
    (0x05d, 1), // begin
    (0x05e, 1), // begin
    (0x05f, 1), // begin
    (0x060, 1), // begin
    (0x062, 6), // glColor3d, glColor3dv
    (0x063, 3), // glColor3f, glColor3fv
    (0x064, 3), // glColor3i, glColor3iv
    (0x067, 3), // glColor3ui, glColor3uiv
    (0x06a, 8), // glColor4d, glColor4dv
    (0x06b, 4), // glColor4f, glColor4fv
    (0x06c, 4), // glColor4i, glColor4iv
    (0x06f, 4), // glColor4ui, glColor4uiv
    (0x071, 1), // glEnd
    (0x072, 2), // glIndexd, glIndexdv
    (0x073, 1), // glIndexf, glIndexfv
    (0x074, 1), // glIndexi, glIndexiv
    (0x077, 6), // glNormal3d, glNormal3dv
    (0x078, 3), // glNormal3f, glNormal3fv
    (0x079, 3), // glNormal3i, glNormal3iv
    (0x07b, 2), // glTexCoord1d, glTexCoord1dv
    (0x07c, 1), // glTexCoord1f, glTexCoord1fv
    (0x07d, 1), // glTexCoord1i, glTexCoord1iv
    (0x07f, 4), // glTexCoord2d, glTexCoord2dv
    (0x080, 2), // glTexCoord2f, glTexCoord2fv
    (0x081, 2), // glTexCoord2i, glTexCoord2iv
    (0x083, 6), // glTexCoord3d, glTexCoord3dv
    (0x084, 3), // glTexCoord3f, glTexCoord3fv
    (0x085, 3), // glTexCoord3i, glTexCoord3iv
    (0x087, 8), // glTexCoord4d, glTexCoord4dv
    (0x088, 4), // glTexCoord4f, glTexCoord4fv
    (0x089, 4), // glTexCoord4i, glTexCoord4iv
    (0x08b, 4), // glVertex2d, glVertex2dv
    (0x08c, 2), // glVertex2f, glVertex2fv
    (0x08d, 2), // glVertex2i, glVertex2iv
    (0x08f, 6), // glVertex3d, glVertex3dv
    (0x090, 3), // glVertex3f, glVertex3fv
    (0x091, 3), // glVertex3i, glVertex3iv
    (0x093, 8), // glVertex4d, glVertex4dv
    (0x094, 4), // glVertex4f, glVertex4fv
    (0x095, 4), // glVertex4i, glVertex4iv
    (0x097, 6), // glMaterialfv
    (0x0a7, 1), // glEdgeFlag, glEdgeFlagv
    (0x0a8, 4), // glRasterPos2d, glRasterPos2dv
    (0x0a9, 2), // glRasterPos2f, glRasterPos2fv
    (0x0aa, 2), // glRasterPos2i, glRasterPos2iv
    (0x0ab, 2), // glRasterPos2s, glRasterPos2sv
    (0x0ac, 6), // glRasterPos3d, glRasterPos3dv
    (0x0ad, 3), // glRasterPos3f, glRasterPos3fv
    (0x0ae, 3), // glRasterPos3i, glRasterPos3iv
    (0x0af, 3), // glRasterPos3s, glRasterPos3sv
    (0x0b0, 8), // glRasterPos4d, glRasterPos4dv
    (0x0b1, 4), // glRasterPos4f, glRasterPos4fv
    (0x0b2, 4), // glRasterPos4i, glRasterPos4iv
    (0x0b3, 4), // glRasterPos4s, glRasterPos4sv
    (0x0b5, 2), // glColorMaterial
    (0x0b6, 1), // cull face
    (0x0ba, 1), // front face
    (0x0bc, 2), // glLineStipple
    (0x0c0, 1), // glShadeModel
    (0x0c1, 1), // glPassThrough
    (0x0c2, 1), // glPopName
    (0x0c3, 1), // glPushName
    (0x0c4, 1), // glDrawBuffer
    (0x0c5, 2), // glAccum
    (0x0c6, 1), // finish
    (0x0c7, 1), // glFlush
    (0x0cb, 2), // blend function
    (0x0ce, 1), // depth function
    (0x0cf, 4), // glDepthRange
    (0x0d0, 1), // matrix mode
    (0x0d1, 12), // glFrustum
    (0x0d2, 1), // glLoadIdentity
    (0x0d3, 16), // glLoadMatrixf
    (0x0d4, 32), // glLoadMatrixd
    (0x0d5, 16), // glMultMatrixf
    (0x0d6, 32), // glMultMatrixd
    (0x0d7, 12), // glOrtho
    (0x0d8, 1), // glPopMatrix
    (0x0d9, 1), // glPushMatrix
    (0x0da, 8), // glRotated
    (0x0db, 4), // glRotatef
    (0x0dc, 6), // glScaled
    (0x0dd, 3), // glScalef
    (0x0de, 6), // glTranslated
    (0x0df, 3), // glTranslatef
    (0x0e3, 4), // viewport
    (0x0e6, 4), // glBlendColor, glBlendColorEXT
    (0x0e7, 1), // glBlendEquation, glBlendEquationEXT
    (0x0eb, 6), // glColorTableParameterfv, glColorTableParameterfvSGI
    (0x103, 1), // glResetHistogram, glResetHistogramEXT
    (0x108, 1), // glResetMinmax, glResetMinmaxEXT
    (0x10c, 1), // glInitNames
    (0x10d, 1), // glLoadName
    (0x117, 1), // glSamplePatternSGIS
    (0x11b, 2), // glPolygonOffsetEXT
    (0x168, 2), // glPolygonOffset
    (0x1b9, 1), // glStartInstrumentsSGIX
    (0x1ba, 1), // glStopInstrumentsSGIX
    (0x1bd, 8), // glReferencePlaneSGIX
    (0x1c3, 1), // glLoadIdentityDeformationMapSGIX
    (0x1cc, 1), // glFlushRasterSGIX
    (0x1cd, 1), // glReadInstrumentsSGIX
];

/// The payload words after `token`, `None` for a token the table does not hold.
pub fn payload_words(token: u32) -> Option<u32> {
    TABLE.binary_search_by_key(&token, |e| e.0).ok().map(|i| TABLE[i].1)
}

/// The words of a whole command of `token`, the token included.
pub fn command_len(token: u32) -> Option<usize> {
    payload_words(token).map(|n| 1 + n as usize)
}

/// Why a run is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// The word at this index starts no command of the table.
    Unknown(usize),
    /// The command at this word index runs past the end of the run.
    Cut(usize),
}

/// The number of commands in `words` if it is whole commands and nothing else.
pub fn check(words: &[u32]) -> Result<usize, Bad> {
    let (mut at, mut n) = (0, 0);
    while at < words.len() {
        let len = command_len(words[at]).ok_or(Bad::Unknown(at))?;
        if len > words.len() - at {
            return Err(Bad::Cut(at));
        }
        at += len;
        n += 1;
    }
    Ok(n)
}

/// The longest prefix of `words` of at most `max` words that ends on a command boundary, for a run sent in several escapes.
/// `Err` when the first command is no command of the table or is longer than `max`.
pub fn boundary(words: &[u32], max: usize) -> Result<usize, Bad> {
    let mut at = 0;
    while at < words.len() {
        let len = command_len(words[at]).ok_or(Bad::Unknown(at))?;
        if len > words.len() - at {
            return Err(Bad::Cut(at));
        }
        if at + len > max {
            break;
        }
        at += len;
    }
    if at == 0 && !words.is_empty() {
        return Err(Bad::Cut(0));
    }
    Ok(at)
}
