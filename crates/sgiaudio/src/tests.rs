extern crate std;
use std::vec;
use std::vec::Vec;

use crate::aux::*;
use crate::wave::*;
use crate::*;

/// A kernel wave device pair as the drivers present them, and a Windows that logs what is asked of it.
struct Fake {
    out_devices: u32,
    in_devices: u32,
    /// formats the device takes: tag 1 only
    busy: bool,
    volume: [u32; 2],
    volume2: [u32; 2],
    source: u32,
    log: Vec<std::string::String>,
    controls: Vec<(u32, Vec<u8>)>,
    notes: Vec<(u32, u32, usize)>,
    cbs: Vec<Cb>,
    /// transfers issued and not finished
    queued: Vec<(*mut Client, *mut WaveHdr)>,
    position: [u32; 2],
    caps_name: &'static str,
    /// whether `sleep` completes what is queued, as the completion thread does
    drain_on_sleep: bool,
    freed: u32,
    refusals: Vec<(Dir, u32, u32)>,
    /// the kernel device takes one player: set while a handle is open
    held: bool,
}

impl Fake {
    fn new() -> Self {
        Fake {
            out_devices: 1,
            in_devices: 1,
            busy: false,
            volume: [0xffff_0000; 2],
            volume2: [0xffff_0000; 2],
            source: 0,
            log: vec![],
            controls: vec![],
            notes: vec![],
            cbs: vec![],
            queued: vec![],
            position: [0, 0],
            caps_name: "Test Chip",
            drain_on_sleep: true,
            freed: 0,
            refusals: vec![],
            held: false,
        }
    }

    fn caps(&self, dir: Dir) -> Vec<u8> {
        let mut c = vec![0u8; if dir == Dir::Out { 82 } else { 78 }];
        c[0..2].copy_from_slice(&7u16.to_le_bytes());
        c[2..4].copy_from_slice(&9u16.to_le_bytes());
        c[4..8].copy_from_slice(&0x0100u32.to_le_bytes());
        for (i, ch) in self.caps_name.encode_utf16().enumerate() {
            c[8 + 2 * i..10 + 2 * i].copy_from_slice(&ch.to_le_bytes());
        }
        c[72..76].copy_from_slice(&0x0222u32.to_le_bytes());
        c[76..78].copy_from_slice(&2u16.to_le_bytes());
        if dir == Dir::Out {
            c[78..82].copy_from_slice(&0x38u32.to_le_bytes());
        }
        c
    }

    fn pcm_ok(f: &[u8]) -> bool {
        f.len() >= 16 && u16::from_le_bytes([f[0], f[1]]) == 1
    }
}

impl Sys for Fake {
    fn probe(&mut self, dir: Dir, dev: u32) -> bool {
        dev < if dir == Dir::Out { self.out_devices } else { self.in_devices }
    }

    fn ask(&mut self, dir: Dir, dev: u32, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32> {
        self.log.push(std::format!("ask {:?} {} {:#x}", dir, dev, code));
        if !self.probe(dir, dev) {
            return Err(ERROR_FILE_NOT_FOUND);
        }
        match code {
            QUERY_FORMAT if Self::pcm_ok(input) => Ok(0),
            QUERY_FORMAT => Err(ERROR_NOT_SUPPORTED),
            GET_CAPABILITIES => {
                let c = self.caps(dir);
                let n = c.len().min(output.len());
                output[..n].copy_from_slice(&c[..n]);
                Ok(n as u32)
            }
            GET_VOLUME => {
                output[..4].copy_from_slice(&self.volume[0].to_le_bytes());
                output[4..8].copy_from_slice(&self.volume[1].to_le_bytes());
                Ok(8)
            }
            SET_VOLUME => {
                self.volume = [u32::from_le_bytes(input[..4].try_into().unwrap()), u32::from_le_bytes(input[4..8].try_into().unwrap())];
                Ok(0)
            }
            GET_VOLUME2 if dir == Dir::Out => {
                output[..4].copy_from_slice(&self.volume2[0].to_le_bytes());
                output[4..8].copy_from_slice(&self.volume2[1].to_le_bytes());
                Ok(8)
            }
            SET_VOLUME2 if dir == Dir::Out => {
                self.volume2 = [u32::from_le_bytes(input[..4].try_into().unwrap()), u32::from_le_bytes(input[4..8].try_into().unwrap())];
                Ok(0)
            }
            GET_SOURCE if dir == Dir::In => {
                output[..4].copy_from_slice(&self.source.to_le_bytes());
                Ok(4)
            }
            SET_SOURCE if dir == Dir::In => {
                self.source = u32::from_le_bytes(input[..4].try_into().unwrap());
                Ok(0)
            }
            _ => Err(ERROR_NOT_SUPPORTED),
        }
    }

    fn alloc(&mut self) -> *mut Client {
        std::boxed::Box::into_raw(std::boxed::Box::new(unsafe { core::mem::zeroed::<Client>() }))
    }

    fn free(&mut self, c: *mut Client) {
        self.freed += 1;
        drop(unsafe { std::boxed::Box::from_raw(c) });
    }

    fn open(&mut self, c: &mut Client) -> Result<(), u32> {
        self.log.push(std::format!("open {:?} {}", c.dir, c.dev));
        if !self.probe(c.dir, c.dev) {
            return Err(ERROR_FILE_NOT_FOUND);
        }
        if self.busy {
            return Err(ERROR_BUSY);
        }
        if self.held {
            return Err(ERROR_SHARING_VIOLATION);
        }
        self.held = true;
        c.handle = 0x100;
        Ok(())
    }

    fn control(&mut self, c: &Client, code: u32, input: &[u8], output: &mut [u8]) -> Result<u32, u32> {
        self.controls.push((code, input.to_vec()));
        self.log.push(std::format!("control {:#x} {:#x}", c.handle, code));
        match code {
            SET_FORMAT if !Self::pcm_ok(input) => Err(ERROR_NOT_SUPPORTED),
            GET_POSITION => {
                output[..4].copy_from_slice(&self.position[0].to_le_bytes());
                output[4..8].copy_from_slice(&self.position[1].to_le_bytes());
                Ok(8)
            }
            _ => Ok(0),
        }
    }

    fn close(&mut self, c: &mut Client) {
        self.log.push(std::format!("close {:#x}", c.handle));
        self.held = false;
    }

    fn transfer(&mut self, c: &Client, hdr: *mut WaveHdr) -> Result<(), u32> {
        self.queued.push((c as *const Client as *mut Client, hdr));
        Ok(())
    }

    fn adjust(&mut self, counter: *mut u32, delta: i32) {
        unsafe { *counter = (*counter).wrapping_add(delta as u32) };
    }

    fn notify(&mut self, cb: Cb, msg: u32, param: usize) {
        self.notes.push((cb.instance, msg, param));
        self.cbs.push(cb);
    }

    fn refused(&mut self, dir: Dir, dev: u32, err: u32) {
        self.refusals.push((dir, dev, err));
    }

    fn sleep(&mut self, _ms: u32) {
        if self.drain_on_sleep {
            self.complete_all(0);
        }
    }
}

impl Fake {
    fn complete_all(&mut self, bytes: u32) {
        for (c, h) in core::mem::take(&mut self.queued) {
            unsafe { finish(self, c, h, bytes) };
        }
    }
}

fn pcm(rate: u32) -> Vec<u8> {
    let mut f = vec![0u8; 16];
    f[0..2].copy_from_slice(&1u16.to_le_bytes());
    f[2..4].copy_from_slice(&2u16.to_le_bytes());
    f[4..8].copy_from_slice(&rate.to_le_bytes());
    f[12..14].copy_from_slice(&4u16.to_le_bytes());
    f[14..16].copy_from_slice(&16u16.to_le_bytes());
    f
}

/// A `WAVEOPENDESC` for `fmt`, with the callback and instance words the notes check.
fn desc(fmt: &[u8]) -> [usize; 3] {
    // hwave, format pointer, callback, instance, mapped as the packed(4) struct lays them out: build it as bytes
    let mut b = [0u8; 4 + core::mem::size_of::<usize>() + 12];
    b[0..4].copy_from_slice(&0x55u32.to_le_bytes());
    let p = core::mem::size_of::<usize>();
    b[4..4 + p].copy_from_slice(&(fmt.as_ptr() as usize).to_ne_bytes());
    b[4 + p..8 + p].copy_from_slice(&0x1000u32.to_le_bytes());
    b[8 + p..12 + p].copy_from_slice(&0xabcdu32.to_le_bytes());
    let boxed = std::boxed::Box::leak(std::boxed::Box::new(b));
    [boxed.as_ptr() as usize, 0, 0]
}

fn hdr(buf: &mut [u8]) -> WaveHdr {
    WaveHdr { data: buf.as_mut_ptr(), length: buf.len() as u32, recorded: 0, user: 0, flags: 0, loops: 0, next: core::ptr::null_mut(), reserved: 0 }
}

unsafe fn open_out(f: &mut Fake, flags: usize) -> (u32, usize) {
    let fmt = pcm(44100);
    let d = desc(&fmt);
    let mut slot = 0usize;
    let rc = wod_message(f, 0, WODM_OPEN, &mut slot as *mut usize as usize, d[0], flags);
    (rc, slot)
}

#[test]
fn handles_are_the_32_bit_layout() {
    use core::mem::{offset_of, size_of};
    assert_eq!(offset_of!(WaveHdr, length), core::mem::size_of::<usize>());
    #[cfg(target_pointer_width = "32")]
    {
        assert_eq!(size_of::<WaveHdr>(), 32);
        assert_eq!(offset_of!(WaveHdr, flags), 16);
        assert_eq!(offset_of!(WaveHdr, next), 24);
    }
    let _ = size_of::<Client>();
}

#[test]
fn control_codes_are_ntddwave_h() {
    assert_eq!(QUERY_FORMAT, 0x001d_4004);
    assert_eq!(SET_FORMAT, 0x001d_8008);
    assert_eq!(GET_CAPABILITIES, 0x001d_400c);
    assert_eq!(SET_STATE, 0x001d_8010);
    assert_eq!(GET_POSITION, 0x001d_8018);
    assert_eq!(SET_VOLUME, 0x001d_401c);
    assert_eq!(GET_VOLUME, 0x001d_4020);
}

#[test]
fn counts_the_devices_that_open() {
    let mut f = Fake::new();
    f.out_devices = 2;
    f.in_devices = 0;
    unsafe {
        assert_eq!(wod_message(&mut f, 0, WODM_GETNUMDEVS, 0, 0, 0), 2);
        assert_eq!(wid_message(&mut f, 0, WIDM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETNUMDEVS, 0, 0, 0), 1);
    }
}

#[test]
fn caps_are_the_kernel_structure_cut_to_the_callers_size() {
    let mut f = Fake::new();
    let mut out = [0xffu8; 100];
    unsafe {
        assert_eq!(wod_message(&mut f, 0, WODM_GETDEVCAPS, 0, out.as_mut_ptr() as usize, 82), 0);
        assert_eq!(&out[0..2], &7u16.to_le_bytes());
        assert_eq!(out[82], 0xff);
        assert_eq!(wod_message(&mut f, 1, WODM_GETDEVCAPS, 0, out.as_mut_ptr() as usize, 82), MMSYSERR_BADDEVICEID);
        assert_eq!(wid_message(&mut f, 0, WIDM_GETDEVCAPS, 0, out.as_mut_ptr() as usize, 78), 0);
    }
}

#[test]
fn open_sets_the_format_stores_the_instance_and_tells_the_program() {
    let mut f = Fake::new();
    unsafe {
        let (rc, slot) = open_out(&mut f, 0x30000);
        assert_eq!(rc, 0);
        let c = slot as *mut Client;
        assert_eq!((*c).handle, 0x100);
        assert_eq!((*c).cb.callback, 0x1000);
        assert_eq!((*c).cb.instance, 0xabcd);
        assert_eq!((*c).cb.flags, 0x30000);
        assert_eq!(f.controls.len(), 1);
        assert_eq!(f.controls[0].0, SET_FORMAT);
        assert_eq!(f.controls[0].1.len(), 16);
        assert_eq!(f.notes, [(0xabcd, WOM_OPEN, 0)]);
    }
}

#[test]
fn a_format_query_opens_nothing() {
    let mut f = Fake::new();
    unsafe {
        let (rc, slot) = open_out(&mut f, WAVE_FORMAT_QUERY as usize);
        assert_eq!((rc, slot), (0, 0));
        assert!(f.log.iter().all(|l| !l.starts_with("open")));
        let mut bad = pcm(8000);
        bad[0] = 2;
        let d = desc(&bad);
        assert_eq!(wod_message(&mut f, 0, WODM_OPEN, 0, d[0], WAVE_FORMAT_QUERY as usize), WAVERR_BADFORMAT);
    }
}

#[test]
fn open_failures_map_to_the_errors_programs_know() {
    let mut f = Fake::new();
    f.busy = true;
    unsafe {
        assert_eq!(open_out(&mut f, 0).0, MMSYSERR_ALLOCATED);
        assert_eq!(f.freed, 1);
        f.busy = false;
        let mut bad = pcm(8000);
        bad[0] = 2;
        let d = desc(&bad);
        let mut slot = 0usize;
        assert_eq!(wod_message(&mut f, 0, WODM_OPEN, &mut slot as *mut usize as usize, d[0], 0), WAVERR_BADFORMAT);
        assert_eq!(f.freed, 2);
        assert!(f.log.last().unwrap().starts_with("close"));
        assert_eq!(wod_message(&mut f, 0, WODM_OPEN, 0, d[0], 0), MMSYSERR_INVALPARAM);
    }
}

#[test]
fn an_in_use_open_reports_the_win32_error_it_mapped() {
    let mut f = Fake::new();
    f.busy = true;
    unsafe {
        assert_eq!(open_out(&mut f, 0).0, MMSYSERR_ALLOCATED);
        // a format error and a missing device are not 'in use'
        f.busy = false;
        let mut bad = pcm(8000);
        bad[0] = 2;
        let d = desc(&bad);
        let mut slot = 0usize;
        assert_eq!(wod_message(&mut f, 0, WODM_OPEN, &mut slot as *mut usize as usize, d[0], 0), WAVERR_BADFORMAT);
        assert_eq!(wod_message(&mut f, 3, WODM_OPEN, &mut slot as *mut usize as usize, d[0], 0), MMSYSERR_BADDEVICEID);
    }
    assert_eq!(f.refusals, vec![(Dir::Out, 0, ERROR_BUSY)]);
}

#[test]
fn a_sharing_violation_on_the_second_open_is_reported_and_the_first_still_closes() {
    // the driver allows one player: a second open is refused until the first handle closes
    struct One(Fake, bool);
    impl Sys for One {
        fn probe(&mut self, d: Dir, n: u32) -> bool { self.0.probe(d, n) }
        fn ask(&mut self, d: Dir, n: u32, c: u32, i: &[u8], o: &mut [u8]) -> Result<u32, u32> { self.0.ask(d, n, c, i, o) }
        fn alloc(&mut self) -> *mut Client { self.0.alloc() }
        fn free(&mut self, c: *mut Client) { self.0.free(c) }
        fn open(&mut self, c: &mut Client) -> Result<(), u32> {
            if self.1 {
                return Err(ERROR_SHARING_VIOLATION);
            }
            self.1 = true;
            self.0.open(c)
        }
        fn control(&mut self, c: &Client, k: u32, i: &[u8], o: &mut [u8]) -> Result<u32, u32> { self.0.control(c, k, i, o) }
        fn close(&mut self, c: &mut Client) { self.1 = false; self.0.close(c) }
        fn transfer(&mut self, c: &Client, h: *mut WaveHdr) -> Result<(), u32> { self.0.transfer(c, h) }
        fn adjust(&mut self, p: *mut u32, d: i32) { self.0.adjust(p, d) }
        fn notify(&mut self, cb: Cb, m: u32, p: usize) { self.0.notify(cb, m, p) }
        fn sleep(&mut self, ms: u32) { self.0.sleep(ms) }
        fn refused(&mut self, d: Dir, n: u32, e: u32) { self.0.refused(d, n, e) }
    }
    let mut s = One(Fake::new(), false);
    let fmt = pcm(22050);
    let d = desc(&fmt);
    let (mut a, mut b) = (0usize, 0usize);
    unsafe {
        assert_eq!(wod_message(&mut s, 0, WODM_OPEN, &mut a as *mut usize as usize, d[0], 0), MMSYSERR_NOERROR);
        assert_eq!(wod_message(&mut s, 0, WODM_OPEN, &mut b as *mut usize as usize, d[0], 0), MMSYSERR_ALLOCATED);
        assert_eq!(wod_message(&mut s, 0, WODM_CLOSE, a, 0, 0), MMSYSERR_NOERROR);
        assert_eq!(wod_message(&mut s, 0, WODM_OPEN, &mut b as *mut usize as usize, d[0], 0), MMSYSERR_NOERROR);
    }
    assert_eq!(s.0.refusals, vec![(Dir::Out, 0, ERROR_SHARING_VIOLATION)]);
}

#[test]
fn a_buffer_is_written_then_completes_done_and_calls_back() {
    let mut f = Fake::new();
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        let mut buf = [0u8; 64];
        let mut h = hdr(&mut buf);
        let hp = &mut h as *mut WaveHdr as usize;
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, hp, 32), WAVERR_UNPREPARED);
        assert_eq!(wod_message(&mut f, 0, WODM_PREPARE, slot, hp, 32), 0);
        assert_eq!(h.flags, WHDR_PREPARED);
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, hp, 32), 0);
        assert_eq!(h.flags, WHDR_PREPARED | WHDR_INQUEUE);
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, hp, 32), WAVERR_STILLPLAYING);
        assert_eq!(wod_message(&mut f, 0, WODM_UNPREPARE, slot, hp, 32), WAVERR_STILLPLAYING);
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, slot, 0, 0), WAVERR_STILLPLAYING);
        assert_eq!((*(slot as *mut Client)).pending, 1);
        f.notes.clear();
        f.complete_all(64);
        assert_eq!(h.flags, WHDR_PREPARED | WHDR_DONE);
        assert_eq!(h.recorded, 0, "a played buffer records nothing");
        assert_eq!(f.notes, [(0xabcd, WOM_DONE, hp)]);
        assert_eq!(wod_message(&mut f, 0, WODM_UNPREPARE, slot, hp, 32), 0);
        assert_eq!(h.flags & WHDR_PREPARED, 0);
        f.notes.clear();
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, slot, 0, 0), 0);
        assert_eq!(f.notes, [(0xabcd, WOM_CLOSE, 0)]);
        assert_eq!(f.freed, 1);
        assert!(f.log.iter().any(|l| l.starts_with("close")));
    }
}

#[test]
fn a_close_before_the_buffers_complete_keeps_the_device_until_they_do() {
    let mut f = Fake::new();
    f.drain_on_sleep = false;
    unsafe {
        let (_, a) = open_out(&mut f, 0);
        let (mut b1, mut b2) = ([0u8; 8], [0u8; 8]);
        let (mut h1, mut h2) = (hdr(&mut b1), hdr(&mut b2));
        for h in [&mut h1, &mut h2] {
            let p = h as *mut WaveHdr as usize;
            assert_eq!(wod_message(&mut f, 0, WODM_PREPARE, a, p, 32), 0);
            assert_eq!(wod_message(&mut f, 0, WODM_WRITE, a, p, 32), 0);
        }
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, a, 0, 0), WAVERR_STILLPLAYING);
        assert_eq!(open_out(&mut f, 0).0, MMSYSERR_ALLOCATED, "the handle is still the player");
        assert_eq!(f.refusals, vec![(Dir::Out, 0, ERROR_SHARING_VIOLATION)]);
        f.complete_all(8);
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, a, 0, 0), 0);
        assert_eq!(open_out(&mut f, 0).0, 0);
    }
}

#[test]
fn reset_then_close_frees_the_device_for_the_next_open() {
    let mut f = Fake::new();
    unsafe {
        let (_, a) = open_out(&mut f, 0);
        let mut buf = [0u8; 8];
        let mut h = hdr(&mut buf);
        let p = &mut h as *mut WaveHdr as usize;
        assert_eq!(wod_message(&mut f, 0, WODM_PREPARE, a, p, 32), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, a, p, 32), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_RESET, a, 0, 0), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, a, 0, 0), 0);
        assert_eq!(open_out(&mut f, 0).0, 0);
        assert!(f.refusals.is_empty());
    }
}

#[test]
fn a_failed_transfer_leaves_the_header_as_it_was() {
    struct Refuse(Fake);
    impl Sys for Refuse {
        fn probe(&mut self, d: Dir, n: u32) -> bool { self.0.probe(d, n) }
        fn ask(&mut self, d: Dir, n: u32, c: u32, i: &[u8], o: &mut [u8]) -> Result<u32, u32> { self.0.ask(d, n, c, i, o) }
        fn alloc(&mut self) -> *mut Client { self.0.alloc() }
        fn free(&mut self, c: *mut Client) { self.0.free(c) }
        fn open(&mut self, c: &mut Client) -> Result<(), u32> { self.0.open(c) }
        fn control(&mut self, c: &Client, k: u32, i: &[u8], o: &mut [u8]) -> Result<u32, u32> { self.0.control(c, k, i, o) }
        fn close(&mut self, c: &mut Client) { self.0.close(c) }
        fn transfer(&mut self, _: &Client, _: *mut WaveHdr) -> Result<(), u32> { Err(87) }
        fn adjust(&mut self, p: *mut u32, d: i32) { self.0.adjust(p, d) }
        fn notify(&mut self, cb: Cb, m: u32, p: usize) { self.0.notify(cb, m, p) }
        fn sleep(&mut self, ms: u32) { self.0.sleep(ms) }
    }
    let mut r = Refuse(Fake::new());
    unsafe {
        let (_, slot) = open_out(&mut r.0, 0);
        let mut buf = [0u8; 8];
        let mut h = hdr(&mut buf);
        h.flags = WHDR_PREPARED;
        assert_eq!(wod_message(&mut r, 0, WODM_WRITE, slot, &mut h as *mut WaveHdr as usize, 32), MMSYSERR_ERROR);
        assert_eq!(h.flags, WHDR_PREPARED);
        assert_eq!((*(slot as *mut Client)).pending, 0);
    }
}

#[test]
fn pause_restart_and_reset_are_set_state() {
    let mut f = Fake::new();
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        let mut buf = [0u8; 8];
        let mut h = hdr(&mut buf);
        h.flags = WHDR_PREPARED;
        let hp = &mut h as *mut WaveHdr as usize;
        f.controls.clear();
        assert_eq!(wod_message(&mut f, 0, WODM_PAUSE, slot, 0, 0), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_RESTART, slot, 0, 0), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, hp, 32), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_RESET, slot, 0, 0), 0);
        let states: Vec<u32> = f.controls.iter().filter(|c| c.0 == SET_STATE).map(|c| u32::from_le_bytes(c.1[..4].try_into().unwrap())).collect();
        assert_eq!(states, [WAVE_DD_STOP, WAVE_DD_PLAY, WAVE_DD_RESET]);
        assert_eq!(h.flags & WHDR_DONE, WHDR_DONE, "reset waited for the buffer to come back");
        assert_eq!((*(slot as *mut Client)).pending, 0);
    }
}

#[test]
fn reset_gives_up_waiting_when_nothing_completes() {
    let mut f = Fake::new();
    f.drain_on_sleep = false;
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        let mut buf = [0u8; 8];
        let mut h = hdr(&mut buf);
        h.flags = WHDR_PREPARED;
        assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, &mut h as *mut WaveHdr as usize, 32), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_RESET, slot, 0, 0), 0);
        assert_eq!((*(slot as *mut Client)).pending, 1);
    }
}

#[test]
fn position_is_bytes_when_asked_for_bytes_else_samples() {
    let mut f = Fake::new();
    f.position = [100, 400];
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        let mut t = [TIME_BYTES, 0u32, 0];
        assert_eq!(wod_message(&mut f, 0, WODM_GETPOS, slot, t.as_mut_ptr() as usize, 12), 0);
        assert_eq!(t, [TIME_BYTES, 400, 0]);
        let mut t = [1u32, 0, 0];
        assert_eq!(wod_message(&mut f, 0, WODM_GETPOS, slot, t.as_mut_ptr() as usize, 12), 0);
        assert_eq!(t, [TIME_SAMPLES, 100, 0]);
        assert_eq!(wod_message(&mut f, 0, WODM_GETPOS, slot, t.as_mut_ptr() as usize, 4), MMSYSERR_INVALPARAM);
    }
}

#[test]
fn volume_goes_between_a_dword_and_the_two_ulongs() {
    assert_eq!(unpack_volume(0x4000_8000), [0x8000_0000, 0x4000_0000]);
    assert_eq!(pack_volume(0x8000_0000, 0x4000_0000), 0x4000_8000);
    let mut f = Fake::new();
    unsafe {
        assert_eq!(wod_message(&mut f, 0, WODM_SETVOLUME, 0, 0x4000_8000, 0), 0);
        assert_eq!(f.volume, [0x8000_0000, 0x4000_0000]);
        let mut v = 0u32;
        assert_eq!(wod_message(&mut f, 0, WODM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), 0);
        assert_eq!(v, 0x4000_8000);
        assert_eq!(wod_message(&mut f, 0, WODM_GETVOLUME, 0, 0, 0), MMSYSERR_INVALPARAM);
    }
}

#[test]
fn recording_takes_buffers_starts_and_returns_the_bytes_recorded() {
    let mut f = Fake::new();
    unsafe {
        let fmt = pcm(44100);
        let d = desc(&fmt);
        let mut slot = 0usize;
        assert_eq!(wid_message(&mut f, 0, WIDM_OPEN, &mut slot as *mut usize as usize, d[0], 0), 0);
        assert_eq!(f.notes[0].1, WIM_OPEN);
        let mut buf = [0u8; 64];
        let mut h = hdr(&mut buf);
        let hp = &mut h as *mut WaveHdr as usize;
        assert_eq!(wid_message(&mut f, 0, WIDM_PREPARE, slot, hp, 32), 0);
        assert_eq!(wid_message(&mut f, 0, WIDM_ADDBUFFER, slot, hp, 32), 0);
        assert_eq!(wid_message(&mut f, 0, WIDM_START, slot, 0, 0), 0);
        assert_eq!(wid_message(&mut f, 0, WIDM_STOP, slot, 0, 0), 0);
        let states: Vec<u32> = f.controls.iter().filter(|c| c.0 == SET_STATE).map(|c| u32::from_le_bytes(c.1[..4].try_into().unwrap())).collect();
        assert_eq!(states, [WAVE_DD_RECORD, WAVE_DD_STOP]);
        f.notes.clear();
        f.complete_all(48);
        assert_eq!(h.recorded, 48);
        assert_eq!(h.flags, WHDR_PREPARED | WHDR_DONE);
        assert_eq!(f.notes, [(0xabcd, WIM_DATA, hp)]);
        assert_eq!(wid_message(&mut f, 0, WIDM_CLOSE, slot, 0, 0), 0);
        assert_eq!(f.notes.last().unwrap().1, WIM_CLOSE);
    }
}

#[test]
fn aux_is_one_device_carrying_the_waves_name_and_its_volume() {
    let mut f = Fake::new();
    let mut c = [0u8; 80];
    unsafe {
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETDEVCAPS, 0, c.as_mut_ptr() as usize, 80), 0);
        assert_eq!(&c[0..2], &7u16.to_le_bytes());
        assert_eq!(&c[8..10], &(b'T' as u16).to_le_bytes());
        assert_eq!(&c[72..74], &2u16.to_le_bytes());
        assert_eq!(&c[74..78], &3u32.to_le_bytes());
        assert_eq!(c[78], 0);
        assert_eq!(aux_message(&mut f, 1, AUXDM_GETDEVCAPS, 0, c.as_mut_ptr() as usize, 78), MMSYSERR_BADDEVICEID);
        assert_eq!(aux_message(&mut f, 0, AUXDM_SETVOLUME, 0, 0x2000_1000, 0), 0);
        let mut v = 0u32;
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), 0);
        assert_eq!(v, 0x2000_1000);
        assert_eq!(aux_message(&mut f, 0, 99, 0, 0, 0), MMSYSERR_NOTSUPPORTED);
    }
}

#[test]
fn the_mixer_reads_and_sets_the_same_volume() {
    use crate::mixer::*;
    let mut f = Fake::new();
    f.volume = [0x8000_0000, 0x4000_0000];
    unsafe {
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETNUMDEVS, 0, 0, 0), 1);
        let mut slot = 0u32;
        assert_eq!(mxd_message(&mut f, 0, MXDM_OPEN, &mut slot as *mut u32 as usize, 0, 0), 0);
        let mut vals = [0u32; 2];
        let mut d = abi::Details { size: DETAILS_LEN as u32, id: 0, channels: 2, items: 0, each: 4, values: vals.as_mut_ptr() };
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETCONTROLDETAILS, 1, &mut d as *mut _ as usize, 0), 0);
        assert_eq!(vals, [0x8000, 0x4000]);
        vals.copy_from_slice(&[0x1000, 0x2000]);
        assert_eq!(mxd_message(&mut f, 0, MXDM_SETCONTROLDETAILS, 1, &mut d as *mut _ as usize, 0), 0);
        assert_eq!(f.volume, [0x1000_0000, 0x2000_0000]);
        f.out_devices = 0;
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETNUMDEVS, 0, 0, 0), 0);
    }
}

#[test]
fn unknown_messages_are_not_supported() {
    let mut f = Fake::new();
    unsafe {
        assert_eq!(wod_message(&mut f, 0, 0x2000, 0, 0, 0), MMSYSERR_NOTSUPPORTED);
        assert_eq!(wid_message(&mut f, 0, 0x2000, 0, 0, 0), MMSYSERR_NOTSUPPORTED);
        assert_eq!(wod_message(&mut f, 0, DRVM_INIT, 0, 0, 0), 0);
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, 0, 0, 0), MMSYSERR_INVALHANDLE);
    }
}

#[test]
fn caps_pass_the_formats_word_and_name_through_at_the_winmm_sizes() {
    let mut f = Fake::new();
    let name: Vec<u8> = "Test Chip".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    unsafe {
        let mut o = [0xffu8; 100];
        assert_eq!(wod_message(&mut f, 0, WODM_GETDEVCAPS, 0, o.as_mut_ptr() as usize, 82), 0);
        assert_eq!(&o[8..8 + name.len()], &name[..]);
        assert_eq!(&o[72..76], &0x0222u32.to_le_bytes());
        assert_eq!(&o[78..82], &0x38u32.to_le_bytes(), "WAVEOUTCAPSW ends with dwSupport at 78");
        assert_eq!(o[82], 0xff);
        let mut i = [0xffu8; 100];
        assert_eq!(wid_message(&mut f, 0, WIDM_GETDEVCAPS, 0, i.as_mut_ptr() as usize, 78), 0);
        assert_eq!(&i[8..8 + name.len()], &name[..]);
        assert_eq!(&i[72..76], &0x0222u32.to_le_bytes());
        assert_eq!(&i[76..78], &2u16.to_le_bytes());
        assert_eq!(i[78], 0xff);
    }
}

#[test]
fn a_format_query_leaves_the_claiming_handle_alone() {
    let mut f = Fake::new();
    unsafe {
        let (rc, _) = open_out(&mut f, 0);
        assert_eq!(rc, 0);
        f.log.clear();
        f.controls.clear();
        let fmt = pcm(22050);
        let d = desc(&fmt);
        assert_eq!(wod_message(&mut f, 0, WODM_OPEN, 0, d[0], WAVE_FORMAT_QUERY as usize), 0);
        assert_eq!(f.log, [std::format!("ask Out 0 {:#x}", QUERY_FORMAT)]);
        assert!(f.controls.is_empty(), "no SET_FORMAT on the handle that is playing");
        assert_eq!(f.notes.len(), 1, "a query tells the program nothing");
    }
}

#[test]
fn the_format_is_set_on_the_claiming_handle_not_through_a_question() {
    let mut f = Fake::new();
    unsafe {
        open_out(&mut f, 0);
        assert_eq!(f.log, ["open Out 0".to_string(), std::format!("control 0x100 {:#x}", SET_FORMAT)]);
    }
}

#[test]
fn every_notification_carries_what_the_open_was_given() {
    let mut f = Fake::new();
    unsafe {
        let (_, slot) = open_out(&mut f, 0x30000);
        let mut buf = [0u8; 8];
        let mut h = hdr(&mut buf);
        let hp = &mut h as *mut WaveHdr as usize;
        wod_message(&mut f, 0, WODM_PREPARE, slot, hp, 32);
        wod_message(&mut f, 0, WODM_WRITE, slot, hp, 32);
        f.complete_all(8);
        wod_message(&mut f, 0, WODM_CLOSE, slot, 0, 0);
        let msgs: Vec<u32> = f.notes.iter().map(|n| n.1).collect();
        assert_eq!(msgs, [WOM_OPEN, WOM_DONE, WOM_CLOSE]);
        for cb in &f.cbs {
            assert_eq!((cb.callback, cb.flags, cb.hwave, cb.instance), (0x1000, 0x30000, 0x55, 0xabcd));
        }
    }
}

#[test]
fn queued_buffers_complete_in_order_and_reset_gives_them_all_back() {
    let mut f = Fake::new();
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        let (mut b1, mut b2) = ([0u8; 8], [0u8; 8]);
        let (mut h1, mut h2) = (hdr(&mut b1), hdr(&mut b2));
        let (p1, p2) = (&mut h1 as *mut WaveHdr as usize, &mut h2 as *mut WaveHdr as usize);
        for p in [p1, p2] {
            assert_eq!(wod_message(&mut f, 0, WODM_PREPARE, slot, p, 32), 0);
            assert_eq!(wod_message(&mut f, 0, WODM_WRITE, slot, p, 32), 0);
        }
        assert_eq!((*(slot as *mut Client)).pending, 2);
        f.notes.clear();
        assert_eq!(wod_message(&mut f, 0, WODM_RESET, slot, 0, 0), 0);
        assert_eq!(f.notes, [(0xabcd, WOM_DONE, p1), (0xabcd, WOM_DONE, p2)]);
        assert_eq!((h1.flags & WHDR_DONE, h2.flags & WHDR_DONE, h1.flags & WHDR_INQUEUE), (WHDR_DONE, WHDR_DONE, 0));
        assert_eq!(wod_message(&mut f, 0, WODM_CLOSE, slot, 0, 0), 0);
    }
}

#[test]
fn loops_pitch_and_playback_rate_are_not_offered() {
    let mut f = Fake::new();
    unsafe {
        let (_, slot) = open_out(&mut f, 0);
        // WODM_GETPITCH 14, SETPITCH 15, GETPLAYBACKRATE 18, SETPLAYBACKRATE 19, BREAKLOOP 20 (mmddk.h)
        for m in [14, 15, 18, 19, 20] {
            assert_eq!(wod_message(&mut f, 0, m, slot, 0, 0), MMSYSERR_NOTSUPPORTED, "message {m}");
        }
    }
}

#[test]
fn recording_position_reports_samples_and_bytes_like_playback() {
    let mut f = Fake::new();
    f.position = [10, 40];
    unsafe {
        let fmt = pcm(44100);
        let d = desc(&fmt);
        let mut slot = 0usize;
        assert_eq!(wid_message(&mut f, 0, WIDM_OPEN, &mut slot as *mut usize as usize, d[0], 0), 0);
        let mut t = [TIME_BYTES, 0u32, 0];
        assert_eq!(wid_message(&mut f, 0, WIDM_GETPOS, slot, t.as_mut_ptr() as usize, 12), 0);
        assert_eq!(t, [TIME_BYTES, 40, 0]);
        let mut t = [TIME_SAMPLES, 0u32, 0];
        assert_eq!(wid_message(&mut f, 0, WIDM_GETPOS, slot, t.as_mut_ptr() as usize, 12), 0);
        assert_eq!(t, [TIME_SAMPLES, 10, 0]);
    }
}

#[test]
fn a_chip_names_the_mixer_line_and_the_default_is_speakers() {
    use crate::mixer::*;
    let mut f = Fake::new();
    let name = |l: &abi::LineW, long: bool| {
        let w = if long { &l.long[..] } else { &l.short[..] };
        w.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect::<std::string::String>()
    };
    let mut l: abi::LineW = unsafe { core::mem::zeroed() };
    l.size = LINE_LEN as u32;
    unsafe {
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 0), 0);
        assert_eq!((name(&l, false), name(&l, true)), ("Speakers".into(), "Speakers".into()));
        let r = mxd_message_named(&mut f, ("Speaker", "Speaker/Line Out"), 0, MXDM_GETLINEINFO, 0, &mut l as *mut _ as usize, 0);
        assert_eq!(r, 0);
        assert_eq!((name(&l, false), name(&l, true)), ("Speaker".into(), "Speaker/Line Out".into()));
    }
}

#[test]
fn a_missing_wave_device_is_no_device_to_every_message_set() {
    use crate::mixer::*;
    let mut f = Fake::new();
    f.out_devices = 0;
    f.in_devices = 0;
    unsafe {
        assert_eq!(wod_message(&mut f, 0, WODM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(wid_message(&mut f, 0, WIDM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETNUMDEVS, 0, 0, 0), 0);
        assert_eq!(mxd_message(&mut f, 0, MXDM_INIT, 0, 0, 0), 0);
        let mut o = [0u8; 100];
        let op = o.as_mut_ptr() as usize;
        assert_eq!(wod_message(&mut f, 0, WODM_GETDEVCAPS, 0, op, 82), MMSYSERR_BADDEVICEID);
        assert_eq!(wid_message(&mut f, 0, WIDM_GETDEVCAPS, 0, op, 78), MMSYSERR_BADDEVICEID);
        assert_eq!(open_out(&mut f, 0).0, MMSYSERR_BADDEVICEID);
        assert_eq!(open_out(&mut f, WAVE_FORMAT_QUERY as usize).0, MMSYSERR_BADDEVICEID);
        let mut v = 0u32;
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), MMSYSERR_BADDEVICEID);
        let mut vals = [0u32; 2];
        let mut d = mixer::abi::Details { size: DETAILS_LEN as u32, id: 0, channels: 2, items: 0, each: 4, values: vals.as_mut_ptr() };
        assert_eq!(mxd_message(&mut f, 0, MXDM_GETCONTROLDETAILS, 1, &mut d as *mut _ as usize, 0), MMSYSERR_BADDEVICEID);
    }
}

/// The kernel's two ULONGs, the aux DWORD and the mixer's 16-bit values are one volume.
#[test]
fn aux_wave_and_mixer_volume_agree() {
    use crate::mixer::*;
    let mut f = Fake::new();
    let mixer_get = |f: &mut Fake, chans: u32| {
        let mut vals = [0xdead_beefu32; 2];
        let mut d = mixer::abi::Details { size: DETAILS_LEN as u32, id: 0, channels: chans, items: 0, each: 4, values: vals.as_mut_ptr() };
        assert_eq!(unsafe { mxd_message(f, 0, MXDM_GETCONTROLDETAILS, 1, &mut d as *mut _ as usize, 0) }, 0);
        vals
    };
    unsafe {
        assert_eq!(aux_message(&mut f, 0, AUXDM_SETVOLUME, 0, 0x2000_1000, 0), 0);
        assert_eq!(mixer_get(&mut f, 2), [0x1000, 0x2000]);
        // the kernel's low words are not part of the level
        f.volume = [0x8000_1234, 0x4000_ffff];
        assert_eq!(mixer_get(&mut f, 2), [0x8000, 0x4000]);
        let mut v = 0u32;
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), 0);
        assert_eq!(v, 0x4000_8000);
        // a one-channel read of the two-channel control is the left side and leaves the next word alone
        assert_eq!(mixer_get(&mut f, 1), [0x8000, 0xdead_beef]);
        let mut w = [0xc000u32, 0x0001];
        let mut d = mixer::abi::Details { size: DETAILS_LEN as u32, id: 0, channels: 2, items: 0, each: 4, values: w.as_mut_ptr() };
        assert_eq!(mxd_message(&mut f, 0, MXDM_SETCONTROLDETAILS, 1, &mut d as *mut _ as usize, 0), 0);
        let mut v = 0u32;
        assert_eq!(wod_message(&mut f, 0, WODM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), 0);
        assert_eq!(v, 0x0001_c000);
        assert_eq!(aux_message(&mut f, 0, AUXDM_GETVOLUME, 0, &mut v as *mut u32 as usize, 0), 0);
        assert_eq!(v, 0x0001_c000);
    }
}

/// The second output's volume goes to the wave-out device and the recording source to the wave-in device, each by its own code.
#[test]
fn the_mixer_extras_reach_the_driver_by_their_own_codes() {
    use crate::mixer::*;
    const SRC: [Source; 2] = [
        Source { short: "Line In", long: "Line In", component: COMPONENT_SRC_LINE },
        Source { short: "Microphone", long: "Microphone", component: COMPONENT_SRC_MICROPHONE },
    ];
    let ex = Extras { out2: Some(("Line Out 2", "Line Out 2")), sources: &SRC };
    let mut f = Fake::new();
    let call = |f: &mut Fake, id: u32, p: &mut [u32], items: u32, msg: u32| {
        let mut d = abi::Details { size: DETAILS_LEN as u32, id, channels: if items > 1 { 1 } else { 2 }, items, each: 4, values: p.as_mut_ptr() };
        unsafe { mxd_message_with(f, ("Speaker", "Speaker"), ex, 0, msg, 1, &mut d as *mut _ as usize, 0) }
    };
    assert_eq!(call(&mut f, 1, &mut [0x4000, 0x2000], 0, MXDM_SETCONTROLDETAILS), 0);
    assert_eq!((f.volume2, f.volume), ([0x4000_0000, 0x2000_0000], [0xffff_0000; 2]));
    assert_eq!(call(&mut f, 2, &mut [0, 1], 2, MXDM_SETCONTROLDETAILS), 0);
    assert_eq!(f.source, 1);
    let mut v = [0u32; 2];
    assert_eq!(call(&mut f, 2, &mut v, 2, MXDM_GETCONTROLDETAILS), 0);
    assert_eq!(v, [0, 1]);
    let asks: Vec<_> = f.log.iter().filter(|l| l.starts_with("ask")).cloned().collect();
    assert_eq!(asks, [format!("ask Out 0 {SET_VOLUME2:#x}"), format!("ask In 0 {SET_SOURCE:#x}"), format!("ask In 0 {GET_SOURCE:#x}")]);
    // a driver without the codes answers an error, not a stale value
    let mut g = Fake::new();
    g.in_devices = 0;
    assert_eq!(call(&mut g, 2, &mut [0, 1], 2, MXDM_SETCONTROLDETAILS), MMSYSERR_BADDEVICEID);
}
