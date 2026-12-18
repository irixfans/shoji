//! What the client needs of Windows: questions and transfers on a kernel wave device, and the constants of its control codes.

use crate::wave::WaveHdr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Out,
    In,
}

/// `CTL_CODE(FILE_DEVICE_SOUND, function, METHOD_BUFFERED, access)` of `ntddwave.h`: read access for 1, 3, 7 and 8, write access for the rest.
const fn ctl(func: u32, write: bool) -> u32 {
    0x1d << 16 | (if write { 2 } else { 1 }) << 14 | func << 2
}
pub const QUERY_FORMAT: u32 = ctl(1, false);
pub const SET_FORMAT: u32 = ctl(2, true);
pub const GET_CAPABILITIES: u32 = ctl(3, false);
pub const SET_STATE: u32 = ctl(4, true);
pub const GET_POSITION: u32 = ctl(6, true);
pub const SET_VOLUME: u32 = ctl(7, false);
pub const GET_VOLUME: u32 = ctl(8, false);
/// The O2 driver's own codes, in the range `ntddsnd.h` leaves to drivers (function 0x800 and up): the second output's volume on the wave-out device
/// (same 8 bytes as `SET_VOLUME`) and the recording input on the wave-in device (one `DWORD`, an index into the mixer's sources). Read access, as
/// the volume codes: a question handle may use them.
pub const SET_VOLUME2: u32 = ctl(0x800, false);
pub const GET_VOLUME2: u32 = ctl(0x801, false);
pub const SET_SOURCE: u32 = ctl(0x802, false);
pub const GET_SOURCE: u32 = ctl(0x803, false);

pub const WAVE_DD_STOP: u32 = 1;
pub const WAVE_DD_PLAY: u32 = 2;
pub const WAVE_DD_RECORD: u32 = 3;
pub const WAVE_DD_RESET: u32 = 4;

pub const ERROR_FILE_NOT_FOUND: u32 = 2;
pub const ERROR_PATH_NOT_FOUND: u32 = 3;
pub const ERROR_ACCESS_DENIED: u32 = 5;
pub const ERROR_SHARING_VIOLATION: u32 = 32;
pub const ERROR_NOT_SUPPORTED: u32 = 50;
pub const ERROR_BUSY: u32 = 170;

/// What `DriverCallback` needs to reach the program that opened a device: the open descriptor's callback, the open flags
/// (their top bits say what kind of callback it is), the `HWAVE` and the program's own instance word.
#[derive(Clone, Copy, Default)]
pub struct Cb {
    pub callback: u32,
    pub flags: u32,
    pub hwave: u32,
    pub instance: u32,
}

/// One open wave device, which `winmm` knows as the `dwUser` of every call after the open.
#[repr(C)]
pub struct Client {
    pub dir: Dir,
    pub dev: u32,
    /// the file handle, owned by the `Sys`
    pub handle: usize,
    pub cb: Cb,
    /// transfers issued and not yet completed; changed only through `Sys::adjust`
    pub pending: u32,
}

pub trait Sys {
    /// Whether `\\.\WaveOut<dev>` (or `WaveIn`) opens for read.
    fn probe(&mut self, dir: Dir, dev: u32) -> bool;
    /// One question: opens the device for read, makes one control call and closes it. `Ok` carries the bytes returned, `Err` the Win32 error.
    fn ask(&mut self, dir: Dir, dev: u32, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32>;
    /// Zeroed memory for a [`Client`], null when there is none.
    fn alloc(&mut self) -> *mut Client;
    fn free(&mut self, c: *mut Client);
    /// Opens the device of `c` for transfers (read and write access, overlapped) and sets `c.handle`.
    fn open(&mut self, c: &mut Client) -> Result<(), u32>;
    /// A control call on the open handle, finished when it returns.
    fn control(&mut self, c: &Client, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32>;
    fn close(&mut self, c: &mut Client);
    /// Starts a write (out) or read (in) of the header's buffer. Its completion reaches `wave::finish` from another thread.
    fn transfer(&mut self, c: &Client, hdr: *mut WaveHdr) -> Result<(), u32>;
    /// An interlocked add: the completion thread changes `pending` while the program's thread reads it.
    fn adjust(&mut self, counter: *mut u32, delta: i32);
    /// `DriverCallback`: tells the program a message of its device.
    fn notify(&mut self, cb: Cb, msg: u32, param: usize);
    fn sleep(&mut self, ms: u32);
    /// An open was refused as 'in use' with this Win32 error; a trace build records it, as the message's result alone does not say which error it was.
    fn refused(&mut self, _dir: Dir, _dev: u32, _err: u32) {}
}
