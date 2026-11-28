//! An EFI application that prints what an operating system loader sees at EFI time: the EFI
//! configuration tables, the ACPI tables behind the RSDP, and the SAL system table. It runs at
//! SGI's EFI shell, where memory is identity mapped, so every table address is read directly. It then
//! prints the translation state, makes the SAL call that unhides the DSDT and SSDTs and prints the tables again.
#![no_std]
#![cfg_attr(feature = "probe", allow(dead_code))]

use core::ffi::c_void;
use core::fmt::{self, Write};

unsafe extern "C" {
    fn get_psr() -> u64;
    fn get_rr(i: u64) -> u64;
    fn get_pkr(i: u64) -> u64;
    fn get_cr(n: u64) -> u64;
    fn pal_static(entry: u64, index: u64, a1: u64, a2: u64, a3: u64, out: *mut u64);
    fn pal_stacked(entry: u64, index: u64, a1: u64, a2: u64, a3: u64, out: *mut u64);
    fn sal_call(entry: u64, gp: u64, index: u64, a1: u64, a2: u64, a3: u64, out: *mut u64);
}

#[repr(C)]
pub struct TextOutput {
    reset: unsafe extern "C" fn(*mut TextOutput, bool) -> usize,
    output_string: unsafe extern "C" fn(*mut TextOutput, *const u16) -> usize,
}

#[repr(C)]
struct ConfigEntry {
    guid: [u8; 16],
    table: u64,
}

/// The EFI 1.10 system table.
#[repr(C)]
pub struct SystemTable {
    signature: u64,
    revision: u32,
    header_size: u32,
    crc32: u32,
    reserved: u32,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: *mut c_void,
    con_in: *mut c_void,
    console_out_handle: *mut c_void,
    con_out: *mut TextOutput,
    std_err_handle: *mut c_void,
    std_err: *mut c_void,
    runtime: *mut c_void,
    boot: *mut c_void,
    entries: usize,
    config: *const ConfigEntry,
}

struct Con(*mut TextOutput);

impl Write for Con {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut buf = [0u16; 128];
        let mut n = 0;
        let flush = |buf: &mut [u16; 128], n: &mut usize| {
            buf[*n] = 0;
            unsafe { ((*self.0).output_string)(self.0, buf.as_ptr()) };
            *n = 0;
        };
        for c in s.chars() {
            if c == '\n' {
                buf[n] = b'\r' as u16;
                n += 1;
            }
            buf[n] = if c.is_ascii() { c as u16 } else { b'?' as u16 };
            n += 1;
            if n >= 124 {
                flush(&mut buf, &mut n);
            }
        }
        flush(&mut buf, &mut n);
        Ok(())
    }
}

macro_rules! p {
    ($w:expr, $($a:tt)*) => {{ let _ = writeln!($w, $($a)*); }};
}
macro_rules! pn {
    ($w:expr, $($a:tt)*) => {{ let _ = write!($w, $($a)*); }};
}

#[cfg(feature = "probe")]
mod probe;

// Firmware tables are not aligned, and IA-64 faults on a misaligned load, so read bytes.
fn rd(a: u64, n: u64) -> u64 {
    let mut v = 0u64;
    for i in 0..n {
        v |= (unsafe { core::ptr::read_volatile((a + i) as *const u8) } as u64) << (8 * i);
    }
    v
}
fn b(a: u64) -> u64 {
    rd(a, 1)
}
fn h(a: u64) -> u64 {
    rd(a, 2)
}
fn w(a: u64) -> u64 {
    rd(a, 4)
}
fn q(a: u64) -> u64 {
    rd(a, 8)
}

fn text(out: &mut Con, a: u64, n: u64) {
    for i in 0..n {
        let c = b(a + i) as u8;
        pn!(out, "{}", if (0x20..0x7f).contains(&c) { c as char } else { '.' });
    }
}

fn sum(a: u64, n: u64) -> u8 {
    (0..n).fold(0u8, |s, i| s.wrapping_add(b(a + i) as u8))
}

fn hexdump(out: &mut Con, a: u64, n: u64) {
    let mut i = 0;
    while i < n {
        pn!(out, "    {:04x}:", i);
        for j in 0..16 {
            if i + j < n {
                pn!(out, " {:02x}", b(a + i + j));
            } else {
                pn!(out, "   ");
            }
        }
        pn!(out, "  ");
        text(out, a + i, (n - i).min(16));
        p!(out, "");
        i += 16;
    }
}

struct Guid(&'static str, u32, u16, u16, [u8; 8]);

const GUIDS: [Guid; 8] = [
    Guid("SAL system table", 0xeb9d2d32, 0x2d88, 0x11d3, [0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d]),
    Guid("ACPI 1.0 RSDP", 0xeb9d2d30, 0x2d88, 0x11d3, [0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d]),
    Guid("ACPI 2.0 RSDP", 0x8868e871, 0xe4f1, 0x11d3, [0xbc, 0x22, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81]),
    Guid("MPS table", 0xeb9d2d2f, 0x2d88, 0x11d3, [0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d]),
    Guid("SMBIOS table", 0xeb9d2d31, 0x2d88, 0x11d3, [0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d]),
    Guid("HCDP/PCDP table", 0xf951938d, 0x620b, 0x42ef, [0x82, 0x79, 0xa8, 0x4b, 0x79, 0x61, 0x78, 0x97]),
    Guid("debug image info table", 0x49152e77, 0x1ada, 0x4764, [0xb7, 0xa2, 0x7a, 0xfe, 0xfe, 0xd9, 0x5e, 0x8b]),
    Guid("PCI option ROM table", 0x7462660f, 0x1cbd, 0x48da, [0xad, 0x11, 0x91, 0x71, 0x79, 0x13, 0x83, 0x1c]),
];

fn guid_name(a: u64) -> &'static str {
    for g in &GUIDS {
        if w(a) == g.1 as u64 && h(a + 4) == g.2 as u64 && h(a + 6) == g.3 as u64
            && (0..8).all(|i| b(a + 8 + i) == g.4[i as usize] as u64)
        {
            return g.0;
        }
    }
    "unknown"
}

fn print_guid(out: &mut Con, a: u64) {
    pn!(out, "{:08x}-{:04x}-{:04x}-", w(a), h(a + 4), h(a + 6));
    pn!(out, "{:02x}{:02x}-", b(a + 8), b(a + 9));
    for i in 10..16 {
        pn!(out, "{:02x}", b(a + i));
    }
}

fn sig4(a: u64) -> [u8; 4] {
    [b(a) as u8, b(a + 1) as u8, b(a + 2) as u8, b(a + 3) as u8]
}

fn is_sig(a: u64, s: &[u8; 4]) -> bool {
    sig4(a) == *s
}

fn print_header(out: &mut Con, a: u64) -> u64 {
    let len = w(a + 4);
    pn!(out, "  {}{}{}{} at {:#x} length {:#x} revision {} checksum ", b(a) as u8 as char, b(a + 1) as u8 as char,
        b(a + 2) as u8 as char, b(a + 3) as u8 as char, a, len, b(a + 8));
    p!(out, "{}", if len < 36 || len > 0x100000 { "n/a" } else if sum(a, len) == 0 { "ok" } else { "BAD" });
    pn!(out, "    OEM id '");
    text(out, a + 10, 6);
    pn!(out, "' table id '");
    text(out, a + 16, 8);
    pn!(out, "' (");
    for i in 0..8 {
        pn!(out, "{:02x}", b(a + 16 + i));
    }
    p!(out, ") OEM rev {:#x} creator '{:08x}' rev {:#x}", w(a + 24), w(a + 28), w(a + 32));
    len
}

fn gas(out: &mut Con, name: &str, a: u64) {
    p!(out, "    {:<18} space {} width {} offset {} access {} address {:#x}", name, b(a), b(a + 1), b(a + 2), b(a + 3), q(a + 4));
}

fn madt(out: &mut Con, a: u64, len: u64) {
    p!(out, "    local APIC address {:#x} flags {:#x}", w(a + 36), w(a + 40));
    let (mut o, mut counts) = (44u64, [0u32; 16]);
    while o + 2 <= len {
        let (t, l) = (b(a + o), b(a + o + 1));
        if l < 2 {
            p!(out, "    entry at +{:#x}: length {} (stops)", o, l);
            break;
        }
        counts[(t as usize).min(15)] += 1;
        match t {
            7 => p!(out, "    local SAPIC len {} acpi id {} sapic id {} eid {} flags {:#x}", l, b(a + o + 2),
                b(a + o + 3), b(a + o + 4), w(a + o + 8)),
            _ => {
                pn!(out, "    entry type {} len {}:", t, l);
                for i in 2..l.min(24) {
                    pn!(out, " {:02x}", b(a + o + i));
                }
                p!(out, "");
            }
        }
        o += l;
    }
    p!(out, "    entries by type: local SAPIC {}, I/O SAPIC {}, I/O APIC {}, local APIC {}, override {}, NMI {}, other {}",
        counts[7], counts[6], counts[1], counts[0], counts[2], counts[3],
        counts.iter().sum::<u32>() - counts[7] - counts[6] - counts[1] - counts[0] - counts[2] - counts[3]);
}

fn srat(out: &mut Con, a: u64, len: u64) {
    p!(out, "    reserved {:#x} {:#x}", w(a + 36), q(a + 40));
    let mut o = 48u64;
    while o + 2 <= len {
        let (t, l) = (b(a + o), b(a + o + 1));
        if l < 2 {
            break;
        }
        match t {
            0 => p!(out, "    processor: domain {} sapic id {} eid {} flags {:#x} (domain high {:#x})",
                b(a + o + 2) | rd(a + o + 9, 3) << 8, b(a + o + 3), b(a + o + 8), w(a + o + 4), rd(a + o + 9, 3)),
            1 => p!(out, "    memory: domain {} base {:#x} length {:#x} flags {:#x}", w(a + o + 2), q(a + o + 8),
                q(a + o + 16), w(a + o + 28)),
            _ => p!(out, "    entry type {} len {}", t, l),
        }
        o += l;
    }
}

fn slit(out: &mut Con, a: u64) {
    let n = q(a + 36);
    p!(out, "    {} localities", n);
    for i in 0..n.min(32) {
        pn!(out, "   ");
        for j in 0..n.min(32) {
            pn!(out, " {:3}", b(a + 44 + i * n + j));
        }
        p!(out, "");
    }
}

fn fadt(out: &mut Con, a: u64, len: u64) {
    p!(out, "    FACS {:#x} DSDT {:#x} PM profile {} SCI vector {:#x} SMI command {:#x}", w(a + 36), w(a + 40),
        b(a + 45), h(a + 46), w(a + 48));
    p!(out, "    PM1a event {:#x} control {:#x} timer {:#x} GPE0 {:#x} (lengths {}/{}/{}/{})", w(a + 56), w(a + 64),
        w(a + 76), w(a + 80), b(a + 88), b(a + 89), b(a + 91), b(a + 92));
    p!(out, "    C2 latency {} C3 latency {} flags {:#x} boot arch {:#x}", h(a + 96), h(a + 98), w(a + 112), h(a + 109));
    if len >= 244 {
        p!(out, "    X_FIRMWARE_CTRL {:#x} X_DSDT {:#x}", q(a + 132), q(a + 140));
        gas(out, "X_PM1a_EVT_BLK", a + 148);
        gas(out, "X_PM1a_CNT_BLK", a + 172);
        gas(out, "X_PM_TMR_BLK", a + 208);
        gas(out, "X_GPE0_BLK", a + 220);
        gas(out, "RESET_REG", a + 116);
    }
}

fn facs(out: &mut Con, a: u64) {
    if is_sig(a, b"FACS") {
        p!(out, "  FACS at {:#x} length {:#x} version {} hardware signature {:#x}", a, w(a + 4), b(a + 32), w(a + 8));
    } else {
        p!(out, "  FACS at {:#x}: signature is not FACS", a);
    }
}

fn aml(out: &mut Con, a: u64, len: u64) {
    p!(out, "    AML body {} bytes", len.saturating_sub(36));
    hexdump(out, a + 36, len.saturating_sub(36).min(256));
}

/// Prints one table and returns its signature.
fn table(out: &mut Con, a: u64) -> [u8; 4] {
    let s = sig4(a);
    let len = print_header(out, a);
    if len < 36 || len > 0x100000 {
        return s;
    }
    match &s {
        b"APIC" => madt(out, a, len),
        b"SRAT" => srat(out, a, len),
        b"SLIT" => slit(out, a),
        b"FACP" => fadt(out, a, len),
        b"DSDT" | b"SSDT" => aml(out, a, len),
        _ => hexdump(out, a + 36, (len - 36).min(64)),
    }
    s
}

fn acpi(out: &mut Con, rsdp: u64) {
    p!(out, "\nACPI 2.0 RSDP at {:#x}", rsdp);
    pn!(out, "  signature '");
    text(out, rsdp, 8);
    pn!(out, "' OEM id '");
    text(out, rsdp + 9, 6);
    let rev = b(rsdp + 15);
    p!(out, "' revision {} checksum {}", rev, if sum(rsdp, 20) == 0 { "ok" } else { "BAD" });
    p!(out, "  RSDT {:#x} XSDT {:#x} length {:#x} extended checksum {}", w(rsdp + 16), q(rsdp + 24), w(rsdp + 20),
        if rev >= 2 && sum(rsdp, w(rsdp + 20).min(64)) == 0 { "ok" } else { "BAD" });
    let xsdt = q(rsdp + 24);
    if xsdt == 0 {
        p!(out, "  no XSDT");
        return;
    }
    p!(out, "\nXSDT");
    let len = print_header(out, xsdt);
    let n = len.saturating_sub(36) / 8;
    p!(out, "    {} entries:", n);
    let (mut dsdt_listed, mut fadt_at, mut ssdts) = (false, 0u64, 0u32);
    for i in 0..n.min(32) {
        let t = q(xsdt + 36 + 8 * i);
        p!(out, "    [{}] {:#x} '{}{}{}{}'", i, t, b(t) as u8 as char, b(t + 1) as u8 as char, b(t + 2) as u8 as char,
            b(t + 3) as u8 as char);
    }
    for i in 0..n.min(32) {
        let t = q(xsdt + 36 + 8 * i);
        p!(out, "");
        let s = table(out, t);
        match &s {
            b"DSDT" => dsdt_listed = true,
            b"SSDT" => ssdts += 1,
            b"FACP" => fadt_at = t,
            _ => {}
        }
    }
    p!(out, "");
    if fadt_at != 0 {
        facs(out, q(fadt_at + 132));
        let d = if q(fadt_at + 140) != 0 { q(fadt_at + 140) } else { w(fadt_at + 40) };
        if d != 0 {
            p!(out, "\nDSDT named by the FADT");
            table(out, d);
            // the header's creator revision is nonzero where the length says no AML: show what follows
            p!(out, "    bytes after the header, as the memory holds them:");
            hexdump(out, d + 36, 0x380);
        }
        p!(out, "\nsummary: XSDT entries {}, DSDT listed in XSDT {}, SSDTs {}, FADT DSDT {:#x}, X_DSDT {:#x}", n,
            dsdt_listed, ssdts, w(fadt_at + 40), q(fadt_at + 140));
    }
}

fn sal(out: &mut Con, a: u64) -> (u64, u64, u64) {
    let (mut pal, mut sal_proc, mut sal_gp) = (0u64, 0u64, 0u64);
    p!(out, "\nSAL system table at {:#x}", a);
    pn!(out, "  signature '");
    text(out, a, 4);
    let (size, entries) = (w(a + 4), h(a + 10));
    p!(out, "' size {:#x} checksum {}", size, if sum(a, 0x60) == 0 { "ok" } else { "BAD" });
    p!(out, "  SAL spec revision {:#06x} entries {} SAL_A {:#06x} SAL_B {:#06x}", h(a + 8), entries, h(a + 20), h(a + 22));
    pn!(out, "  OEM id '");
    text(out, a + 24, 32);
    pn!(out, "' product id '");
    text(out, a + 56, 32);
    p!(out, "'");
    let mut o = 0x60u64;
    for i in 0..entries {
        let t = b(a + o);
        let l = match t {
            0 => 48,
            1 | 3 => 32,
            2 | 4 | 5 => 16,
            _ => {
                p!(out, "  [{}] unknown type {}: stops", i, t);
                break;
            }
        };
        let e = a + o;
        match t {
            0 => {
                (pal, sal_proc, sal_gp) = (q(e + 8), q(e + 16), q(e + 24));
                p!(out, "  [{}] entry point: PAL_PROC {:#x} SAL_PROC {:#x} SAL gp {:#x}", i, pal, q(e + 16), q(e + 24))
            }
            1 => p!(out, "  [{}] memory descriptor", i),
            2 => p!(out, "  [{}] platform features: {:#04x}", i, b(e + 1)),
            3 => p!(out, "  [{}] translation register: type {} number {} virtual {:#x} page size 2^{} ({:#x})", i, b(e + 1),
                b(e + 2), q(e + 8), q(e + 16), q(e + 16)),
            4 => {
                let (n, d) = (w(e + 4), q(e + 8));
                p!(out, "  [{}] PTC coherence domains: {} at {:#x}", i, n, d);
                for k in 0..(n as u64).min(8) {
                    let (c, ids) = (q(d + 16 * k), q(d + 16 * k + 8));
                    pn!(out, "      domain {}: {} processors, ids", k, c);
                    for m in 0..c.min(8) {
                        pn!(out, " {:#x}", h(ids + 2 * m));
                    }
                    p!(out, "");
                }
            }
            _ => p!(out, "  [{}] AP wake-up: mechanism {} vector {:#x}", i, b(e + 1), q(e + 8)),
        }
        o += l;
    }
    (pal, sal_proc, sal_gp)
}

/// PAL_PROC from the SAL system table, or 0.
#[cfg(feature = "probe")]
fn find_pal(st: &SystemTable) -> u64 {
    for i in 0..st.entries as u64 {
        let e = st.config as u64 + 24 * i;
        if guid_name(e) != "SAL system table" {
            continue;
        }
        let a = q(e + 16);
        let mut o = 0x60u64;
        for _ in 0..h(a + 10) {
            let t = b(a + o);
            if t == 0 {
                return q(a + o + 8);
            }
            o += match t {
                0 => 48,
                1 | 3 => 32,
                2 | 4 | 5 => 16,
                _ => return 0,
            };
        }
    }
    0
}

const SAL_SET_OS_FEATURE_SET: u64 = 0x0200_0066;
const PAL_VM_SUMMARY: u64 = 8;
const PAL_VM_TR_READ: u64 = 261;

fn show_pte(out: &mut Con, pte: u64, itir: u64, ifa: u64, rid: u64) {
    let ps = itir >> 2 & 0x3f;
    p!(out, " va {:#018x} rid {:#08x} ps 2^{} key {:#x} pte {:#018x} (p {} ma {} a {} d {} pl {} ar {} pa {:#x})",
        ifa & !0xfff, rid >> 8 & 0xff_ffff, ps, itir >> 8 & 0xff_ffff, pte, pte & 1, pte >> 2 & 7, pte >> 5 & 1,
        pte >> 6 & 1, pte >> 7 & 3, pte >> 9 & 7, pte & 0x0003_ffff_ffff_f000);
}

/// The translation state at EFI time: what the loader finds before it rewrites any of it.
fn vm(out: &mut Con, pal: u64) {
    p!(out, "\ntranslation state");
    let (dcr, pta, iva) = unsafe { (get_cr(0), get_cr(8), get_cr(25)) };
    p!(out, "  cr.dcr {:#x}  cr.pta {:#x} (ve {} size 2^{})  cr.iva {:#x}", dcr, pta, pta & 1, pta >> 2 & 0x3f, iva);
    for i in 0..8u64 {
        let v = unsafe { get_rr(i << 61) };
        p!(out, "  rr{} {:#018x}  rid {:#x} ps 2^{} ve {}", i, v, v >> 8 & 0xff_ffff, v >> 2 & 0x3f, v & 1);
    }
    for i in 0..16u64 {
        let v = unsafe { get_pkr(i) };
        p!(out, "  pkr{:<2} {:#018x}  key {:#x} valid {} wd {} rd {} xd {}", i, v, v >> 8 & 0xff_ffff, v & 1, v >> 1 & 1,
            v >> 2 & 1, v >> 3 & 1);
    }
    if pal == 0 {
        p!(out, "  no PAL_PROC, no PAL calls");
        return;
    }
    let mut r = [0u64; 4];
    unsafe { pal_static(pal, PAL_VM_SUMMARY, 0, 0, 0, r.as_mut_ptr()) };
    p!(out, "  PAL_VM_SUMMARY status {} info1 {:#x} info2 {:#x}", r[0] as i64, r[1], r[2]);
    if r[0] != 0 {
        return;
    }
    let (i1, i2) = (r[1], r[2]);
    let (max_pkr, max_dtr, max_itr) = (i1 >> 16 & 0xff, i1 >> 32 & 0xff, i1 >> 40 & 0xff);
    p!(out, "    vw {} phys address bits {} key bits {} max pkr {} hash tag id {} max dtr {} max itr {} unique tcs {} tc levels {}",
        i1 & 1, i1 >> 1 & 0x7f, i1 >> 8 & 0xff, max_pkr, i1 >> 24 & 0xff, max_dtr, max_itr, i1 >> 48 & 0xff, i1 >> 56);
    p!(out, "    implemented va msb {} rid bits {}", i2 & 0xff, i2 >> 8 & 0xff);
    for ty in 0..2u64 {
        let n = if ty == 0 { max_itr } else { max_dtr };
        let (mut last, mut same) = (([0u64; 4], [0u64; 4]), 0);
        for slot in 0..=n {
            let mut buf = [0u64; 4];
            let mut r = [0u64; 4];
            unsafe { pal_stacked(pal, PAL_VM_TR_READ, slot, ty, buf.as_mut_ptr() as u64, r.as_mut_ptr()) };
            if slot > 0 && (buf, r) == last {
                if slot == n {
                    p!(out, "  {}tr[{}..{}] read the same as slot {}", if ty == 0 { 'i' } else { 'd' }, same, slot, same - 1);
                }
                continue;
            }
            if slot > same {
                p!(out, "  {}tr[{}..{}] read the same as slot {}", if ty == 0 { 'i' } else { 'd' }, same, slot - 1, same - 1);
            }
            last = (buf, r);
            same = slot + 1;
            pn!(out, "  {}tr[{}] status {} valid mask {:#x}", if ty == 0 { 'i' } else { 'd' }, slot, r[0] as i64, r[1]);
            if r[0] != 0 {
                p!(out, "");
            } else if buf[2] & 1 == 0 {
                p!(out, " empty (raw {:#x} {:#x} {:#x} {:#x})", buf[0], buf[1], buf[2], buf[3]);
            } else {
                show_pte(out, buf[0], buf[1], buf[2], buf[3]);
            }
        }
    }
}

fn efi_main(out: &mut Con, st: &SystemTable) {
    p!(out, "ia64-tables: what SGI's firmware publishes at EFI time");
    pn!(out, "EFI system table at {:#x}, signature {:#x} revision {}.{:02} header {} bytes, firmware '",
        st as *const _ as u64, st.signature, st.revision >> 16, st.revision & 0xffff, st.header_size);
    let mut v = st.firmware_vendor as u64;
    while v != 0 && h(v) != 0 {
        pn!(out, "{}", h(v) as u8 as char);
        v += 2;
    }
    p!(out, "' revision {:#x}", st.firmware_revision);
    let psr = unsafe { get_psr() };
    p!(out, "processor status at entry {:#x} (dt {}, it {}, rt {}, ic {}, be {})", psr, psr >> 17 & 1,
        psr >> 36 & 1, psr >> 27 & 1, psr >> 13 & 1, psr >> 1 & 1);
    p!(out, "\nconfiguration tables: {}", st.entries);
    let (mut rsdp, mut salt) = (0u64, 0u64);
    for i in 0..st.entries as u64 {
        let e = st.config as u64 + 24 * i;
        let name = guid_name(e);
        pn!(out, "  [{}] ", i);
        print_guid(out, e);
        p!(out, " {:#x}  {}", q(e + 16), name);
        match name {
            "ACPI 2.0 RSDP" => rsdp = q(e + 16),
            "SAL system table" => salt = q(e + 16),
            "HCDP/PCDP table" => {
                let t = q(e + 16);
                let len = w(t + 4);
                pn!(out, "      '");
                text(out, t, 4);
                p!(out, "' length {:#x} revision {}", len, b(t + 8));
                hexdump(out, t, len.min(64) as u64);
            }
            _ => {}
        }
    }
    if rsdp != 0 {
        acpi(out, rsdp);
    } else {
        p!(out, "\nno ACPI 2.0 RSDP");
    }
    let (mut pal, mut sproc, mut sgp) = (0, 0, 0);
    if salt != 0 {
        (pal, sproc, sgp) = sal(out, salt);
    } else {
        p!(out, "\nno SAL system table");
    }
    vm(out, pal);
    if sproc != 0 && rsdp != 0 {
        let mut r = [0u64; 4];
        unsafe { sal_call(sproc, sgp, SAL_SET_OS_FEATURE_SET, 2, 0, 0, r.as_mut_ptr()) };
        p!(out, "\nSAL_SET_OS_FEATURE_SET ({:#x}) feature 2: status {} ({:#x} {:#x} {:#x})", SAL_SET_OS_FEATURE_SET,
            r[0] as i64, r[1], r[2], r[3]);
        acpi(out, rsdp);
    }
    p!(out, "\nia64-tables: done");
}

#[unsafe(no_mangle)]
pub extern "C" fn _entry(_image: *mut c_void, st: *const SystemTable) -> usize {
    let st = unsafe { &*st };
    #[cfg(feature = "probe")]
    probe::run(&mut Con(st.con_out), find_pal(st));
    #[cfg(not(feature = "probe"))]
    efi_main(&mut Con(st.con_out), st);
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
