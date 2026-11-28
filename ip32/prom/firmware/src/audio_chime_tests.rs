//! The tune player, the codec power-up and the `play` command against the stock routines run under
//! Unicorn with a scripted audio block (tests/record/audio_chime.py): the same events in the same order,
//! the same sound RAM and ring afterwards. The tune cases need the stock segment (SHOJI_PROM_FIRMWARE).

use super::*;
use std::collections::HashMap;
use std::ffi::CString;

const FIXTURE: &str = include_str!("../tests/audio_chime_stock.txt");
const PCM_LEN: usize = 0x10_0000;
const TILE_LEN: usize = 0x2000;
static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub mod ext {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    pub struct Model {
        pub events: Vec<String>,
        pub present: bool,
        pub status_reads: u32,
        pub reg0: Vec<u32>,
        pub reg0_at: usize,
        pub last_reg: u32,
        pub env: HashMap<String, CString>,
        pub pcm: Vec<u32>,
        pub tile_mem: Vec<u32>,
        pub tile: usize,
        pub releases: u32,
    }

    thread_local!(pub static MODEL: RefCell<Model> = RefCell::new(Model::default()));

    pub fn with<R>(f: impl FnOnce(&mut Model) -> R) -> R {
        MODEL.with(|m| f(&mut m.borrow_mut()))
    }

    /// A pointer into the model's RAM as the recorder writes it.
    fn norm(m: &Model, p: usize) -> String {
        let (pcm, tile) = (m.pcm.as_ptr() as usize, m.tile);
        if (pcm..pcm + PCM_LEN).contains(&p) {
            format!("p{:x}", p - pcm)
        } else if (tile..tile + TILE_LEN).contains(&p) {
            format!("t{:x}", p - tile)
        } else {
            format!("?{p:x}")
        }
    }

    pub fn read64(addr: u32) -> u64 {
        with(|m| {
            let v = match addr {
                MACE_AUDIO if m.present => {
                    let v = (((m.status_reads * 0x7a0) & 0xfe0) << 4) | 2;
                    m.status_reads += 1;
                    v
                }
                CODEC_REPLY if m.last_reg == 0 => {
                    let v = m.reg0[m.reg0_at.min(m.reg0.len() - 1)];
                    m.reg0_at += 1;
                    v
                }
                CODEC_REPLY => 0x1000 + m.last_reg,
                _ => 0,
            };
            m.events.push(format!("rd {addr:x} {v:x}"));
            u64::from(v)
        })
    }

    pub fn write64(hi: u32, lo: u32, addr: u32) {
        with(|m| {
            let mut lo = lo;
            if addr == CODEC_COMMAND {
                m.last_reg = lo >> 17 & 0xff;
            }
            if addr == RING_BASE {
                lo = lo.wrapping_sub(m.tile as u32 & PHYS_MASK);
            }
            m.events.push(format!("wr {addr:x} {hi:x} {lo:x}"));
        })
    }

    fn event(s: String) {
        with(|m| m.events.push(s));
    }

    pub fn sync() {
        event("sync".into());
    }
    pub fn delay_us(us: u32) {
        event(format!("delay {}", us as i32));
    }
    pub fn flush_all() {
        event("flush".into());
    }
    pub fn getenv(name: &'static [u8]) -> *const u8 {
        let name = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
        event(format!("env {name}"));
        with(|m| m.env.get(name).map_or(std::ptr::null(), |s| s.as_ptr() as *const u8))
    }
    pub fn atoi(s: *const u8) -> u32 {
        let text = unsafe { std::ffi::CStr::from_ptr(s as *const _) }.to_str().unwrap();
        match text.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16).unwrap(),
            None => text.strip_prefix('-').map_or_else(|| text.parse().unwrap(), |n| n.parse::<u32>().unwrap().wrapping_neg()),
        }
    }
    pub fn strtoul(s: *const u8) -> u32 {
        atoi(s)
    }
    pub fn tile() -> usize {
        event("tile".into());
        with(|m| m.tile)
    }
    pub fn message(text: &'static [u8]) {
        let text = std::str::from_utf8(&text[..text.len() - 1]).unwrap();
        event(format!("msg {}", text.replace('\n', "\\n")));
    }
    pub fn pcm_base() -> usize {
        with(|m| m.pcm.as_ptr() as usize)
    }
    pub fn memmove(src: *const u8, dst: *mut u8, n: u32) {
        with(|m| {
            let e = format!("mv {} {} {n:x}", norm(m, src as usize), norm(m, dst as usize));
            m.events.push(e);
        });
        unsafe { std::ptr::copy(src, dst, n as usize) };
    }
    pub fn memset_zero(dst: *mut u8, n: i32) {
        with(|m| {
            let e = format!("zero {} {n:x}", norm(m, dst as usize));
            m.events.push(e);
        });
        unsafe { std::ptr::write_bytes(dst, 0, n.max(0) as usize) };
    }
    pub fn lock_release() {
        with(|m| m.releases += 1);
    }
    pub fn divide_by_zero() -> ! {
        panic!("divide by zero");
    }
}

fn fnv(data: impl IntoIterator<Item = u8>, mut h: u64) -> u64 {
    for b in data {
        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
    }
    h
}

const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

struct Case {
    name: String,
    keys: HashMap<String, String>,
}

impl Case {
    fn get(&self, k: &str) -> &str {
        &self.keys[k]
    }
    fn hex(&self, k: &str) -> u64 {
        u64::from_str_radix(self.get(k), 16).unwrap()
    }
}

fn cases() -> Vec<Case> {
    lines("case ")
}

fn lines(prefix: &str) -> Vec<Case> {
    FIXTURE
        .lines()
        .filter_map(|l| l.strip_prefix(prefix))
        .map(|l| {
            let mut words = l.split_whitespace();
            let name = words.next().unwrap().to_string();
            let keys = words.filter_map(|w| w.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            Case { name, keys }
        })
        .collect()
}

/// Run one recorded case on the model; the returned line has the recorder's columns.
fn run(c: &Case) -> String {
    ext::with(|m| {
        *m = ext::Model::default();
        m.present = c.get("present") == "1";
        m.reg0 = c.get("reg0").split(',').map(|v| u32::from_str_radix(v, 16).unwrap()).collect();
        m.env.insert("volume".into(), CString::new(c.get("volume")).unwrap());
        if c.get("audiopass") != "-" {
            m.env.insert("audiopass".into(), CString::new(c.get("audiopass")).unwrap());
        }
        m.pcm = vec![0; PCM_LEN / 4];
        // The ring sits at the tile's second 4 KiB by an OR, so the tile must be aligned as its block is.
        m.tile_mem = vec![0; TILE_LEN / 2];
        m.tile = (m.tile_mem.as_ptr() as usize + TILE_LEN - 1) & !(TILE_LEN - 1);
    });
    *SHADOW.get() = SHADOW_RESET;
    *UNIT.get() = 0;
    *BUMP.get() = 0;
    *RING.get() = 0;
    *NOISE_SEED.get() = c.hex("seed") as u32;
    let mut ret = "-".to_string();
    if c.get("args") == "-" {
        av_volume_init(c.get("tune").parse().unwrap());
    } else {
        let args: Vec<CString> = c.get("args").split('/').map(|a| CString::new(a).unwrap()).collect();
        let mut argv: Vec<*mut u8> = args.iter().map(|a| a.as_ptr() as *mut u8).collect();
        ret = format!("{:x}", play_command(args.len() as u32, argv.as_mut_ptr(), 0, 0));
    }
    ext::with(|m| {
        let events = m.events.join("\n");
        // The words are big-endian in the recording.
        let words = |p: *const u32, n: usize| (0..n).flat_map(|i| unsafe { p.add(i).read() }.to_be_bytes()).collect::<Vec<u8>>();
        let mem = fnv(words(m.tile as *const u32, TILE_LEN / 4), fnv(words(m.pcm.as_ptr(), PCM_LEN / 4), FNV_START));
        let bump = *BUMP.get();
        let bump = if bump == 0 { "-".to_string() } else { format!("{:x}", bump - m.pcm.as_ptr() as usize) };
        format!(
            "ret={ret} events={} ehash={:016x} mem={mem:016x} bump={bump}",
            m.events.len(),
            fnv(events.bytes(), FNV_START)
        )
    })
}

#[test]
fn player_and_codec_match_the_stock_routines() {
    let _lock = LOCK.lock().unwrap();
    let mut wrong = Vec::new();
    let mut ran = 0;
    for c in cases() {
        let plays_a_tune = c.get("events").parse::<u32>().unwrap() > 100;
        if plays_a_tune && !assets::PRESENT {
            continue;
        }
        ran += 1;
        let want = format!(
            "ret={} events={} ehash={:016x} mem={:016x} bump={}",
            c.get("ret"),
            c.get("events"),
            c.hex("ehash"),
            c.hex("mem"),
            c.get("bump")
        );
        let got = run(&c);
        if got != want {
            wrong.push(format!("{}: got {got}, stock {want}", c.name));
        }
    }
    if !assets::PRESENT {
        eprintln!("audio_chime: tune cases skipped (no stock segment)");
    }
    assert!(ran >= 12, "only {ran} cases ran");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_first_voice_starts_from_the_seed_a_stock_boot_leaves() {
    let boot = cases().into_iter().find(|c| c.name == "tune-0-boot-seed").unwrap();
    assert_eq!(boot.hex("seed") as u32, NOISE_SEED_FIRST);
}

#[test]
fn voices_match_the_stock_pluck_routine() {
    let _lock = LOCK.lock().unwrap();
    let voices = lines("voice ");
    assert!(voices.len() >= 8);
    for c in voices {
        let mut region = vec![0u32; 0x400];
        let base = region.as_mut_ptr() as usize;
        let hex = |k: &str| u32::from_str_radix(c.get(k), 16).unwrap();
        let terms: Vec<f32> = c.get("terms").split(',').map(|t| f32::from_bits(u32::from_str_radix(t, 16).unwrap())).collect();
        let voice = Voice {
            length: c.get("length").parse().unwrap(),
            samples: c.get("samples").parse().unwrap(),
            offset: c.get("offset").parse().unwrap(),
            amplitude: f32::from_bits(hex("amp")),
            terms: [terms[0], terms[1], terms[2], terms[3]],
        };
        let mut seed = hex("seed");
        unsafe { pluck(&voice, base, base + hex("work") as usize, &mut seed) };
        // One NaN is as good as another: zero times infinity leaves the machine's choice of payload.
        let canonical = |w: &u32| if w & 0x7f80_0000 == 0x7f80_0000 && w & 0x7f_ffff != 0 { 0x7fc0_0000 } else { *w };
        let bytes: Vec<u8> = region.iter().map(canonical).flat_map(|w| w.to_be_bytes()).collect();
        assert_eq!(format!("{:016x}", fnv(bytes, FNV_START)), c.get("mem"), "{}", c.name);
        assert_eq!(format!("{seed:x}"), c.get("seed-after"), "{}", c.name);
    }
}

#[test]
fn byte_pairs_swap_and_the_pause_hook_runs_once_per_period() {
    let _lock = LOCK.lock().unwrap();
    for len in [0u32, 1, 2, 3, 15, 16, 17, 18, 33, 100] {
        let mut data: Vec<u8> = (0..len as usize + 4).map(|i| i as u8).collect();
        let mut want = data.clone();
        for p in want[..len as usize & !1].chunks_exact_mut(2) {
            p.swap(0, 1);
        }
        ext::with(|m| m.releases = 0);
        swap_pairs(data.as_mut_ptr() as usize, len);
        assert_eq!(data, want, "len {len}");
        assert_eq!(ext::with(|m| m.releases), u32::from(len >= 16), "len {len}");
    }
    let mut data = vec![0u8; 16 * 12];
    *SWAP_SCALE_ON.get() = 1;
    *SWAP_SCALE.get() = 1;
    ext::with(|m| m.releases = 0);
    swap_pairs(data.as_mut_ptr() as usize, data.len() as u32);
    *SWAP_SCALE_ON.get() = 0;
    // Block counts 11 down to 0, a pause where the count divides by 5: 10, 5, 0.
    assert_eq!(ext::with(|m| m.releases), 3);
}

#[test]
fn truncation_follows_the_fpu() {
    assert_eq!(trunc_w_s(1.9), 1);
    assert_eq!(trunc_w_s(-1.9), -1);
    assert_eq!(trunc_w_s(f32::NAN), i32::MAX);
    assert_eq!(trunc_w_s(3.0e9), i32::MAX);
    assert_eq!(trunc_w_s(-3.0e9), i32::MAX);
    assert_eq!(trunc_w_s(-2147483648.0), i32::MIN);
}
