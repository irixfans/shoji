//! Converts `.vfo` video-format files into the registry value `odsy.sys` reads its modes from. The structure's word layout is the
//! one the X module's builder fills (odsy `devices/display/README.md`, "The 320-byte structure builder in the X module"); the value
//! format and the refusals are `odsy::timing`'s, so a file the miniport would refuse is refused here, with the reason.
use file_core::sdb::{Sdb, SdbError, Value};
use odsy::timing::{at, flag, Modes, Refusal, MAGIC, MAX_MODES, RECORD_LEN, VERSION};
use std::fmt;

#[derive(Debug, PartialEq)]
pub enum Error {
    Sdb(SdbError),
    /// A symbol the structure takes a word from is not in the file.
    Missing(&'static str),
    Type(&'static str),
    Refused(Refusal),
    TooMany,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Sdb(e) => write!(f, "not a readable .vfo container ({e:?})"),
            Error::Missing(n) => write!(f, "symbol {n} is missing"),
            Error::Type(n) => write!(f, "symbol {n} has an unexpected type"),
            Error::Refused(r) => write!(f, "{}", refusal(r)),
            Error::TooMany => write!(f, "more than {MAX_MODES} modes; name fewer files"),
        }
    }
}

fn refusal(r: &Refusal) -> String {
    match r {
        Refusal::Table => "a frame or line table is empty, too long for the board's area, or the frame table does not end in (0, 0)".into(),
        Refusal::UnknownWord(o) => format!("structure word at byte {o} is not zero and no source says what it means"),
        Refusal::Flags(f) => format!("format flags {f:#x} (dual-head or an unpublished bit) are not supported"),
        Refusal::FullScreenStereo => "full-screen stereo is not supported (the format reader refuses it in modes the pages do not name)".into(),
        Refusal::ExternalSync => "external-sync form is not supported".into(),
        Refusal::Genlock => "genlock enable is not supported".into(),
        Refusal::Size => "size is zero or larger than the 1280 x 1024 the surfaces are sized for".into(),
        other => format!("refused: {other:?}"),
    }
}

/// One converted mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub name: String,
    pub hz: u32,
    pub record: [u8; RECORD_LEN],
    pub frame: Vec<u16>,
    pub line: Vec<u16>,
}

impl Mode {
    pub fn width(&self) -> u32 {
        word(&self.record, at::WIDTH)
    }

    pub fn height(&self) -> u32 {
        word(&self.record, at::HEIGHT)
    }
}

fn word(r: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([r[off], r[off + 1], r[off + 2], r[off + 3]])
}

/// The structure from one file. Words left zero here are the ones the builder never stores, the board record's (172, 184, 252), and the genlock forms (220, 224, 236 to 248 with the
/// screen record's word 136 clear).
pub fn convert(data: &[u8]) -> Result<Mode, Error> {
    let sdb = Sdb::open(data).map_err(Error::Sdb)?;
    let err = |name, e| match e {
        SdbError::NotFound => Error::Missing(name),
        SdbError::WrongType => Error::Type(name),
        e => Error::Sdb(e),
    };
    let int = |name: &'static str| sdb.int(name).map(|v| v as u32).map_err(|e| err(name, e));
    let double = |name: &'static str| sdb.double(name).map_err(|e| err(name, e));
    // the flag symbols are bools in some files and ints in others
    let truth = |name: &'static str| match sdb.bool(name) {
        Ok(v) => Ok(v),
        Err(SdbError::WrongType) => sdb.int(name).map(|v| v != 0).map_err(|e| err(name, e)),
        Err(e) => Err(err(name, e)),
    };
    let table = |name: &'static str| -> Result<Vec<u16>, Error> {
        let s = sdb.get(name).map_err(|e| err(name, e))?;
        if s.count == 0 {
            return Err(Error::Type(name));
        }
        sdb.elements(&s)
            .map_err(Error::Sdb)?
            .map(|v| match v.map_err(Error::Sdb)? {
                Value::UShort(x) => Ok(x),
                _ => Err(Error::Type(name)),
            })
            .collect()
    };

    let frame = table("FrameTab")?;
    let line = table("LineSeqTab")?;
    let mut r = [0u8; RECORD_LEN];
    let mut put = |off: usize, v: u32| r[off..off + 4].copy_from_slice(&v.to_be_bytes());
    put(at::FRAME_LEN, frame.len() as u32);
    put(at::LINE_LEN, line.len() as u32);
    put(at::VTG_CONTROL, int("ODY_VTG_Control")?);
    put(at::VTG_INIT, int("ODY_VTG_InitState")?);
    put(at::VTG_CHAN_EN, int("ODY_VTG_ChanEn")?);
    // words 40 to 76, then the clamp and the lock word at 80 and 84: the twelve the loader sends to 0x27c0 to 0x27cb
    let gen_names: [&'static str; 10] = [
        "ODY_GEN_lPFD", "ODY_GEN_hPFD", "ODY_GEN_lPFD_HI", "ODY_GEN_hPFD_HI", "ODY_GEN_lPFD_LO", "ODY_GEN_hPFD_LO", "ODY_GEN_lPSD", "ODY_GEN_hPSD",
        "ODY_GEN_lHMASK", "ODY_GEN_hHMASK",
    ];
    for (i, n) in gen_names.into_iter().enumerate() {
        put(at::GENLOCK + 4 * i, int(n)?);
    }
    put(at::GENLOCK + 40, int("ODY_GEN_BP_CLAMP")?);
    put(at::GENLOCK + 44, int("ODY_GENLOCK")?);
    put(at::GENLOCK_CONTROL, int("ODY_GEN_CONTROL")? | int("GEN_Control_mask")?);
    for (i, n) in ["ODY_PLL_DPAControl", "ODY_PLL_DPAOffset", "ODY_PLL_FdBkDiv0", "ODY_PLL_FdBkDiv1", "ODY_PLL_InputControl", "ODY_PLL_LoopControl", "ODY_PLL_Osc_Div", "ODY_PLL_OutputEnables"].into_iter().enumerate() {
        put(at::CLOCK_A + 4 * i, int(n)?);
    }
    for (i, n) in ["ODY_AMI_PLL_0x0", "ODY_AMI_PLL_0x1", "ODY_AMI_PLL_0x2", "ODY_AMI_PLL_0x3", "ODY_AMI_PLL_0x4", "ODY_AMI_PLL_0x5", "ODY_AMI_PLL_0x6", "ODY_AMI_PLL_0x7"].into_iter().enumerate() {
        put(at::CLOCK_B + 4 * i, int(n)?);
    }
    put(at::DAC_CONTROL, int("ODY_DAC_Cntrl")?);
    put(at::DATA_PATH, int("ODY_DP_Cntrl")?);
    put(at::SM_CONTROL, int("ODY_SM_Cntrl")?);
    put(at::WIDTH, int("ActivePixelsPerLine")?);
    put(at::HEIGHT, int("FrameBufferHeight")?);
    let flags = [("FormatInfo_Interlaced", flag::INTERLACED), ("FormatInfo_Stereo", flag::STEREO), ("FormatInfo_FullScreenStereo", flag::FULL_SCREEN_STEREO), ("FormatInfo_DualHead", flag::DUAL_HEAD), ("FormatInfo_FieldSequential", flag::FIELD_SEQUENTIAL)];
    let mut fl = 0;
    for (n, bit) in flags {
        if truth(n)? {
            fl |= bit;
        }
    }
    put(at::FLAGS, fl);
    put(at::DCB_CLOCK, int("ODY_DCBClockSpeed")?);
    put(at::DDC_CLOCK, int("ODY_DDCClockSpeed")?);
    put(at::I2C_CLOCK, int("ODY_I2CClockSpeed")?);
    for (i, n) in ["GEN_AMI_REG1", "GEN_AMI_REG2", "GEN_AMI_REG5", "GEN_AMI_REG6"].into_iter().enumerate() {
        put(236 + 4 * i, int(n)?);
    }
    // the digital-output words (README, builder table): halved porches and active width, the total in two fields, two constants
    put(264, if int("TTL_Sync")? == 3 { 240 } else { 0 });
    for (i, n) in ["DCDHorizontalFrontPorch", "DCDHorizontalSync", "DCDHorizontalBackPorch", "ActivePixelsPerLine"].into_iter().enumerate() {
        put(268 + 4 * i, int(n)? / 2);
    }
    put(288, 64);
    let total = int("DCDTotalPixelsPerLine")?;
    put(296, total & 0xff);
    put(300, (total >> 8) & 0x3f);
    put(308, 142);
    // the achieved pixel clock is a double, which the builder's scalar getter stores whole (inferred; the loader never reads it)
    let hz_clock = double("AchievedFrequency")?;
    // words 260, 292 and 304 follow from the pixel clock in MHz as the loader computes them
    let dcd = odsy::timing::dcd::words(hz_clock);
    put(260, dcd.w260);
    put(292, dcd.w292);
    put(304, dcd.w304);
    r[192..200].copy_from_slice(&hz_clock.to_be_bytes());

    let hz = double("FramesPerSecond")?.round() as u32;
    let name = sdb.string("FormatName").map(|s| s.trim().to_string()).unwrap_or_default();
    let mode = Mode { name, hz, record: r, frame, line };
    verify(&mode)?;
    Ok(mode)
}

/// Runs the miniport's own checks over the mode as it would be stored.
fn verify(m: &Mode) -> Result<(), Error> {
    let mut v = header(1);
    entry(&mut v, m);
    let modes = Modes::parse(&v).map_err(Error::Refused)?;
    modes.get(0).and_then(|e| e.check()).map_err(Error::Refused)
}

fn header(count: u32) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.extend_from_slice(&VERSION.to_le_bytes());
    v.extend_from_slice(&count.to_le_bytes());
    v
}

fn entry(out: &mut Vec<u8>, m: &Mode) {
    for v in [m.hz, m.frame.len() as u32, m.line.len() as u32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&m.record);
    for t in [&m.frame, &m.line] {
        t.iter().for_each(|e| out.extend_from_slice(&e.to_le_bytes()));
        out.resize(out.len().next_multiple_of(4), 0);
    }
}

/// The registry value for `modes`.
pub fn blob(modes: &[Mode]) -> Result<Vec<u8>, Error> {
    if modes.len() > MAX_MODES {
        return Err(Error::TooMany);
    }
    let mut v = header(modes.len() as u32);
    modes.iter().for_each(|m| entry(&mut v, m));
    Ok(v)
}

/// What a run over several files produced.
pub struct Outcome {
    pub value: Option<Vec<u8>>,
    /// One line a file, for stderr.
    pub report: Vec<String>,
    /// Whether every file converted.
    pub all_ok: bool,
}

/// The registry key `odsy.sys` reads `OdsyModes` from: its service's `Device0` key.
const SERVICE_KEY: &str = "SYSTEM\\CurrentControlSet\\Services\\odsy\\Device0";

/// An INF that writes `value` as the `OdsyModes` REG_BINARY value, for the OEM tree to run from `CMDLINES.TXT` like the bench INF
/// (`rundll32 setupapi,InstallHinfSection DefaultInstall 128 .\\ODSYMODE.INF`). The bytes are continued over lines of 32 so none
/// is long; whether setup takes a value this size in this form is unprobed.
pub fn inf(value: &[u8]) -> String {
    let mut s = String::from(
        "; Written by tools/odsy-modes from the user's .vfo files. Run from CMDLINES.TXT.\n[Version]\nSignature = \"$Windows NT$\"\n\n[DefaultInstall]\nAddReg = OdsyModes.AddReg\n\n[OdsyModes.AddReg]\n",
    );
    s.push_str(&format!("HKLM,\"{SERVICE_KEY}\",OdsyModes,0x00000001"));
    for chunk in value.chunks(32) {
        s.push_str(",\\\n  ");
        s.push_str(&chunk.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(","));
    }
    s.push('\n');
    s
}

pub fn run(files: &[(String, Vec<u8>)]) -> Outcome {
    let mut modes = Vec::new();
    let mut report = Vec::new();
    for (path, data) in files {
        match convert(data) {
            Ok(m) => {
                report.push(format!("ok      {path}: {} x {} at {} Hz  {}", m.width(), m.height(), m.hz, m.name));
                modes.push(m);
            }
            Err(e) => report.push(format!("refused {path}: {e}")),
        }
    }
    let all_ok = modes.len() == files.len();
    let value = if modes.is_empty() {
        None
    } else {
        match blob(&modes) {
            Ok(v) => Some(v),
            Err(e) => {
                report.push(format!("error: {e}"));
                None
            }
        }
    };
    Outcome { value, report, all_ok }
}

#[cfg(test)]
mod tests;
