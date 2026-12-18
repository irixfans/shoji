//! The V12's console install (feature `vpro`, an Octane2): the board reset, its command FIFO and the scan-out size, which a PROM does for
//! the graphics console it hands NT. The sequence is `odsy::startup`'s (odsy `bringup-without-prom.md`, `prom-board-handoff.md`); SGI's
//! microcode and timing tables are left out, which QEMU's model does not need. Each failure is one console line and leaves the board alone.
use core::arch::asm;
use core::ptr::{read_volatile, write_volatile};

use mmio::{Io, Lane};
use odsy::probe::{probe_lane, ProbeError};
use odsy::startup::{start, StartError};
use odsy::{Stall, Window};

use crate::le::{dec, hex, say, KSEG1};

/// The Octane2's V12 sits at widget 11, whose small window is at physical 0x1b000000; HEART is widget 8.
const PHYS: u64 = 0x1b00_0000;
const HEART_WIDGET: u32 = 8;
/// HEART's 52-bit free-running counter, a big-endian doubleword, and its rate (crates/heart `pi::COUNT`, `COUNT_HZ`): the stock PROM's timed waits read it.
const HEART_COUNT: u64 = KSEG1 + 0x0ff2_0000;
const HEART_COUNT_MHZ_X2: u64 = 25;
/// Status.KX: the doubleword accesses below need it, as the layer's and the reset path's do.
const STATUS_KX: u32 = 0x80;

fn status() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $12", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

fn set_status(v: u32) {
    unsafe { asm!(".set push", ".set noat", "mtc0 {0}, $12", "nop", "nop", "nop", "nop", ".set pop", in(reg) v, options(nomem, nostack)) };
}

/// Device space through KSEG1, in the CPU's byte order: widget 11's window is below 512 MiB.
struct Bus;

impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let a = KSEG1 | pa;
        unsafe {
            match bytes {
                1 => u64::from(read_volatile(a as *const u8)),
                2 => u64::from(read_volatile(a as *const u16)),
                4 => u64::from(read_volatile(a as *const u32)),
                _ => read_volatile(a as *const u64),
            }
        }
    }

    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let a = KSEG1 | pa;
        unsafe {
            match bytes {
                1 => write_volatile(a as *mut u8, v as u8),
                2 => write_volatile(a as *mut u16, v as u16),
                4 => write_volatile(a as *mut u32, v as u32),
                _ => write_volatile(a as *mut u64, v),
            }
        }
    }

    fn sync(&mut self) {
        unsafe { asm!("sync", options(nomem, nostack)) };
    }
}

impl Stall for Bus {
    fn stall_us(&mut self, us: u32) {
        let counter = || u64::from_be(unsafe { read_volatile(HEART_COUNT as *const u64) });
        let ticks = u64::from(us) * HEART_COUNT_MHZ_X2 / 2;
        let t0 = counter();
        while counter().wrapping_sub(t0) & ((1 << 52) - 1) < ticks {}
    }
}

fn lane_name(l: Lane) -> &'static [u8] {
    match l {
        Lane::Through => b"Through\0",
        Lane::Xor4 => b"Xor4\0",
        Lane::Reversed => b"Reversed\0",
    }
}

fn probe_error(e: ProbeError) {
    match e {
        ProbeError::NotOdyssey(id) => {
            say(b"identity word 0x\0");
            hex(u64::from(id));
        }
        ProbeError::Revision(r) => {
            say(b"revision \0");
            dec(r);
            say(b" is refused\0");
        }
        ProbeError::NoLane => say(b"no byte-lane rule reads its identity\0"),
        ProbeError::AmbiguousLane => say(b"more than one byte-lane rule reads its identity\0"),
    }
}

/// Starts the board at widget 11 and says what it found.
pub fn install() {
    let status0 = status();
    set_status(status0 | STATUS_KX);
    let mut bus = Bus;
    match probe_lane(&mut bus, PHYS) {
        Err(e) => {
            say(b"VPro: no board at widget 11 (\0");
            probe_error(e);
            say(b")\n\0");
        }
        Ok(lane) => match start(&mut bus, &Window { base: PHYS, lane }, HEART_WIDGET, None) {
            Ok(b) => {
                say(b"VPro: rev \0");
                dec(b.revision);
                say(b", \0");
                dec(b.memory_mb);
                say(b" MB, lane \0");
                say(lane_name(lane));
                say(b"; started without microcode or timing tables\n\0");
            }
            Err(e) => {
                say(b"VPro: start-up failed (\0");
                match e {
                    StartError::Probe(p) => probe_error(p),
                    StartError::SelfTest(w) => {
                        say(b"self-test word 0x\0");
                        hex(u64::from(w));
                    }
                }
                say(b")\n\0");
            }
        },
    }
    set_status(status0);
}
