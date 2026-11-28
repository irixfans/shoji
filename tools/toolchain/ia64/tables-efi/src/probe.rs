//! Replays the Windows loader's translation setup one step at a time, running with data translation on after
//! each; the step that breaks SGI's firmware is the last line printed before the console stops.
use super::*;

unsafe extern "C" {
    fn set_rr(addr: u64, value: u64);
    fn set_pkr(index: u64, value: u64);
    fn set_dcr(value: u64);
    fn ptr_d(addr: u64, ps: u64);
    fn ptr_i(addr: u64, ps: u64);
    fn itr_d(slot: u64, pte: u64, ifa: u64, itir: u64);
    fn itr_i(slot: u64, pte: u64, ifa: u64, itir: u64);
    fn spin_dt(ticks: u64, addr: u64, irq: u64) -> u64;
    fn get_itc() -> u64;
}

static BUF: [u64; 8] = [0x1122_3344_5566_7788; 8];

// The loader's insertions, as QEMU's -d mmu logged them.
struct Tr {
    slot: u64,
    va: u64,
    pte: u64,
    ps: u64,
    inst: bool,
}

const REGION7: [Tr; 4] = [
    Tr { slot: 2, va: 0xe000_0000_8800_0000, pte: 0x0010_0000_0800_0661, ps: 26, inst: true },
    Tr { slot: 1, va: 0xe000_0000_8400_0000, pte: 0x0010_0000_0400_0661, ps: 26, inst: true },
    Tr { slot: 4, va: 0xe000_0000_8200_0000, pte: 0x0010_0000_0200_0661, ps: 24, inst: true },
    Tr { slot: 5, va: 0xe000_0000_f000_0000, pte: 0x0013_ffff_fc00_0671, ps: 26, inst: false },
];

// The loader's purges, from QEMU's ia64_mmu_purge trace.
const PURGES: [(u64, u64); 5] = [
    (0xe000_0000_8200_0000, 24),
    (0xe000_0000_8400_0000, 26),
    (0xe000_0000_8800_0000, 26),
    (0x30_7a00_0000, 22),
    (0xe000_0000_f000_0000, 26),
];

// ticks of ar.itc to run with data translation on
const SHORT: u64 = 2_000_000;
const LONG: u64 = 400_000_000;

fn run_dt(out: &mut Con, tag: &str, ticks: u64, irq: bool) {
    let a = BUF.as_ptr() as u64;
    pn!(out, "  {}: dt on, interrupts {}, {} ticks ... ", tag, if irq { "on" } else { "off" }, ticks);
    let (itm0, t0) = unsafe { (get_cr(1), get_itc()) };
    let n = unsafe { spin_dt(ticks, a, irq as u64) };
    let (itm1, t1) = unsafe { (get_cr(1), get_itc()) };
    p!(out, "ok, {} loads, itc +{}, itm {:#x} -> {:#x}", n, t1 - t0, itm0, itm1);
}

fn insert(out: &mut Con, t: &Tr) {
    p!(out, "  itr {} slot {} va {:#x} ps 2^{}", if t.inst { "i+d" } else { "d" }, t.slot, t.va, t.ps);
    unsafe {
        itr_d(t.slot, t.pte, t.va, t.ps << 2);
        if t.inst {
            itr_i(t.slot, t.pte, t.va, t.ps << 2);
        }
    }
}

fn read_tr(out: &mut Con, pal: u64, ty: u64, slot: u64) {
    let (mut buf, mut r) = ([0u64; 4], [0u64; 4]);
    unsafe { pal_stacked(pal, PAL_VM_TR_READ, slot, ty, buf.as_mut_ptr() as u64, r.as_mut_ptr()) };
    pn!(out, "  PAL_VM_TR_READ {}tr[{}] status {} valid {:#x}:", if ty == 0 { 'i' } else { 'd' }, slot, r[0] as i64, r[1]);
    p!(out, " {:#x} {:#x} {:#x} {:#x}", buf[0], buf[1], buf[2], buf[3]);
}

pub fn run(out: &mut Con, pal: u64) {
    let base = BUF.as_ptr() as u64;
    p!(out, "probe: buffer at {:#x}, PAL_PROC {:#x}", base, pal);
    run_dt(out, "step 0 intact", SHORT, false);

    p!(out, "step 1: rr7 = 0x135");
    unsafe { set_rr(7 << 61, 0x135) };
    run_dt(out, "step 1", SHORT, false);

    p!(out, "step 2: protection key registers 0..15 = 0");
    for i in 0..16 {
        unsafe { set_pkr(i, 0) };
    }
    run_dt(out, "step 2", SHORT, false);

    p!(out, "step 3: the loader's purges");
    for (a, ps) in PURGES {
        p!(out, "  ptr.d/i {:#x} 2^{}", a, ps);
        unsafe {
            ptr_d(a, ps);
            ptr_i(a, ps);
        }
    }
    run_dt(out, "step 3", SHORT, false);

    let image = base & !0x3f_ffff;
    p!(out, "step 4: the loader's own 4 MB at {:#x}, slot 7", image);
    let own = Tr { slot: 7, va: image, pte: 0x0010_0000_0000_0661 | image, ps: 22, inst: true };
    insert(out, &own);
    run_dt(out, "step 4", SHORT, false);

    p!(out, "step 5: region 7 translation registers");
    for t in &REGION7 {
        insert(out, t);
        run_dt(out, "step 5", SHORT, false);
    }

    p!(out, "step 6: dcr = 0x7f00");
    unsafe { set_dcr(0x7f00) };
    run_dt(out, "step 6", SHORT, false);

    if pal != 0 {
        read_tr(out, pal, 1, 7);
        read_tr(out, pal, 1, 5);
        read_tr(out, pal, 1, 0);
    }

    let node = Tr { slot: 0, va: 0x30_0000_0000, pte: 0x0010_0030_0000_0661, ps: 28, inst: false };
    p!(out, "step 7: a 256 MB identity translation register over the node's memory, slot 0");
    insert(out, &node);
    if pal != 0 {
        read_tr(out, pal, 1, 0);
    }
    run_dt(out, "step 7", LONG, true);

    p!(out, "step 8: purge it, interrupts on; the console stops here if SGI's handler needs it");
    unsafe { ptr_d(0x30_0000_0000, 28) };
    run_dt(out, "step 8", LONG, true);
    p!(out, "probe: done");
}
