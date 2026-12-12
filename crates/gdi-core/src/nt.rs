//! The win32k.sys side: a display driver DLL's entry points over [`Platform`]. A DLL implements [`Driver`] for its
//! head and names it in [`gdi_driver!`], which exports the `Drv*` functions and the table `DrvEnableDriver` hands the
//! engine. GDI draws into the mirror (an engine bitmap in cached memory) through the `Eng*` calls, and each hook
//! then puts its result on the screen by the platform.
//!
//! Sources: the DDK's `winddi.h` and display driver sample (software expectation), the shipped `framebuf.dll`'s
//! behaviour (observed), the spike notes in `docs/notebooks/graphics.md`.
use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::ptr::{null_mut, read_volatile};

pub use nt_bindings::winddi as d;

use crate::glesc::{self, Format, PixelFormat, Storage};
use crate::glstream;
use crate::stopblock::{self, StopBlock};
use crate::{is_test_escape, Chip, Glyph, Mirror, Owner, Platform, Point, Pointer, Rect, ESC_RESET, ESC_SAY, ESC_STATS, TEST_HOOKS};

/// The one OpenGL context there is until the kernel half has a context table.
const GL_CONTEXT: u32 = 1;
const TAG: u32 = 0x6764_6943;
/// Leaves a command half-written on the board, for a STOP check; answered only by a driver built with `Driver::CUT_ESCAPE`.
pub const ESC_CUT: u32 = 0x1F04;
const QUERYESCSUPPORT: u32 = 8;
const PATCOPY: u32 = 0xF0F0;
const SRCCOPY: u32 = 0xCCCC;
/// Both mixes R2_COPYPEN: draw the foreground as it is.
const MIX_COPY: u32 = 0x0D0D;
const LA_GEOMETRIC: u32 = 1;
const CT_RECTANGLES: u32 = 0;
const CD_ANY: u32 = 4;

/// One head's way into the engine.
pub trait Driver {
    type Chip: Chip;
    /// The DLL's name, as the mode list shows it.
    const NAME: &'static str;
    /// Connects to the board once the miniport has set the mode.
    ///
    /// # Safety
    /// `hdriver` is the miniport's handle from `DrvEnablePDEV`.
    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip>;
    /// Runs in `DrvEnablePDEV` before the mode queries, for a head whose mode list exists only after a firmware load.
    /// False fails the enable.
    ///
    /// # Safety
    /// `hdriver` is the miniport's handle from `DrvEnablePDEV`.
    unsafe fn prepare(hdriver: d::HANDLE) -> bool {
        let _ = hdriver;
        true
    }
    /// Whether the DLL carries the OpenGL side: the pixel formats, `OPENGL_GETINFO` (answering `NAME`) and `OPENGL_CMD`.
    const GL: bool = false;
    /// Whether `ESC_CUT` reaches the chip. Off in a shipping driver: it wedges the board's command stream on purpose.
    const CUT_ESCAPE: bool = false;
    /// The head's pixel formats, in the order `DrvDescribePixelFormat` numbers them from 1.
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }
    /// The counters `ESC_STATS` returns after the platform's own.
    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        let _ = (chip, out);
    }
}

#[repr(C)]
pub struct Pdev<D: Driver> {
    hdriver: d::HANDLE,
    hdev: d::HDEV,
    hsurf: d::HSURF,
    hpal: d::HPALETTE,
    mode: u32,
    cx: u32,
    cy: u32,
    bpp: u32,
    pal: *mut d::PALETTEENTRY,
    palshift: u32,
    flred: u32,
    flgreen: u32,
    flblue: u32,
    mirror: d::HSURF,
    pso_mirror: *mut d::SURFOBJ,
    up: bool,
    /// The miniport's STOP block, null when it keeps none.
    stop: *mut StopBlock,
    gl: glesc::Surface,
    gl_px: *mut u32,
    gl_n: usize,
    /// The colour map as GDI last set it and the 3-3-2 cube mapped onto it; recomputed after a palette change.
    pal3: [[u8; 3]; 256],
    lut: [u8; 256],
    lut_ok: bool,
    plat: MaybeUninit<Platform<D::Chip>>,
}

/// The surface's pixels in the engine's pool.
struct Pool<'a> {
    px: &'a mut *mut u32,
    n: &'a mut usize,
}

impl Storage for Pool<'_> {
    fn resize(&mut self, n: usize) -> Option<&mut [u32]> {
        unsafe {
            if !(*self.px).is_null() {
                d::EngFreeMem(*self.px as *mut c_void);
                *self.px = null_mut();
                *self.n = 0;
            }
            let q = d::EngAllocMem(d::FL_ZERO_MEMORY, (n * 4) as u32, TAG) as *mut u32;
            if q.is_null() {
                return None;
            }
            *self.px = q;
            *self.n = n;
            Some(core::slice::from_raw_parts_mut(q, n))
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(*self.px, *self.n) }
    }
}

fn rect(r: &d::RECTL) -> Rect {
    Rect::new(r.left, r.top, r.right, r.bottom)
}

unsafe fn ioctl(h: d::HANDLE, code: u32, inb: *mut c_void, nin: u32, out: *mut c_void, nout: u32) -> bool {
    let mut ret = 0u32;
    d::EngDeviceIoControl(h, code, inb, nin, out, nout, &mut ret) == 0
}

fn wide(dst: &mut [u16], s: &str) {
    for (i, b) in s.bytes().enumerate() {
        if i + 1 < dst.len() {
            dst[i] = b as u16;
        }
    }
}

/// The miniport's modes: `n` records of `cb` bytes each (free with `EngFreeMem`), or null.
unsafe fn query_modes(h: d::HANDLE, cb: &mut u32) -> (*mut d::VIDEO_MODE_INFORMATION, u32) {
    let mut n = d::VIDEO_NUM_MODES::default();
    if !ioctl(h, d::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES, null_mut(), 0, &mut n as *mut _ as *mut c_void, 8) {
        return (null_mut(), 0);
    }
    *cb = n.ModeInformationLength;
    let buf = d::EngAllocMem(0, n.NumModes * n.ModeInformationLength, TAG) as *mut d::VIDEO_MODE_INFORMATION;
    if buf.is_null() {
        return (null_mut(), 0);
    }
    if !ioctl(h, d::K_IOCTL_VIDEO_QUERY_AVAIL_MODES, null_mut(), 0, buf as *mut c_void, n.NumModes * n.ModeInformationLength) {
        d::EngFreeMem(buf as *mut c_void);
        return (null_mut(), 0);
    }
    // the single-plane graphics modes at a depth the engine draws; the rest are marked by a zero length
    for i in 0..n.NumModes {
        let m = &mut *(buf as *mut u8).add((i * n.ModeInformationLength) as usize).cast::<d::VIDEO_MODE_INFORMATION>();
        if m.NumberOfPlanes != 1 || m.AttributeFlags & d::VIDEO_MODE_GRAPHICS == 0 || !matches!(m.BitsPerPlane, 8 | 16 | 24 | 32) {
            m.Length = 0;
        }
    }
    (buf, n.NumModes)
}

unsafe fn logfont(h: i32, w: i32, weight: i32, clip: u8, quality: u8, pitch: u8, face: &str) -> d::LOGFONTW {
    let mut f: d::LOGFONTW = core::mem::zeroed();
    f.lfHeight = h;
    f.lfWidth = w;
    f.lfWeight = weight;
    f.lfClipPrecision = clip;
    f.lfQuality = quality;
    f.lfPitchAndFamily = pitch;
    wide(&mut f.lfFaceName, face);
    f
}

unsafe fn init_pdev<D: Driver>(p: &mut Pdev<D>, dm: *mut d::DEVMODEW, gi: &mut d::GDIINFO, di: &mut d::DEVINFO) -> bool {
    let mut cb = 0u32;
    let (modes, n) = query_modes(p.hdriver, &mut cb);
    if modes.is_null() || n == 0 {
        return false;
    }
    let dm = &*dm;
    let want_default = dm.dmPelsWidth == 0 && dm.dmPelsHeight == 0 && dm.dmBitsPerPel == 0 && dm.dmDisplayFrequency == 0;
    let mut sel: *mut d::VIDEO_MODE_INFORMATION = null_mut();
    for i in 0..n {
        let m = (modes as *mut u8).add((i * cb) as usize).cast::<d::VIDEO_MODE_INFORMATION>();
        if (*m).Length != 0
            && (want_default
                || ((*m).VisScreenWidth == dm.dmPelsWidth
                    && (*m).VisScreenHeight == dm.dmPelsHeight
                    && (*m).BitsPerPlane * (*m).NumberOfPlanes == dm.dmBitsPerPel
                    && (*m).Frequency == dm.dmDisplayFrequency))
        {
            sel = m;
            break;
        }
    }
    if sel.is_null() {
        d::EngFreeMem(modes as *mut c_void);
        return false;
    }
    let m = &*sel;
    p.mode = m.ModeIndex;
    p.cx = m.VisScreenWidth;
    p.cy = m.VisScreenHeight;
    p.bpp = m.BitsPerPlane * m.NumberOfPlanes;
    p.flred = m.RedMask;
    p.flgreen = m.GreenMask;
    p.flblue = m.BlueMask;

    gi.ulVersion = d::GDI_DRIVER_VERSION;
    gi.ulTechnology = d::DT_RASDISPLAY;
    gi.ulHorzSize = m.XMillimeter;
    gi.ulVertSize = m.YMillimeter;
    gi.ulHorzRes = p.cx;
    gi.ulVertRes = p.cy;
    gi.ulPanningHorzRes = p.cx;
    gi.ulPanningVertRes = p.cy;
    gi.cBitsPixel = m.BitsPerPlane;
    gi.cPlanes = m.NumberOfPlanes;
    gi.ulVRefresh = m.Frequency;
    gi.ulBltAlignment = 1;
    gi.ulLogPixelsX = dm.dmLogPixels as u32;
    gi.ulLogPixelsY = dm.dmLogPixels as u32;
    gi.flTextCaps = d::TC_RA_ABLE;
    gi.flRaster = 0;
    gi.ulDACRed = m.NumberRedBits;
    gi.ulDACGreen = m.NumberGreenBits;
    gi.ulDACBlue = m.NumberBlueBits;
    gi.ulAspectX = 0x24;
    gi.ulAspectY = 0x24;
    gi.ulAspectXY = 0x33;
    gi.xStyleStep = 1;
    gi.yStyleStep = 1;
    gi.denStyleStep = 3;
    // the chromaticities framebuf.dll uses when the miniport gives none
    let c = &mut gi.ciDevice;
    c.Red.x = 6700;
    c.Red.y = 3300;
    c.Green.x = 2100;
    c.Green.y = 7100;
    c.Blue.x = 1400;
    c.Blue.y = 800;
    c.AlignmentWhite.x = 3127;
    c.AlignmentWhite.y = 3290;
    c.RedGamma = 20000;
    c.GreenGamma = 20000;
    c.BlueGamma = 20000;
    gi.ulPrimaryOrder = match crate::primary_order(m.RedMask, m.BlueMask) {
        crate::PrimaryOrder::Abc => d::PRIMARY_ORDER_ABC,
        crate::PrimaryOrder::Cba => d::PRIMARY_ORDER_CBA,
    };
    gi.ulHTPatternSize = d::HT_PATSIZE_4x4_M;
    gi.flHTFlags = d::HT_FLAG_ADDITIVE_PRIMS;

    di.flGraphicsCaps = d::GCAPS_OPAQUERECT;
    di.lfDefaultFont = logfont(16, 7, 700, 0, 0, 2, "System");
    di.lfAnsiVarFont = logfont(12, 9, 400, 2, 2, 2, "MS Sans Serif");
    di.lfAnsiFixFont = logfont(12, 9, 400, 2, 2, 1, "Courier");
    di.cFonts = 0;
    di.iDitherFormat = 0;
    di.cxDither = 8;
    di.cyDither = 8;
    di.hpalDefault = null_mut();
    if p.bpp == 8 {
        gi.ulNumColors = 20;
        gi.ulNumPalReg = 256;
        di.flGraphicsCaps |= d::GCAPS_PALMANAGED;
        gi.ulHTOutputFormat = d::HT_FORMAT_8BPP;
        di.iDitherFormat = d::BMF_8BPP;
        p.palshift = 8 - gi.ulDACRed;
    } else {
        gi.ulNumColors = u32::MAX;
        gi.ulNumPalReg = 0;
        match p.bpp {
            16 => {
                gi.ulHTOutputFormat = d::HT_FORMAT_16BPP;
                di.iDitherFormat = d::BMF_16BPP;
            }
            24 => {
                gi.ulHTOutputFormat = d::HT_FORMAT_24BPP;
                di.iDitherFormat = d::BMF_24BPP;
            }
            _ => {
                gi.ulHTOutputFormat = d::HT_FORMAT_32BPP;
                di.iDitherFormat = d::BMF_32BPP;
            }
        }
    }
    d::EngFreeMem(modes as *mut c_void);
    true
}

/// The twenty static colours, and the standard 256-entry cube between them (framebuf.dll's default palette).
const BASE: [[u8; 3]; 20] = [
    [0, 0, 0], [0x80, 0, 0], [0, 0x80, 0], [0x80, 0x80, 0], [0, 0, 0x80], [0x80, 0, 0x80], [0, 0x80, 0x80],
    [0xC0, 0xC0, 0xC0], [192, 220, 192], [166, 202, 240], [255, 251, 240], [160, 160, 164], [0x80, 0x80, 0x80],
    [0xFF, 0, 0], [0, 0xFF, 0], [0xFF, 0xFF, 0], [0, 0, 0xFF], [0xFF, 0, 0xFF], [0, 0xFF, 0xFF], [0xFF, 0xFF, 0xFF],
];

unsafe fn init_palette<D: Driver>(p: &mut Pdev<D>, di: &mut d::DEVINFO) -> bool {
    if p.bpp == 8 {
        let pal = d::EngAllocMem(0, 4 * 256, TAG) as *mut d::PALETTEENTRY;
        if pal.is_null() {
            return false;
        }
        let (mut r, mut g, mut b) = (0u8, 0u8, 0u8);
        for i in 0..256 {
            *pal.add(i) = d::PALETTEENTRY { peRed: r, peGreen: g, peBlue: b, peFlags: 0 };
            r = r.wrapping_add(32);
            if r == 0 {
                g = g.wrapping_add(32);
                if g == 0 {
                    b = b.wrapping_add(64);
                }
            }
        }
        for i in 0..10 {
            *pal.add(i) = d::PALETTEENTRY { peRed: BASE[i][0], peGreen: BASE[i][1], peBlue: BASE[i][2], peFlags: 0 };
            let j = 246 + i;
            *pal.add(j) = d::PALETTEENTRY { peRed: BASE[i + 10][0], peGreen: BASE[i + 10][1], peBlue: BASE[i + 10][2], peFlags: 0 };
        }
        p.pal = pal;
        p.hpal = d::EngCreatePalette(d::PAL_INDEXED, 256, pal as *mut u32, 0, 0, 0);
    } else {
        p.hpal = d::EngCreatePalette(d::PAL_BITFIELDS, 0, null_mut(), p.flred, p.flgreen, p.flblue);
    }
    di.hpalDefault = p.hpal;
    !p.hpal.is_null()
}

const CLUT_BYTES: usize = 4 + 4 * 256;

unsafe fn load_clut<D: Driver>(p: &Pdev<D>) -> bool {
    let mut buf = [0u8; CLUT_BYTES];
    buf[0..2].copy_from_slice(&256u16.to_le_bytes());
    for i in 0..256 {
        let e = &*p.pal.add(i);
        buf[4 + 4 * i] = e.peRed >> p.palshift;
        buf[5 + 4 * i] = e.peGreen >> p.palshift;
        buf[6 + 4 * i] = e.peBlue >> p.palshift;
    }
    ioctl(p.hdriver, d::K_IOCTL_VIDEO_SET_COLOR_REGISTERS, buf.as_mut_ptr() as *mut c_void, CLUT_BYTES as u32, null_mut(), 0)
}

unsafe fn set_mode<D: Driver>(p: &Pdev<D>) -> bool {
    let mut mode = p.mode;
    ioctl(p.hdriver, d::K_IOCTL_VIDEO_SET_CURRENT_MODE, &mut mode as *mut _ as *mut c_void, 4, null_mut(), 0)
}

// ---- the DDI entry points; `gdi_driver!` exports them for one head

/// The miniport's STOP block, if it answers the private request and the block is of this layout.
unsafe fn stop_block(h: d::HANDLE) -> *mut StopBlock {
    let mut r = stopblock::Reply::default();
    if !ioctl(h, stopblock::IOCTL_STOP_BLOCK, null_mut(), 0, &mut r as *mut _ as *mut c_void, size_of::<stopblock::Reply>() as u32) {
        return null_mut();
    }
    StopBlock::at(r).unwrap_or(null_mut())
}

pub unsafe fn enable_pdev<D: Driver>(
    dm: *mut d::DEVMODEW, cjgi: u32, pgi: *mut u32, cjdi: u32, pdi: *mut d::DEVINFO, hdev: d::HDEV, hdriver: d::HANDLE,
) -> d::DHPDEV {
    let p = d::EngAllocMem(d::FL_ZERO_MEMORY, size_of::<Pdev<D>>() as u32, TAG) as *mut Pdev<D>;
    if p.is_null() {
        return null_mut();
    }
    (*p).hdriver = hdriver;
    (*p).hdev = hdev;
    if !D::prepare(hdriver) {
        d::EngFreeMem(p as *mut c_void);
        return null_mut();
    }
    (*p).stop = stop_block(hdriver);
    let mut gi: d::GDIINFO = core::mem::zeroed();
    let mut di: d::DEVINFO = core::mem::zeroed();
    if !init_pdev(&mut *p, dm, &mut gi, &mut di) || !init_palette(&mut *p, &mut di) {
        d::EngFreeMem(p as *mut c_void);
        return null_mut();
    }
    let n = core::cmp::min(cjgi as usize, size_of::<d::GDIINFO>());
    core::ptr::copy_nonoverlapping(&gi as *const _ as *const u8, pgi as *mut u8, n);
    let n = core::cmp::min(cjdi as usize, size_of::<d::DEVINFO>());
    core::ptr::copy_nonoverlapping(&di as *const _ as *const u8, pdi as *mut u8, n);
    p as d::DHPDEV
}

pub unsafe fn complete_pdev<D: Driver>(dhpdev: d::DHPDEV, hdev: d::HDEV) {
    (*(dhpdev as *mut Pdev<D>)).hdev = hdev;
}

pub unsafe fn disable_pdev<D: Driver>(dhpdev: d::DHPDEV) {
    let p = dhpdev as *mut Pdev<D>;
    if !(*p).hpal.is_null() {
        d::EngDeletePalette((*p).hpal);
    }
    if !(*p).pal.is_null() {
        d::EngFreeMem((*p).pal as *mut c_void);
    }
    d::EngFreeMem(p as *mut c_void);
}

pub unsafe fn enable_surface<D: Driver>(dhpdev: d::DHPDEV) -> d::HSURF {
    let p = &mut *(dhpdev as *mut Pdev<D>);
    if !set_mode(p) || (p.bpp == 8 && !load_clut(p)) {
        return null_mut();
    }
    let sizl = d::SIZEL { cx: p.cx as i32, cy: p.cy as i32 };
    let fmt = match p.bpp {
        8 => d::BMF_8BPP,
        16 => d::BMF_16BPP,
        24 => d::BMF_24BPP,
        _ => d::BMF_32BPP,
    };
    let Some(mut chip) = D::open(p.hdriver) else { return null_mut() };
    // the engine's own cached bitmap is what GDI really draws on; the device surface only routes calls to the hooks
    let (bits, pitch) = chip.mirror_bits(p.cx, p.cy, p.bpp / 8).map_or((null_mut(), 0), |(b, w)| (b as *mut c_void, w as i32));
    p.mirror = d::EngCreateBitmap(sizl, pitch, fmt, d::BMF_TOPDOWN, bits) as d::HSURF;
    if p.mirror.is_null() {
        return null_mut();
    }
    p.pso_mirror = d::EngLockSurface(p.mirror);
    if p.pso_mirror.is_null() {
        return null_mut();
    }
    let ms = &*p.pso_mirror;
    // the engine does not promise cleared memory, and the screen starts black
    core::ptr::write_bytes(ms.pvBits as *mut u8, 0, ms.cjBits as usize);
    let mirror = Mirror::new(ms.pvScan0 as *const u8, ms.lDelta as isize, p.cx as i32, p.cy as i32, p.bpp / 8);
    p.plat = MaybeUninit::new(Platform::new(chip, mirror));
    p.plat.assume_init_mut().attach_stop(p.stop);
    p.up = true;
    let hooks = d::HOOK_BITBLT | d::HOOK_COPYBITS | d::HOOK_TEXTOUT | d::HOOK_STROKEPATH | d::HOOK_FILLPATH | d::HOOK_PAINT;
    let hsurf = d::EngCreateDeviceSurface(p as *mut Pdev<D> as d::DHSURF, sizl, fmt);
    if hsurf.is_null() || d::EngAssociateSurface(hsurf, p.hdev, hooks) == 0 {
        return null_mut();
    }
    p.hsurf = hsurf;
    let all = p.plat.assume_init_ref().screen();
    p.plat.assume_init_mut().fill(all, 0);
    p.plat.assume_init_mut().flush();
    hsurf
}

pub unsafe fn disable_surface<D: Driver>(dhpdev: d::DHPDEV) {
    let p = &mut *(dhpdev as *mut Pdev<D>);
    if !p.hsurf.is_null() {
        d::EngDeleteSurface(p.hsurf);
    }
    if !p.pso_mirror.is_null() {
        d::EngUnlockSurface(p.pso_mirror);
        d::EngDeleteSurface(p.mirror);
        p.pso_mirror = null_mut();
    }
    if p.up {
        p.plat.assume_init_drop();
        p.up = false;
    }
    if !p.gl_px.is_null() {
        d::EngFreeMem(p.gl_px as *mut c_void);
        p.gl_px = null_mut();
        p.gl_n = 0;
        p.gl = glesc::Surface::default();
    }
    p.hsurf = null_mut();
}

pub unsafe fn assert_mode<D: Driver>(dhpdev: d::DHPDEV, enable: i32) -> i32 {
    let p = &mut *(dhpdev as *mut Pdev<D>);
    if enable == 0 {
        if p.up {
            p.plat.assume_init_mut().fence();
        }
        return ioctl(p.hdriver, d::K_IOCTL_VIDEO_RESET_DEVICE, null_mut(), 0, null_mut(), 0) as i32;
    }
    let ok = set_mode(p) && (p.bpp != 8 || load_clut(p));
    if ok && p.up {
        let plat = p.plat.assume_init_mut();
        plat.touched(plat.screen());
        plat.flush();
        plat.chip.restore_pointer();
    }
    ok as i32
}

pub unsafe fn set_palette<D: Driver>(dhpdev: d::DHPDEV, ppalo: *mut d::PALOBJ, start: u32, count: u32) -> i32 {
    let p = &mut *(dhpdev as *mut Pdev<D>);
    p.lut_ok = false;
    let mut buf = [0u8; CLUT_BYTES];
    if count > 256 {
        return 0;
    }
    buf[0..2].copy_from_slice(&(count as u16).to_le_bytes());
    buf[2..4].copy_from_slice(&(start as u16).to_le_bytes());
    if d::PALOBJ_cGetColors(ppalo, start, count, buf.as_mut_ptr().add(4) as *mut u32) != count {
        return 0;
    }
    for i in 0..count as usize {
        // the OpenGL present maps colours into the palette as it stands, so keep what GDI last set
        if !p.pal.is_null() && start as usize + i < 256 {
            let e = &mut *p.pal.add(start as usize + i);
            (e.peRed, e.peGreen, e.peBlue) = (buf[4 + 4 * i], buf[5 + 4 * i], buf[6 + 4 * i]);
        }
        for c in 0..3 {
            buf[4 + 4 * i + c] >>= p.palshift;
        }
        buf[7 + 4 * i] = 0;
    }
    ioctl(p.hdriver, d::K_IOCTL_VIDEO_SET_COLOR_REGISTERS, buf.as_mut_ptr() as *mut c_void, CLUT_BYTES as u32, null_mut(), 0) as i32
}

pub unsafe fn get_modes<D: Driver>(hdriver: d::HANDLE, cjsize: u32, pdm: *mut d::DEVMODEW) -> u32 {
    let mut cb = 0u32;
    let (modes, n) = query_modes(hdriver, &mut cb);
    if modes.is_null() || n == 0 {
        return 0;
    }
    let one = size_of::<d::DEVMODEW>() as u32;
    let mut room = cjsize / one;
    let mut out = 0u32;
    let mut dm = pdm;
    for i in 0..n {
        let m = &*(modes as *mut u8).add((i * cb) as usize).cast::<d::VIDEO_MODE_INFORMATION>();
        if m.Length == 0 {
            continue;
        }
        if dm.is_null() {
            out += one;
            continue;
        }
        if room == 0 {
            break;
        }
        core::ptr::write_bytes(dm as *mut u8, 0, one as usize);
        wide(&mut (*dm).dmDeviceName, D::NAME);
        (*dm).dmSpecVersion = d::DM_SPECVERSION as u16;
        (*dm).dmDriverVersion = d::DM_SPECVERSION as u16;
        (*dm).dmSize = one as u16;
        (*dm).dmBitsPerPel = m.NumberOfPlanes * m.BitsPerPlane;
        (*dm).dmPelsWidth = m.VisScreenWidth;
        (*dm).dmPelsHeight = m.VisScreenHeight;
        (*dm).dmDisplayFrequency = m.Frequency;
        (*dm).dmDisplayFlags = 0;
        (*dm).dmFields = d::DM_BITSPERPEL | d::DM_PELSWIDTH | d::DM_PELSHEIGHT | d::DM_DISPLAYFREQUENCY | d::DM_DISPLAYFLAGS;
        dm = dm.add(1);
        room -= 1;
        out += one;
    }
    d::EngFreeMem(modes as *mut c_void);
    out
}

pub unsafe fn escape<D: Driver>(pso: *mut d::SURFOBJ, esc: u32, cjin: u32, pin: *mut c_void, cjout: u32, pout: *mut c_void) -> u32 {
    let first = if cjin >= 4 && !pin.is_null() { read_volatile(pin as *const u32) } else { 0 };
    if esc == QUERYESCSUPPORT {
        return (is_test_escape(first) || (D::CUT_ESCAPE && first == ESC_CUT) || (D::GL && matches!(first, glesc::wire::OPENGL_CMD | glesc::wire::OPENGL_GETINFO))) as u32;
    }
    if !TEST_HOOKS && matches!(esc, ESC_STATS | ESC_RESET | ESC_SAY) {
        return 0;
    }
    let Some(p) = dev_of::<D>(pso, null_mut()) else { return 0 };
    if D::GL && (esc == glesc::wire::OPENGL_CMD || esc == glesc::wire::OPENGL_GETINFO) {
        return opengl_escape::<D>(p, esc, cjin, pin, cjout, pout);
    }
    if esc == ESC_SAY {
        return (cjin != 0 && !pin.is_null() && ioctl((*p).hdriver, crate::IOCTL_SAY, pin, cjin, null_mut(), 0)) as u32;
    }
    let plat = (*p).plat.assume_init_mut();
    if D::CUT_ESCAPE && esc == ESC_CUT {
        return plat.chip.cut_command() as u32;
    }
    if esc == ESC_STATS {
        plat.fence();
    }
    let (writes, reads) = plat.chip.bus();
    let s = plat.stats;
    match esc {
        ESC_STATS if cjout >= 128 => {
            let mut o = [0u32; 32];
            o[0] = 0x3149_4447;
            o[1] = s.hw_fills;
            o[2] = s.hw_copies;
            o[3] = s.hw_text_runs;
            o[4] = s.pushes;
            o[5] = s.pushed_pixels as u32;
            o[6] = writes;
            o[7] = reads;
            D::extra(&plat.chip, &mut o[8..24]);
            // what the OpenGL side has been sent: commands, rows, presents, surface size in pixels
            o[24] = (*p).gl.commands;
            o[25] = (*p).gl.rows;
            o[26] = (*p).gl.presents;
            o[27] = (*p).gl.w * (*p).gl.h;
            o[28] = (*p).gl.ops;
            o[29] = plat.chip.gl_triangles();
            core::ptr::copy_nonoverlapping(o.as_ptr() as *const u8, pout as *mut u8, 128);
            1
        }
        ESC_RESET => {
            plat.stats = Default::default();
            plat.chip.bus_reset();
            1
        }
        _ => 0,
    }
}

// ---- OpenGL: the pixel format, the escapes and the swap

unsafe fn opengl_escape<D: Driver>(p: *mut Pdev<D>, esc: u32, cjin: u32, pin: *mut c_void, cjout: u32, pout: *mut c_void) -> u32 {
    if esc == glesc::wire::OPENGL_GETINFO {
        // interface version 2, our driver version 1, then the display driver's name as UTF-16
        if pout.is_null() || cjout < 8 {
            return 0;
        }
        let out = core::slice::from_raw_parts_mut(pout as *mut u8, cjout as usize);
        out[0..4].copy_from_slice(&2u32.to_le_bytes());
        out[4..8].copy_from_slice(&1u32.to_le_bytes());
        for (i, b) in D::NAME.bytes().chain(Some(0)).enumerate() {
            if let Some(w) = out.get_mut(8 + 2 * i..10 + 2 * i) {
                w.copy_from_slice(&(b as u16).to_le_bytes());
            }
        }
        return 1;
    }
    if pin.is_null() || (cjin as usize) < glesc::wire::HEADER {
        return 0;
    }
    let inb = core::slice::from_raw_parts(pin as *const u8, cjin as usize);
    let sub = u32::from_le_bytes([inb[0], inb[1], inb[2], inb[3]]);
    if sub == glesc::wire::ENGINE {
        let plat = (*p).plat.assume_init_mut();
        let s = plat.screen();
        return if plat.chip.gl_ready() { (s.right - s.left) as u32 | ((s.bottom - s.top) as u32) << 16 } else { 0 };
    }
    if sub == glesc::wire::ENGINE_TEXTURES {
        return (*p).plat.assume_init_mut().chip.gl_textures() as u32;
    }
    if sub == glesc::wire::STREAM {
        return stream::<D>(&mut *p, &inb[glesc::wire::HEADER..]) as u32;
    }
    if sub == glesc::wire::TOKENS {
        return (*p).plat.assume_init_mut().gl_tokens(GL_CONTEXT, &inb[glesc::wire::HEADER..]) as u32;
    }
    if let Some(v) = (*p).plat.assume_init_mut().gl_head(GL_CONTEXT, sub, &inb[glesc::wire::HEADER..]) {
        return v as u32;
    }
    let mut pool = Pool { px: &mut (*p).gl_px, n: &mut (*p).gl_n };
    (*p).gl.command(&mut pool, sub, &inb[glesc::wire::HEADER..]) as u32
}

/// Maps the 3-3-2 cube onto the colour map as it stands, if it changed since last time.
fn refresh_lut<D: Driver>(p: &mut Pdev<D>) {
    if p.lut_ok || p.bpp != 8 {
        return;
    }
    for (i, e) in p.pal3.iter_mut().enumerate() {
        // SAFETY: `pal` holds 256 entries once an 8-bit mode is set
        let c = unsafe { &*p.pal.add(i) };
        *e = [c.peRed, c.peGreen, c.peBlue];
    }
    p.lut = glesc::cube_lut(&p.pal3);
    p.lut_ok = true;
}

macro_rules! screen_format {
    ($p:expr) => {
        if $p.bpp == 8 {
            (Format::Palette(&$p.pal3), Some(&$p.lut))
        } else {
            (Format::Masks { r: $p.flred, g: $p.flgreen, b: $p.flblue, bytes: $p.bpp as usize / 8 }, None)
        }
    };
}

/// Draws a span stream on the screen inside the window the surface was sized to.
unsafe fn stream<D: Driver>(p: &mut Pdev<D>, body: &[u8]) -> bool {
    p.gl.commands += 1;
    if !p.gl.stream || p.gl.w == 0 {
        return false;
    }
    refresh_lut(p);
    let win = Rect::new(p.gl.x, p.gl.y, p.gl.x + p.gl.w as i32, p.gl.y + p.gl.h as i32);
    let (fmt, lut): (Format, Option<&[u8; 256]>) = screen_format!(p);
    let plat = p.plat.assume_init_mut();
    plat.set_owner(Owner::Context(GL_CONTEXT));
    match glstream::run(plat, win, &glstream::Target { fmt: &fmt, lut }, body) {
        Ok(n) => {
            p.gl.ops += n;
            true
        }
        Err(glstream::Bad(n)) => {
            p.gl.ops += n;
            false
        }
    }
}

pub unsafe fn describe_pixel_format<D: Driver>(_dhpdev: d::DHPDEV, index: i32, cj: u32, out: *mut c_void) -> i32 {
    if !D::GL {
        return 0;
    }
    let out = (!out.is_null()).then(|| core::slice::from_raw_parts_mut(out as *mut u8, cj as usize));
    glesc::describe_index(D::pixel_formats(), index, out)
}

/// `CLIPOBJ.iDComplexity` of a clip with more than one rectangle.
const DC_COMPLEX: u32 = 3;

unsafe extern "C" fn wnd_changed(_pwo: *mut d::WNDOBJ, _fl: u32) {}

/// `win32k` looks the window's WNDOBJ up on every swap and fails the swap when the driver made none here.
pub unsafe fn set_pixel_format<D: Driver>(pso: *mut d::SURFOBJ, index: i32, hwnd: *mut c_void) -> i32 {
    if !D::GL || index < 1 || index as usize > D::pixel_formats().len() {
        return 0;
    }
    let pwo = d::EngCreateWnd(pso, hwnd as d::HWND, Some(wnd_changed), 0, index);
    if pwo.is_null() {
        return 0;
    }
    d::WNDOBJ_vSetConsumer(pwo, pso as *mut c_void);
    1
}

/// Puts the surface on the screen: converted into the mirror, then pushed like any other touched rectangle. A surface
/// drawn by span streams is on the screen already.
pub unsafe fn swap_buffers<D: Driver>(pso: *mut d::SURFOBJ, pwo: *mut c_void) -> i32 {
    let Some(p) = dev_of::<D>(pso, null_mut()) else { return 0 };
    let p = &mut *p;
    if D::GL && p.gl.stream && p.gl.w != 0 {
        p.gl.presents += 1;
        return 1;
    }
    // a window the board draws and flips itself has no surface here: the window's visible part says which one to swap
    if D::GL && p.gl.w == 0 && !pwo.is_null() {
        let c = &(*(pwo as *mut d::WNDOBJ)).coClient;
        let b = c.rclBounds;
        if p.plat.assume_init_mut().gl_swap(GL_CONTEXT, Rect::new(b.left, b.top, b.right, b.bottom), c.iDComplexity as u32 == DC_COMPLEX) {
            p.gl.presents += 1;
            return 1;
        }
    }
    if !D::GL || p.gl.w == 0 || p.gl_px.is_null() {
        return 0;
    }
    refresh_lut(p);
    p.plat.assume_init_mut().set_owner(Owner::Desktop);
    let Some(r) = Rect::new(p.gl.x, p.gl.y, p.gl.x + p.gl.w as i32, p.gl.y + p.gl.h as i32).intersect(&p.plat.assume_init_ref().screen()) else { return 1 };
    let (fmt, lut): (Format, Option<&[u8; 256]>) = screen_format!(p);
    let plat = p.plat.assume_init_mut();
    let src = core::slice::from_raw_parts(p.gl_px, p.gl_n);
    for y in r.top..r.bottom {
        let row = &src[(y - p.gl.y) as usize * p.gl.w as usize + (r.left - p.gl.x) as usize..][..(r.right - r.left) as usize];
        glesc::convert_row(row, &fmt, lut, plat.mirror.row_mut(y, r.left, r.right));
    }
    plat.touched(r);
    plat.flush();
    p.gl.presents += 1;
    1
}

// ---- hooks: the engine draws on the mirror, then the platform puts the result on the screen

/// The driver's state when `a` or `b` is the device surface.
unsafe fn dev_of<D: Driver>(a: *mut d::SURFOBJ, b: *mut d::SURFOBJ) -> Option<*mut Pdev<D>> {
    for pso in [a, b] {
        if !pso.is_null() && (*pso).iType == d::STYPE_DEVICE as u16 {
            let p = (*pso).dhsurf as *mut Pdev<D>;
            return (!p.is_null() && (*p).up).then_some(p);
        }
    }
    None
}

/// [`dev_of`] for a hook that draws: the board is the desktop's from here, whatever an OpenGL context had it for.
unsafe fn desk_of<D: Driver>(a: *mut d::SURFOBJ, b: *mut d::SURFOBJ) -> Option<*mut Pdev<D>> {
    let p = dev_of::<D>(a, b)?;
    (*p).plat.assume_init_mut().set_owner(Owner::Desktop);
    Some(p)
}

/// The device surface stands for the mirror in every `Eng*` argument.
unsafe fn sub<D: Driver>(p: *mut Pdev<D>, pso: *mut d::SURFOBJ) -> *mut d::SURFOBJ {
    if !pso.is_null() && (*pso).iType == d::STYPE_DEVICE as u16 {
        (*p).pso_mirror
    } else {
        pso
    }
}

unsafe fn is_device(pso: *mut d::SURFOBJ) -> bool {
    !pso.is_null() && (*pso).iType == d::STYPE_DEVICE as u16
}

#[repr(C)]
struct EnumRects {
    c: u32,
    rects: [d::RECTL; 8],
}

/// Calls `f` with each rectangle of the clip inside `within`.
unsafe fn clip_rects(pco: *mut d::CLIPOBJ, within: Rect, f: &mut dyn FnMut(Rect)) {
    if pco.is_null() || (*pco).iDComplexity as u32 == d::DC_TRIVIAL {
        f(within);
        return;
    }
    let Some(within) = within.intersect(&rect(&(*pco).rclBounds)) else { return };
    if (*pco).iDComplexity as u32 != d::DC_COMPLEX {
        f(within);
        return;
    }
    d::CLIPOBJ_cEnumStart(pco, 0, CT_RECTANGLES, CD_ANY, 0);
    loop {
        let mut er: EnumRects = core::mem::zeroed();
        let more = d::CLIPOBJ_bEnum(pco, size_of::<EnumRects>() as u32, &mut er as *mut _ as *mut u32);
        for r in &er.rects[..er.c as usize] {
            if let Some(r) = rect(r).intersect(&within) {
                f(r);
            }
        }
        if more == 0 {
            break;
        }
    }
}

/// Does the clip leave `r` whole?
unsafe fn clip_holds(pco: *mut d::CLIPOBJ, r: Rect) -> bool {
    if pco.is_null() || (*pco).iDComplexity as u32 == d::DC_TRIVIAL {
        return true;
    }
    (*pco).iDComplexity as u32 == d::DC_RECT && rect(&(*pco).rclBounds).intersect(&r) == Some(r)
}

unsafe fn solid(pbo: *mut d::BRUSHOBJ) -> Option<u32> {
    (!pbo.is_null() && (*pbo).iSolidColor != u32::MAX).then(|| (*pbo).iSolidColor)
}

unsafe fn trivial_xlate(pxlo: *mut d::XLATEOBJ) -> bool {
    pxlo.is_null() || (*pxlo).flXlate & 1 != 0
}

unsafe fn touched_clip<D: Driver>(p: *mut Pdev<D>, pco: *mut d::CLIPOBJ, r: Rect) {
    let plat = (*p).plat.assume_init_mut();
    clip_rects(pco, r, &mut |r| plat.touched(r));
}

pub unsafe fn bit_blt<D: Driver>(
    pt: *mut d::SURFOBJ, ps: *mut d::SURFOBJ, pm: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pxlo: *mut d::XLATEOBJ,
    prt: *mut d::RECTL, pps: *mut d::POINTL, ppm: *mut d::POINTL, pbo: *mut d::BRUSHOBJ, ppb: *mut d::POINTL, rop4: u32,
) -> i32 {
    let Some(p) = desk_of::<D>(pt, ps) else { return 0 };
    let ok = d::EngBitBlt(sub(p, pt), sub(p, ps), pm, pco, pxlo, prt, pps, ppm, pbo, ppb, rop4);
    if ok == 0 || !is_device(pt) {
        return ok;
    }
    let (plat, trg) = ((*p).plat.assume_init_mut(), rect(&*prt));
    match (rop4, solid(pbo)) {
        (PATCOPY, Some(color)) if ps.is_null() && pm.is_null() => clip_rects(pco, trg, &mut |r| plat.fill(r, color)),
        (SRCCOPY, _) if is_device(ps) && pm.is_null() && trivial_xlate(pxlo) => screen_copy(plat, pco, trg, *pps),
        _ => clip_rects(pco, trg, &mut |r| plat.touched(r)),
    }
    plat.flush();
    ok
}

/// `trg` was filled from the screen's pixels at `src`, clipped. Pieces of one clip copy from the source as it
/// was, so the source must not overlap any of the target.
unsafe fn screen_copy<C: Chip>(plat: &mut Platform<C>, pco: *mut d::CLIPOBJ, trg: Rect, src: d::POINTL) {
    let (dx, dy) = (src.x - trg.left, src.y - trg.top);
    if trg.offset(dx, dy).intersect(&trg).is_some() {
        clip_rects(pco, trg, &mut |r| plat.touched(r));
    } else {
        clip_rects(pco, trg, &mut |r| plat.copy(Point { x: r.left + dx, y: r.top + dy }, r));
    }
}

pub unsafe fn copy_bits<D: Driver>(
    pd: *mut d::SURFOBJ, ps: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pxlo: *mut d::XLATEOBJ, prd: *mut d::RECTL, pps: *mut d::POINTL,
) -> i32 {
    let Some(p) = desk_of::<D>(pd, ps) else { return 0 };
    let ok = d::EngCopyBits(sub(p, pd), sub(p, ps), pco, pxlo, prd, pps);
    if ok == 0 || !is_device(pd) {
        return ok;
    }
    let (plat, trg) = ((*p).plat.assume_init_mut(), rect(&*prd));
    if is_device(ps) && trivial_xlate(pxlo) {
        screen_copy(plat, pco, trg, *pps);
    } else {
        clip_rects(pco, trg, &mut |r| plat.touched(r));
    }
    plat.flush();
    ok
}

/// The glyphs of a text call, one at a time, as the chip draws them. A glyph the engine would not draw whole
/// inside `bounds` (or one with no bitmap) ends the run and sets `bad`.
struct Glyphs {
    pstro: *mut d::STROBJ,
    bounds: Rect,
    batch: *mut d::GLYPHPOS,
    left: u32,
    more: bool,
    bad: bool,
}

impl Iterator for Glyphs {
    type Item = Glyph<'static>;

    fn next(&mut self) -> Option<Glyph<'static>> {
        unsafe {
            while self.left == 0 {
                if !self.more || self.bad {
                    return None;
                }
                let mut n = 0u32;
                self.more = d::STROBJ_bEnum(self.pstro, &mut n, &mut self.batch) != 0;
                self.left = n;
            }
            let gp = &*self.batch;
            self.batch = self.batch.add(1);
            self.left -= 1;
            if gp.pgdf.is_null() || (*gp.pgdf).pgb.is_null() {
                self.bad = true;
                return None;
            }
            let gb = &*(*gp.pgdf).pgb;
            let (x, y) = (gp.ptl.x + gb.ptlOrigin.x, gp.ptl.y + gb.ptlOrigin.y);
            let (w, h) = (gb.sizlBitmap.cx as u32, gb.sizlBitmap.cy as u32);
            let r = Rect::new(x, y, x + w as i32, y + h as i32);
            if self.bounds.intersect(&r) != Some(r) {
                self.bad = true;
                return None;
            }
            let pitch = (w as usize + 7) / 8;
            Some(Glyph { x, y, w, h, pitch, bits: core::slice::from_raw_parts(gb.aj.as_ptr(), pitch * h as usize) })
        }
    }
}

pub unsafe fn text_out<D: Driver>(
    pso: *mut d::SURFOBJ, pstro: *mut d::STROBJ, pfo: *mut d::FONTOBJ, pco: *mut d::CLIPOBJ, pextra: *mut d::RECTL,
    popaque: *mut d::RECTL, pfore: *mut d::BRUSHOBJ, pback: *mut d::BRUSHOBJ, porg: *mut d::POINTL, mix: u32,
) -> i32 {
    let Some(p) = desk_of::<D>(pso, null_mut()) else { return 0 };
    let ok = d::EngTextOut(sub(p, pso), pstro, pfo, pco, pextra, popaque, pfore, pback, porg, mix);
    if ok == 0 {
        return ok;
    }
    let plat = (*p).plat.assume_init_mut();
    let mut bounds = rect(&(*pstro).rclBkGround);
    if !popaque.is_null() {
        bounds = bounds.union(&rect(&*popaque));
    }
    if let Some(bounds) = bounds.intersect(&plat.screen()) {
        let (fore, back) = (solid(pfore), if popaque.is_null() { Some(0) } else { solid(pback) });
        match (fore, back) {
            (Some(fore), Some(back)) if plat.chip.glyph_accel() && mix == MIX_COPY && pextra.is_null() && clip_holds(pco, bounds) => {
                if !popaque.is_null() {
                    plat.fill(rect(&*popaque), back);
                }
                d::STROBJ_vEnumStart(pstro);
                let mut g = Glyphs { pstro, bounds, batch: null_mut(), left: 0, more: true, bad: false };
                plat.text(fore, bounds, &mut g);
                if g.bad {
                    plat.touched(bounds);
                }
            }
            _ => touched_clip(p, pco, bounds),
        }
    }
    (*p).plat.assume_init_mut().flush();
    ok
}

/// The pixels a path can reach, in pixels, grown by `pad`.
unsafe fn path_rect(ppo: *mut d::PATHOBJ, pad: i32) -> Rect {
    let mut b: d::RECTFX = core::mem::zeroed();
    d::PATHOBJ_vGetBounds(ppo, &mut b);
    Rect::new((b.xLeft >> 4) - pad, (b.yTop >> 4) - pad, (b.xRight >> 4) + pad + 1, (b.yBottom >> 4) + pad + 1)
}

pub unsafe fn stroke_path<D: Driver>(
    pso: *mut d::SURFOBJ, ppo: *mut d::PATHOBJ, pco: *mut d::CLIPOBJ, pxo: *mut d::XFORMOBJ, pbo: *mut d::BRUSHOBJ,
    pbrush: *mut d::POINTL, pla: *mut d::LINEATTRS, mix: u32,
) -> i32 {
    let Some(p) = desk_of::<D>(pso, null_mut()) else { return 0 };
    let ok = d::EngStrokePath(sub(p, pso), ppo, pco, pxo, pbo, pbrush, pla, mix);
    if ok != 0 {
        // a geometric pen reaches as far as its width and joins say: the clip bounds are the cap
        let reach = if (*pla).fl & LA_GEOMETRIC != 0 { (*p).plat.assume_init_ref().screen() } else { path_rect(ppo, 8) };
        touched_clip(p, pco, reach);
        (*p).plat.assume_init_mut().flush();
    }
    ok
}

pub unsafe fn fill_path<D: Driver>(
    pso: *mut d::SURFOBJ, ppo: *mut d::PATHOBJ, pco: *mut d::CLIPOBJ, pbo: *mut d::BRUSHOBJ, pbrush: *mut d::POINTL, mix: u32, fl: u32,
) -> i32 {
    let Some(p) = desk_of::<D>(pso, null_mut()) else { return 0 };
    let ok = d::EngFillPath(sub(p, pso), ppo, pco, pbo, pbrush, mix, fl);
    if ok != 0 {
        touched_clip(p, pco, path_rect(ppo, 1));
        (*p).plat.assume_init_mut().flush();
    }
    ok
}

pub unsafe fn paint<D: Driver>(pso: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pbo: *mut d::BRUSHOBJ, pbrush: *mut d::POINTL, mix: u32) -> i32 {
    let Some(p) = desk_of::<D>(pso, null_mut()) else { return 0 };
    let ok = d::EngPaint(sub(p, pso), pco, pbo, pbrush, mix);
    if ok != 0 {
        let plat = (*p).plat.assume_init_mut();
        let all = plat.screen();
        match solid(pbo) {
            Some(color) if mix == MIX_COPY => clip_rects(pco, all, &mut |r| plat.fill(r, color)),
            _ => clip_rects(pco, all, &mut |r| plat.touched(r)),
        }
        plat.flush();
    }
    ok
}

/// GDI's pointer mask surface (the AND mask over the XOR mask) as a [`Pointer`]; None for a colour or oversize image.
unsafe fn pointer_image(mask: *mut d::SURFOBJ, color: *mut d::SURFOBJ) -> Option<Pointer> {
    if mask.is_null() || !color.is_null() {
        return None;
    }
    let m = &*mask;
    let (w, h) = (m.sizlBitmap.cx, m.sizlBitmap.cy / 2);
    if m.iBitmapFormat != d::BMF_1BPP || !(1..=32).contains(&w) || !(1..=32).contains(&h) {
        return None;
    }
    let row = |y: i32| {
        let p = (m.pvScan0 as *const u8).offset(y as isize * m.lDelta as isize);
        (0..4).fold(0u32, |v, i| v << 8 | if i < (w as usize + 7) / 8 { *p.add(i) as u32 } else { 0 })
    };
    // columns past the width are transparent: AND 1, XOR 0
    let keep = !0u32 << (32 - w);
    let mut ptr = Pointer { w: w as u32, h: h as u32, and: [!0; 32], xor: [0; 32] };
    for y in 0..h {
        ptr.and[y as usize] = row(y) & keep | !keep;
        ptr.xor[y as usize] = row(h + y) & keep;
    }
    Some(ptr)
}

pub unsafe fn set_pointer_shape<D: Driver>(
    pso: *mut d::SURFOBJ, mask: *mut d::SURFOBJ, color: *mut d::SURFOBJ, _pxlo: *mut d::XLATEOBJ, hotx: i32, hoty: i32, x: i32, y: i32,
    _prcl: *mut d::RECTL, fl: u32,
) -> u32 {
    let Some(p) = dev_of::<D>(pso, null_mut()) else { return d::SPS_DECLINE };
    let chip = &mut (*p).plat.assume_init_mut().chip;
    if mask.is_null() {
        chip.move_pointer(None);
        return d::SPS_DECLINE;
    }
    // an animated pointer is the engine's to step
    let img = if fl & (d::SPS_ANIMATESTART | d::SPS_ANIMATEUPDATE) != 0 { None } else { pointer_image(mask, color) };
    let at = (x != -1).then_some(Point { x, y });
    if chip.set_pointer(img.as_ref(), Point { x: hotx, y: hoty }, at) {
        d::SPS_ACCEPT_NOEXCLUDE
    } else {
        d::SPS_DECLINE
    }
}

pub unsafe fn move_pointer<D: Driver>(pso: *mut d::SURFOBJ, x: i32, y: i32, _prcl: *mut d::RECTL) {
    if let Some(p) = dev_of::<D>(pso, null_mut()) {
        (*p).plat.assume_init_mut().chip.move_pointer((x != -1).then_some(Point { x, y }));
    }
}

/// Exports the `Drv*` functions for one head and the table of them `DrvEnableDriver` returns.
#[macro_export]
macro_rules! gdi_driver {
    ($drv:ty) => {
        mod gdi_exports {
            use super::*;
            use $crate::nt::{self as g, d};

            #[no_mangle]
            pub unsafe extern "C" fn DrvEnablePDEV(
                dm: *mut d::DEVMODEW, _log: d::PWSTR, _cpat: u32, _pat: *mut d::HSURF, cjgi: u32, pgi: *mut u32, cjdi: u32,
                pdi: *mut d::DEVINFO, hdev: d::HDEV, _name: d::PWSTR, hdriver: d::HANDLE,
            ) -> d::DHPDEV {
                g::enable_pdev::<$drv>(dm, cjgi, pgi, cjdi, pdi, hdev, hdriver)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvCompletePDEV(dhpdev: d::DHPDEV, hdev: d::HDEV) {
                g::complete_pdev::<$drv>(dhpdev, hdev)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvDisablePDEV(dhpdev: d::DHPDEV) {
                g::disable_pdev::<$drv>(dhpdev)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvEnableSurface(dhpdev: d::DHPDEV) -> d::HSURF {
                g::enable_surface::<$drv>(dhpdev)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvDisableSurface(dhpdev: d::DHPDEV) {
                g::disable_surface::<$drv>(dhpdev)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvAssertMode(dhpdev: d::DHPDEV, enable: i32) -> i32 {
                g::assert_mode::<$drv>(dhpdev, enable)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvSetPalette(dhpdev: d::DHPDEV, ppalo: *mut d::PALOBJ, _fl: u32, start: u32, count: u32) -> i32 {
                g::set_palette::<$drv>(dhpdev, ppalo, start, count)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvGetModes(hdriver: d::HANDLE, cjsize: u32, pdm: *mut d::DEVMODEW) -> u32 {
                g::get_modes::<$drv>(hdriver, cjsize, pdm)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvEscape(
                pso: *mut d::SURFOBJ, esc: u32, cjin: u32, pin: *mut core::ffi::c_void, cjout: u32, pout: *mut core::ffi::c_void,
            ) -> u32 {
                g::escape::<$drv>(pso, esc, cjin, pin, cjout, pout)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvBitBlt(
                pt: *mut d::SURFOBJ, ps: *mut d::SURFOBJ, pm: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pxlo: *mut d::XLATEOBJ,
                prt: *mut d::RECTL, pps: *mut d::POINTL, ppm: *mut d::POINTL, pbo: *mut d::BRUSHOBJ, ppb: *mut d::POINTL, rop4: u32,
            ) -> i32 {
                g::bit_blt::<$drv>(pt, ps, pm, pco, pxlo, prt, pps, ppm, pbo, ppb, rop4)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvCopyBits(
                pd: *mut d::SURFOBJ, ps: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pxlo: *mut d::XLATEOBJ, prd: *mut d::RECTL,
                pps: *mut d::POINTL,
            ) -> i32 {
                g::copy_bits::<$drv>(pd, ps, pco, pxlo, prd, pps)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvTextOut(
                pso: *mut d::SURFOBJ, pstro: *mut d::STROBJ, pfo: *mut d::FONTOBJ, pco: *mut d::CLIPOBJ, pextra: *mut d::RECTL,
                popaque: *mut d::RECTL, pfore: *mut d::BRUSHOBJ, pback: *mut d::BRUSHOBJ, porg: *mut d::POINTL, mix: u32,
            ) -> i32 {
                g::text_out::<$drv>(pso, pstro, pfo, pco, pextra, popaque, pfore, pback, porg, mix)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvStrokePath(
                pso: *mut d::SURFOBJ, ppo: *mut d::PATHOBJ, pco: *mut d::CLIPOBJ, pxo: *mut d::XFORMOBJ, pbo: *mut d::BRUSHOBJ,
                pbrush: *mut d::POINTL, pla: *mut d::LINEATTRS, mix: u32,
            ) -> i32 {
                g::stroke_path::<$drv>(pso, ppo, pco, pxo, pbo, pbrush, pla, mix)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvFillPath(
                pso: *mut d::SURFOBJ, ppo: *mut d::PATHOBJ, pco: *mut d::CLIPOBJ, pbo: *mut d::BRUSHOBJ, pbrush: *mut d::POINTL,
                mix: u32, fl: u32,
            ) -> i32 {
                g::fill_path::<$drv>(pso, ppo, pco, pbo, pbrush, mix, fl)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvPaint(
                pso: *mut d::SURFOBJ, pco: *mut d::CLIPOBJ, pbo: *mut d::BRUSHOBJ, pbrush: *mut d::POINTL, mix: u32,
            ) -> i32 {
                g::paint::<$drv>(pso, pco, pbo, pbrush, mix)
            }

            #[no_mangle]
            pub unsafe extern "C" fn DrvSetPointerShape(
                pso: *mut d::SURFOBJ, mask: *mut d::SURFOBJ, color: *mut d::SURFOBJ, pxlo: *mut d::XLATEOBJ, hotx: i32, hoty: i32,
                x: i32, y: i32, prcl: *mut d::RECTL, fl: u32,
            ) -> u32 {
                g::set_pointer_shape::<$drv>(pso, mask, color, pxlo, hotx, hoty, x, y, prcl, fl)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvMovePointer(pso: *mut d::SURFOBJ, x: i32, y: i32, prcl: *mut d::RECTL) {
                g::move_pointer::<$drv>(pso, x, y, prcl)
            }

            #[no_mangle]
            pub unsafe extern "C" fn DrvDescribePixelFormat(dhpdev: d::DHPDEV, i: i32, cj: u32, out: *mut core::ffi::c_void) -> i32 {
                g::describe_pixel_format::<$drv>(dhpdev, i, cj, out)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvSetPixelFormat(pso: *mut d::SURFOBJ, i: i32, hwnd: *mut core::ffi::c_void) -> i32 {
                g::set_pixel_format::<$drv>(pso, i, hwnd)
            }
            #[no_mangle]
            pub unsafe extern "C" fn DrvSwapBuffers(pso: *mut d::SURFOBJ, pwo: *mut core::ffi::c_void) -> i32 {
                g::swap_buffers::<$drv>(pso, pwo)
            }

            macro_rules! f {
                ($idx:expr, $f:ident) => {
                    d::DRVFN { iFunc: $idx, pfn: Some(core::mem::transmute::<*const (), unsafe extern "C" fn() -> i32>($f as *const ())) }
                };
            }
            const NFN: usize = 20;
            // non-zero, so the table lands in .data: a zero-filled static is .bss, which the image check refuses
            static mut FNS: [d::DRVFN; NFN] = [d::DRVFN { iFunc: u32::MAX, pfn: None }; NFN];

            #[no_mangle]
            pub unsafe extern "C" fn DrvEnableDriver(_ver: u32, cj: u32, pded: *mut d::DRVENABLEDATA) -> i32 {
                let t = [
                    f!(d::INDEX_DrvEnablePDEV, DrvEnablePDEV),
                    f!(d::INDEX_DrvCompletePDEV, DrvCompletePDEV),
                    f!(d::INDEX_DrvDisablePDEV, DrvDisablePDEV),
                    f!(d::INDEX_DrvEnableSurface, DrvEnableSurface),
                    f!(d::INDEX_DrvDisableSurface, DrvDisableSurface),
                    f!(d::INDEX_DrvAssertMode, DrvAssertMode),
                    f!(d::INDEX_DrvSetPalette, DrvSetPalette),
                    f!(d::INDEX_DrvGetModes, DrvGetModes),
                    f!(d::INDEX_DrvEscape, DrvEscape),
                    f!(d::INDEX_DrvBitBlt, DrvBitBlt),
                    f!(d::INDEX_DrvCopyBits, DrvCopyBits),
                    f!(d::INDEX_DrvTextOut, DrvTextOut),
                    f!(d::INDEX_DrvStrokePath, DrvStrokePath),
                    f!(d::INDEX_DrvFillPath, DrvFillPath),
                    f!(d::INDEX_DrvPaint, DrvPaint),
                    f!(d::INDEX_DrvSetPointerShape, DrvSetPointerShape),
                    f!(d::INDEX_DrvMovePointer, DrvMovePointer),
                    f!(d::INDEX_DrvDescribePixelFormat, DrvDescribePixelFormat),
                    f!(d::INDEX_DrvSetPixelFormat, DrvSetPixelFormat),
                    f!(d::INDEX_DrvSwapBuffers, DrvSwapBuffers),
                ];
                let fns = &mut *core::ptr::addr_of_mut!(FNS);
                fns.copy_from_slice(&t);
                // a head without OpenGL does not list the pixel format and swap entries, so `opengl32` sees no device format
                let n = if <$drv as g::Driver>::GL { NFN } else { NFN - 3 };
                let o = pded as *mut u32;
                if cj >= 12 {
                    *o.add(2) = fns.as_mut_ptr() as u32;
                }
                if cj >= 8 {
                    *o.add(1) = n as u32;
                }
                if cj >= 4 {
                    *o = d::DDI_DRIVER_VERSION;
                }
                1
            }
        }
    };
}
