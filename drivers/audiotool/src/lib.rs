//! audiotool.exe: `audiotool mix LEFT RIGHT` sets the master volume through the mixer API (winmm, the `mixer` driver, then the wave device),
//! reads it back through the mixer and `waveOutGetVolume`, and writes what each call answered to `D:\audiotool.txt` for the host to read from
//! the disk image. LEFT and RIGHT are decimal, 0 to 65535. A mixer with more than the speakers (the O2's: a second output and a recording
//! destination with a source selector) is walked as well: its destinations and sources, the second output's volume, and the recording source
//! set to the microphone and back to the line input.
//!
//! `audiotool rec RATE` records about three seconds of 16-bit stereo from the first wave-in device through winmm and writes `D:\rec.wav`, with what each
//! call answered in `D:\audiorec.txt`. `audiotool rec RATE play` is the same run for a recording made while the guest plays (the caller starts the
//! playback first): `D:\recplay.wav` and `D:\audiorecplay.txt`.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use sgiaudio::mixer::abi::{CapsW, ControlW, Details, LineControls, LineW};
use sgiaudio::mixer::{COMPONENT_DST_LINE, COMPONENT_DST_SPEAKERS, COMPONENT_DST_WAVEIN, CONTROL_MUX, CONTROL_VOLUME, DETAILS_LEN, LINECONTROLS_LEN};

type Handle = *mut c_void;

extern "system" {
    fn GetCommandLineA() -> *const u8;
    fn ExitProcess(code: u32) -> !;
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn WriteFile(h: Handle, data: *const u8, len: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn mixerGetNumDevs() -> u32;
    fn mixerOpen(hmx: *mut Handle, id: u32, callback: u32, instance: u32, flags: u32) -> u32;
    fn mixerClose(hmx: Handle) -> u32;
    fn mixerGetDevCapsW(id: u32, caps: *mut CapsW, size: u32) -> u32;
    fn mixerGetLineInfoW(h: Handle, line: *mut LineW, flags: u32) -> u32;
    fn mixerGetLineControlsW(h: Handle, lc: *mut LineControls, flags: u32) -> u32;
    fn mixerGetControlDetailsW(h: Handle, d: *mut Details, flags: u32) -> u32;
    fn mixerSetControlDetails(h: Handle, d: *mut Details, flags: u32) -> u32;
    fn waveOutGetNumDevs() -> u32;
    fn waveOutOpen(h: *mut Handle, id: u32, format: *const u8, callback: u32, instance: u32, flags: u32) -> u32;
    fn waveOutPrepareHeader(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutUnprepareHeader(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutWrite(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveOutReset(h: Handle) -> u32;
    fn waveOutClose(h: Handle) -> u32;
    fn waveInGetNumDevs() -> u32;
    fn waveInOpen(h: *mut Handle, id: u32, format: *const u8, callback: u32, instance: u32, flags: u32) -> u32;
    fn waveInPrepareHeader(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveInUnprepareHeader(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveInAddBuffer(h: Handle, hdr: *mut WaveHdr, size: u32) -> u32;
    fn waveInStart(h: Handle) -> u32;
    fn waveInStop(h: Handle) -> u32;
    fn waveInReset(h: Handle) -> u32;
    fn waveInClose(h: Handle) -> u32;
    fn VirtualAlloc(addr: *mut c_void, size: u32, ty: u32, protect: u32) -> *mut c_void;
    fn Sleep(ms: u32);
    fn GetTickCount() -> u32;
    fn waveOutGetVolume(h: Handle, volume: *mut u32) -> u32;
}

/// `WAVEHDR`
#[repr(C)]
struct WaveHdr {
    data: *mut u8,
    length: u32,
    recorded: u32,
    user: u32,
    flags: u32,
    loops: u32,
    next: *mut WaveHdr,
    reserved: u32,
}

const WHDR_DONE: u32 = 1;
const BUFFERS: usize = 16;
const BUFFER_BYTES: u32 = 16384;
/// The tone `rec ... play` plays while it records: 48 kHz stereo, `PLAY_BUFFERS` of `PLAY_BYTES` queued and each queued again as it finishes.
const PLAY_BUFFERS: usize = 8;
const PLAY_BYTES: u32 = 65536;
const MEM_COMMIT_RESERVE: u32 = 0x3000;
const PAGE_READWRITE: u32 = 4;

const MIXER_OBJECTF_HMIXER: u32 = 0x8000_0000;
const GETLINEINFOF_DESTINATION: u32 = 0;
const GETLINEINFOF_SOURCE: u32 = 1;
const GETLINEINFOF_COMPONENTTYPE: u32 = 3;
const GETLINECONTROLSF_ONEBYTYPE: u32 = 2;
const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;

/// The text the program writes: a line a call, each with the call's return code and what it gave back.
struct Log {
    buf: [u8; 4096],
    n: usize,
}

impl Log {
    fn s(&mut self, s: &str) -> &mut Self {
        for b in s.bytes() {
            if self.n < self.buf.len() {
                self.buf[self.n] = b;
                self.n += 1;
            }
        }
        self
    }

    fn hex(&mut self, v: u32) -> &mut Self {
        for i in (0..8).rev() {
            let d = (v >> (4 * i)) & 15;
            self.s(if d < 10 { ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][d as usize] } else { ["a", "b", "c", "d", "e", "f"][d as usize - 10] });
        }
        self
    }

    /// `D:\audiotool.txt` for `mix`, `D:\audiorec.txt` for `rec`.
    fn flush(&self, name: &[u8]) {
        unsafe { write_file(name, &[&self.buf[..self.n]]) }
    }
}

unsafe fn write_file(name: &[u8], parts: &[&[u8]]) {
    let h = CreateFileA(name.as_ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut());
    if h as isize != -1 {
        for p in parts {
            let mut w = 0u32;
            WriteFile(h, p.as_ptr(), p.len() as u32, &mut w, null_mut());
        }
        CloseHandle(h);
    }
}

/// The words of the command line, the program's own name first.
unsafe fn args(out: &mut [[u8; 16]; 5]) -> usize {
    let mut p = GetCommandLineA();
    let (mut n, mut at, mut quoted) = (0usize, 0usize, false);
    let mut in_word = false;
    while *p != 0 {
        let c = *p;
        if c == b'"' {
            quoted = !quoted;
        } else if c == b' ' && !quoted {
            if in_word {
                n += 1;
                at = 0;
                in_word = false;
            }
        } else if n < out.len() {
            if at < 15 {
                out[n][at] = c;
                at += 1;
            }
            in_word = true;
        }
        p = p.add(1);
    }
    if in_word {
        n += 1;
    }
    n
}

fn number(w: &[u8; 16]) -> u32 {
    w.iter().take_while(|c| c.is_ascii_digit()).fold(0u32, |a, c| a * 10 + (c - b'0') as u32)
}

unsafe fn mix(log: &mut Log, left: u32, right: u32) {
    log.s("mixer devices ").hex(mixerGetNumDevs()).s("\r\nwave out devices ").hex(waveOutGetNumDevs()).s("\r\n");
    let mut hmx: Handle = null_mut();
    let rc = mixerOpen(&mut hmx, 0, 0, 0, 0);
    log.s("mixerOpen ").hex(rc).s("\r\n");
    if rc != 0 {
        return;
    }
    let mut caps: CapsW = core::mem::zeroed();
    let rc = mixerGetDevCapsW(0, &mut caps, 80);
    log.s("mixerGetDevCaps ").hex(rc).s(" destinations ").hex(caps.dests).s("\r\n");
    let mut line: LineW = core::mem::zeroed();
    line.size = 280;
    line.component = COMPONENT_DST_SPEAKERS;
    let rc = mixerGetLineInfoW(hmx, &mut line, MIXER_OBJECTF_HMIXER | GETLINEINFOF_COMPONENTTYPE);
    log.s("mixerGetLineInfo ").hex(rc).s(" line ").hex(line.id).s(" channels ").hex(line.channels).s(" controls ").hex(line.controls).s("\r\n");
    let mut ctl: ControlW = core::mem::zeroed();
    let mut lc = LineControls { size: LINECONTROLS_LEN as u32, line: line.id, id_or_type: CONTROL_VOLUME, count: 1, each: 228, controls: &mut ctl };
    let rc = mixerGetLineControlsW(hmx, &mut lc, MIXER_OBJECTF_HMIXER | GETLINECONTROLSF_ONEBYTYPE);
    log.s("mixerGetLineControls ").hex(rc).s(" control ").hex(ctl.id).s(" type ").hex(ctl.ty).s(" max ").hex(ctl.bounds[1]).s("\r\n");
    // the API reads and writes `v` through the pointer in `d`, which the compiler cannot follow
    let mut v = [0u32; 2];
    let vp = v.as_mut_ptr();
    let rd = |i: usize| core::ptr::read_volatile(vp.add(i));
    let wr = |l: u32, r: u32| {
        core::ptr::write_volatile(vp, l);
        core::ptr::write_volatile(vp.add(1), r);
    };
    let mut d = Details { size: DETAILS_LEN as u32, id: ctl.id, channels: 2, items: 0, each: 4, values: vp };
    let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
    log.s("get volume ").hex(rc).s(" left ").hex(rd(0)).s(" right ").hex(rd(1)).s("\r\n");
    wr(left, right);
    let rc = mixerSetControlDetails(hmx, &mut d, MIXER_OBJECTF_HMIXER);
    log.s("set volume ").hex(rc).s(" left ").hex(left).s(" right ").hex(right).s("\r\n");
    wr(0, 0);
    let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
    log.s("get volume ").hex(rc).s(" left ").hex(rd(0)).s(" right ").hex(rd(1)).s("\r\n");
    // what a program that asks for one channel of a two-channel control (sndvol32 does) is told
    wr(0xdead, 0xbeef);
    d.channels = 1;
    let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
    log.s("get volume, one channel ").hex(rc).s(" value ").hex(rd(0)).s("\r\n");
    d.channels = 2;
    if caps.dests > 1 {
        mix_extras(log, hmx, caps.dests);
    }
    let mut wv = 0u32;
    let rc = waveOutGetVolume(null_mut(), &mut wv);
    log.s("waveOutGetVolume ").hex(rc).s(" ").hex(wv).s("\r\n");
    mixerClose(hmx);
}

/// One line of the mixer by destination (and source when `source` is set), logged as `what`; `None` when the mixer refuses it.
unsafe fn log_line(log: &mut Log, hmx: Handle, what: &str, dest: u32, source: Option<u32>) -> Option<LineW> {
    let mut line: LineW = core::mem::zeroed();
    line.size = 280;
    line.dest = dest;
    line.source = source.unwrap_or(0);
    let flags = if source.is_some() { GETLINEINFOF_SOURCE } else { GETLINEINFOF_DESTINATION };
    let rc = mixerGetLineInfoW(hmx, &mut line, MIXER_OBJECTF_HMIXER | flags);
    log.s(what).s(" ").hex(dest).s(" ").hex(source.unwrap_or(0)).s(" rc ").hex(rc);
    if rc != 0 {
        log.s("\r\n");
        return None;
    }
    log.s(" line ").hex(line.id).s(" component ").hex(line.component).s(" controls ").hex(line.controls).s(" connections ").hex(line.connections).s("\r\n");
    Some(line)
}

/// The control of `ty` on `line`, if the mixer has one.
unsafe fn control_of(hmx: Handle, line: u32, ty: u32) -> Option<ControlW> {
    let mut ctl: ControlW = core::mem::zeroed();
    let mut lc = LineControls { size: LINECONTROLS_LEN as u32, line, id_or_type: ty, count: 1, each: 228, controls: &mut ctl };
    (mixerGetLineControlsW(hmx, &mut lc, MIXER_OBJECTF_HMIXER | GETLINECONTROLSF_ONEBYTYPE) == 0).then_some(ctl)
}

/// A mixer with a second output and a recording destination: every destination and source, the second output's volume read, set and read back
/// (the speakers' volume is read after, to show it did not move), and the recording source set to the microphone, to the line input and read
/// back each time.
unsafe fn mix_extras(log: &mut Log, hmx: Handle, dests: u32) {
    let mut found = [None::<u32>; 2];
    for d in 1..dests {
        let Some(l) = log_line(log, hmx, "destination", d, None) else { continue };
        if l.component == COMPONENT_DST_LINE {
            found[0] = Some(l.id);
        }
        if l.component == COMPONENT_DST_WAVEIN {
            found[1] = Some(l.id);
            for s in 0..l.connections {
                log_line(log, hmx, "source", d, Some(s));
            }
        }
    }
    let mut v = [0u32; 2];
    let vp = v.as_mut_ptr();
    let rd = |i: usize| core::ptr::read_volatile(vp.add(i));
    let wr = |l: u32, r: u32| {
        core::ptr::write_volatile(vp, l);
        core::ptr::write_volatile(vp.add(1), r);
    };
    if let Some(ctl) = found[0].and_then(|l| control_of(hmx, l, CONTROL_VOLUME)) {
        let mut d = Details { size: DETAILS_LEN as u32, id: ctl.id, channels: 2, items: 0, each: 4, values: vp };
        wr(0, 0);
        let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
        log.s("line out 2 get ").hex(rc).s(" left ").hex(rd(0)).s(" right ").hex(rd(1)).s("\r\n");
        wr(0x6000, 0x2000);
        let rc = mixerSetControlDetails(hmx, &mut d, MIXER_OBJECTF_HMIXER);
        log.s("line out 2 set ").hex(rc).s("\r\n");
        wr(0, 0);
        let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
        log.s("line out 2 get ").hex(rc).s(" left ").hex(rd(0)).s(" right ").hex(rd(1)).s("\r\n");
        if let Some(sp) = control_of(hmx, 0, CONTROL_VOLUME) {
            d.id = sp.id;
            wr(0, 0);
            let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
            log.s("speaker get ").hex(rc).s(" left ").hex(rd(0)).s(" right ").hex(rd(1)).s("\r\n");
        }
    }
    if let Some(ctl) = found[1].and_then(|l| control_of(hmx, l, CONTROL_MUX)) {
        log.s("record source control ").hex(ctl.id).s(" type ").hex(ctl.ty).s(" items ").hex(ctl.multiple).s("\r\n");
        let mut d = Details { size: DETAILS_LEN as u32, id: ctl.id, channels: 1, items: 2, each: 4, values: vp };
        for (what, pick) in [("get", None), ("microphone", Some((0, 1))), ("line in", Some((1, 0)))] {
            if let Some((l, r)) = pick {
                wr(l, r);
                let rc = mixerSetControlDetails(hmx, &mut d, MIXER_OBJECTF_HMIXER);
                log.s("record source set ").s(what).s(" ").hex(rc).s("\r\n");
            }
            wr(0xdead, 0xbeef);
            let rc = mixerGetControlDetailsW(hmx, &mut d, MIXER_OBJECTF_HMIXER);
            log.s("record source get ").hex(rc).s(" ").hex(rd(0)).s(" ").hex(rd(1)).s("\r\n");
        }
    }
}

/// Opens the wave-out device at 48 kHz stereo 16-bit and queues a 1 kHz square wave, for a recording made while the guest plays.
unsafe fn start_play(log: &mut Log) -> Option<(Handle, *mut WaveHdr)> {
    let mut fmt = [0u8; 18];
    fmt[0..2].copy_from_slice(&1u16.to_le_bytes());
    fmt[2..4].copy_from_slice(&2u16.to_le_bytes());
    fmt[4..8].copy_from_slice(&48000u32.to_le_bytes());
    fmt[8..12].copy_from_slice(&(48000u32 * 4).to_le_bytes());
    fmt[12..14].copy_from_slice(&4u16.to_le_bytes());
    fmt[14..16].copy_from_slice(&16u16.to_le_bytes());
    let mut h: Handle = null_mut();
    let rc = waveOutOpen(&mut h, 0, fmt.as_ptr(), 0, 0, 0);
    log.s("waveOutOpen ").hex(rc).s("\r\n");
    let mem = VirtualAlloc(null_mut(), PLAY_BUFFERS as u32 * PLAY_BYTES, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut i16;
    let hdrs = VirtualAlloc(null_mut(), 4096, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut WaveHdr;
    if rc != 0 || mem.is_null() || hdrs.is_null() {
        return None;
    }
    for i in 0..PLAY_BUFFERS * PLAY_BYTES as usize / 4 {
        let v = if i % 48 < 24 { 8192 } else { -8192 };
        *mem.add(2 * i) = v;
        *mem.add(2 * i + 1) = v;
    }
    let size = core::mem::size_of::<WaveHdr>() as u32;
    for i in 0..PLAY_BUFFERS {
        let hd = hdrs.add(i);
        (*hd).data = mem.cast::<u8>().add(i * PLAY_BYTES as usize);
        (*hd).length = PLAY_BYTES;
        (*hd).flags = 0;
        let rc = waveOutPrepareHeader(h, hd, size);
        let rc2 = waveOutWrite(h, hd, size);
        if rc != 0 || rc2 != 0 {
            log.s("play buffer ").hex(i as u32).s(" prepare ").hex(rc).s(" write ").hex(rc2).s("\r\n");
        }
    }
    Some((h, hdrs))
}

unsafe fn rec(log: &mut Log, rate: u32, wav: &[u8], play: bool) {
    log.s("wave in devices ").hex(waveInGetNumDevs()).s("\r\n");
    let mut fmt = [0u8; 18];
    fmt[0..2].copy_from_slice(&1u16.to_le_bytes());
    fmt[2..4].copy_from_slice(&2u16.to_le_bytes());
    fmt[4..8].copy_from_slice(&rate.to_le_bytes());
    fmt[8..12].copy_from_slice(&(rate * 4).to_le_bytes());
    fmt[12..14].copy_from_slice(&4u16.to_le_bytes());
    fmt[14..16].copy_from_slice(&16u16.to_le_bytes());
    let mut h: Handle = null_mut();
    let rc = waveInOpen(&mut h, 0, fmt.as_ptr(), 0, 0, 0);
    log.s("waveInOpen ").hex(rc).s(" rate ").hex(rate).s("\r\n");
    if rc != 0 {
        return;
    }
    let mem = VirtualAlloc(null_mut(), BUFFERS as u32 * BUFFER_BYTES, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut u8;
    let hdrs = VirtualAlloc(null_mut(), 4096, MEM_COMMIT_RESERVE, PAGE_READWRITE) as *mut WaveHdr;
    if mem.is_null() || hdrs.is_null() {
        log.s("no memory\r\n");
        return;
    }
    let size = core::mem::size_of::<WaveHdr>() as u32;
    for i in 0..BUFFERS {
        let hd = hdrs.add(i);
        (*hd).data = mem.add(i * BUFFER_BYTES as usize);
        (*hd).length = BUFFER_BYTES;
        (*hd).flags = 0;
        (*hd).recorded = 0;
        let rc = waveInPrepareHeader(h, hd, size);
        let rc2 = waveInAddBuffer(h, hd, size);
        if rc != 0 || rc2 != 0 {
            log.s("buffer ").hex(i as u32).s(" prepare ").hex(rc).s(" add ").hex(rc2).s("\r\n");
        }
    }
    let out = if play { start_play(log) } else { None };
    let rc = waveInStart(h);
    log.s("waveInStart ").hex(rc).s("\r\n");
    // everything in the queue is full about three seconds after the start; give a slow host a minute
    let t0 = GetTickCount();
    loop {
        let done = (0..BUFFERS).filter(|&i| core::ptr::read_volatile(&(*hdrs.add(i)).flags) & WHDR_DONE != 0).count();
        if done == BUFFERS || GetTickCount().wrapping_sub(t0) > 120_000 {
            break;
        }
        // the output keeps playing for as long as the recording runs
        if let Some((ho, hp)) = out {
            for i in 0..PLAY_BUFFERS {
                let hd = hp.add(i);
                if core::ptr::read_volatile(&(*hd).flags) & WHDR_DONE != 0 {
                    waveOutWrite(ho, hd, core::mem::size_of::<WaveHdr>() as u32);
                }
            }
        }
        Sleep(100);
    }
    let rc = waveInStop(h);
    log.s("waveInStop ").hex(rc).s("\r\n");
    let mut total = 0u32;
    for i in 0..BUFFERS {
        let hd = hdrs.add(i);
        let n = core::ptr::read_volatile(&(*hd).recorded);
        log.s("buffer ").hex(i as u32).s(" recorded ").hex(n).s(" flags ").hex((*hd).flags).s("\r\n");
        total += n;
    }
    // the buffers are contiguous in `mem` and each is filled from its start: write the filled bytes in order
    let mut head = [0u8; 44];
    head[0..4].copy_from_slice(b"RIFF");
    head[4..8].copy_from_slice(&(36 + total).to_le_bytes());
    head[8..16].copy_from_slice(b"WAVEfmt ");
    head[16..20].copy_from_slice(&16u32.to_le_bytes());
    head[20..36].copy_from_slice(&fmt[..16]);
    head[36..40].copy_from_slice(b"data");
    head[40..44].copy_from_slice(&total.to_le_bytes());
    let h2 = CreateFileA(wav.as_ptr(), GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut());
    if h2 as isize != -1 {
        let mut w = 0u32;
        WriteFile(h2, head.as_ptr(), 44, &mut w, null_mut());
        for i in 0..BUFFERS {
            let n = core::ptr::read_volatile(&(*hdrs.add(i)).recorded);
            WriteFile(h2, mem.add(i * BUFFER_BYTES as usize), n, &mut w, null_mut());
        }
        CloseHandle(h2);
    }
    log.s("total ").hex(total).s("\r\n");
    waveInReset(h);
    for i in 0..BUFFERS {
        waveInUnprepareHeader(h, hdrs.add(i), size);
    }
    let rc = waveInClose(h);
    log.s("waveInClose ").hex(rc).s("\r\n");
    if let Some((ho, hp)) = out {
        waveOutReset(ho);
        for i in 0..PLAY_BUFFERS {
            waveOutUnprepareHeader(ho, hp.add(i), size);
        }
        let rc = waveOutClose(ho);
        log.s("waveOutClose ").hex(rc).s("\r\n");
    }
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    let mut log = Log { buf: [0; 4096], n: 0 };
    let mut a = [[0u8; 16]; 5];
    let n = args(&mut a);
    let mut name: &[u8] = b"D:\\audiotool.txt\0";
    if n >= 4 && a[1][..3] == *b"mix" {
        mix(&mut log, number(&a[2]), number(&a[3]));
    } else if n >= 3 && a[1][..3] == *b"rec" {
        let play = n >= 4 && a[3][0] == b'p';
        name = if play { b"D:\\audiorecplay.txt\0" } else { b"D:\\audiorec.txt\0" };
        rec(&mut log, number(&a[2]), if play { b"D:\\recplay.wav\0" } else { b"D:\\rec.wav\0" }, play);
    } else {
        log.s("usage: audiotool mix LEFT RIGHT | rec RATE [play]\r\n");
    }
    log.flush(name);
    ExitProcess(0)
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = *(src as *const u8).add(i);
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    for i in 0..n {
        *(dst as *mut u8).add(i) = c as u8;
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
