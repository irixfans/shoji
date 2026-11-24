//! Work package g: flash 0x2716c to 0x27ddc. The console serial diagnostic ("serial_pio"), the PCI bus
//! diagnostic ("pcibus_sanity"), the IOC3 enable and console probe, and the Bridge interrupt clear.
//! 0x27abc, 0x27b28 and 0x27b80 are larger than SGI's and sit in the flash tail behind a jump.
//! Behaviour: docs/research/specs/spec-ip27prom-g.md.
#![allow(unsafe_op_in_unsafe_fn)]

use crate::hw::*;
use core::arch::asm;
use core::mem::MaybeUninit;
use core::ptr::{addr_of, addr_of_mut, read_volatile};

// Offsets from the gp table's text pointer (gp - 32512): the messages and names the diagnostics print.
const T_EXCEPTION_BANNER: u64 = 7976;
const T_TOOK_EXCEPTION: u64 = 8024;
const T_BLANK: u64 = 8656;
const T_SERIAL_PIO: u64 = 8824;
const T_RUNNING: u64 = 8840;
const T_NO_BASE_A: u64 = 8896;
const T_FIFO_A: u64 = 8936;
const T_FIFO_B: u64 = 8992;
const T_A_SENT_RECV: u64 = 9048;
const T_B_SENT_RECV: u64 = 9080;
const T_FAILED_N_ERRORS: u64 = 9112;
const T_BRIDGE_FAULT: u64 = 12040;
const T_PCIBUS_SANITY: u64 = 18376;
const T_NO_IOC3_OR_IOC4: u64 = 18392;
const T_NO_BASE_B: u64 = 18440;
const T_EHAR_RESET: u64 = 18480;
const T_WALK_ONE: u64 = 18552;
const T_WALK_ZERO: u64 = 18608;
// Offsets from the gp table's dump-title pointer (gp - 32552).
const D_BOARD: u64 = 16888;
const D_ERRINFO: u64 = 16936;

// Diagnostic result codes.
const E_NO_BASE: u64 = 52;
const E_PCI_WALK: u64 = 54;
const E_FIFO_A: u64 = 55;
const E_FIFO_B: u64 = 56;
const E_EXC_PCI: u64 = 83;
const E_EXC_SERIAL: u64 = 84;
// Flag bits of the diagnostic's first argument; its low nibble is the mode.
const F_PRINT: u64 = 0x01;
const F_VERBOSE: u64 = 0x10;
const F_CONTINUE: u64 = 0x20;
const F_SKIP_RESET_CHECK: u64 = 0x40;
const MODE_SKIP: u64 = 2;
const MODE_ALL: u64 = 3;
const MODE_EXTERNAL: u64 = 4;

// IOC3: PCI identity (vendor 0x10a9, device 3), the serial window and the registers used.
const IOC3_ID: u32 = 0x0003_10a9;
const IOC3_SERIAL_WINDOW: u64 = 0x20000;
const IOC3_UARTA_REGS: u64 = 0x178;
const IOC3_UARTB_MCR: u64 = 0x174;
const IOC3_UARTB_LSR: u64 = 0x175;
const IOC3_UARTA_MCR: u64 = 0x17c;
const IOC3_UARTA_LSR: u64 = 0x17d;
const IOC3_EHAR_H: u64 = 0x140;
const IOC3_EHAR_L: u64 = 0x144;
const IOC3_SIO_CR: u64 = 0x28;
const IOC3_GPCR_S: u64 = 0x34;
const IOC3_REG_3C: u64 = 0x3c;
const IOC3_SIO_CR_VALUE: u32 = 0x7ae5e;
const IOC3_GPCR_S_VALUE: u32 = 0x30_00c0;
const MCR_LOOPBACK: u8 = 0x10;
const LSR_DATA_READY: u8 = 0x01;
const PCI_COMMAND: u64 = 4;
const PCI_LATENCY: u64 = 12;
const PCI_COMMAND_MEM_MASTER: u32 = 6;
const PCI_LATENCY_MAX: u32 = 0xff00;
const DEFAULT_BAUD: u16 = 9600;
// Bridge: the low word of the interrupt reset register, and its clear-everything value.
const BRIDGE_INT_RST_STAT_LO: u64 = 0x114;
const INT_RST_ALL_CLEAR: u32 = 1;

/// Jump buffer of fn_5aee4 (which returns a second time on a fault) and the slot it saves the old
/// fault handler in.
#[repr(C)]
struct Nofault {
    jmp: [u64; 13],
    saved: u64,
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn fn_5aee4(jmp: *mut u64, saved: *mut u64) -> u64;
    fn fn_5af4c(saved: u64);
    // The PROM's printf; each form sets only the registers its format reads.
    #[link_name = "fn_57844"]
    fn printf0(fmt: u64) -> u64;
    #[link_name = "fn_57844"]
    fn printf1(fmt: u64, a1: u64) -> u64;
    #[link_name = "fn_57844"]
    fn printf2(fmt: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_57844"]
    fn printf3(fmt: u64, a1: u64, a2: u64, a3: u64) -> u64;
    fn fn_58a40(name: u64, code: u64, blank: u64) -> u64;
    fn fn_548b0(name: u64, flags: u64);
    fn fn_3ecfc();
    fn fn_3ecb8();
    fn fn_3ec74(board: u64, errinfo: u64);
    fn fn_3e9ac(flags: u64, bridge: u64, dev: u64, name: u64, quick: u64) -> u64;
    fn fn_3e918(bridge: u64, dev: u64) -> u64;
    fn fn_3e7cc(base: u64);
    fn fn_3e824(base: u64);
    fn fn_2712c(base: u64);
    fn fn_27054(base: u64, ch: u64, port: u64);
    fn fn_27074(base: u64, port: u64, name: u64) -> u64;
    fn fn_5ad88(us: u64);
    fn fn_3f6b8(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    fn fn_3ff10(win: u64, cfg: u64, a2: u64, one: u64, a4: u64) -> u64;
    fn fn_27b28(win: u64, cfg: u64) -> u64;
    fn fn_3c674(win: u64, a1: u64, a2: u64, out: *mut u64) -> u64;
    fn fn_55590(buf: *mut u64) -> u64;
}

/// fn_27b80's frame: SGI keeps the Bridge address in the slot after the fault state.
#[repr(C)]
struct Frame27b80 {
    nf: Nofault,
    bridge: u64,
}

/// Reserves `$n` doublewords of frame so the callees' frames sit where they do under SGI's code.
macro_rules! frame_pad {
    ($n:literal) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
    };
}

/// The flash pointer the PROM keeps in its gp table: one gp-relative `ld`, as SGI's code does it.
macro_rules! got {
    (text) => {{
        let v: u64;
        asm!("ld {0}, -32512($gp)", out(reg) v, options(nostack, readonly, pure));
        v
    }};
    (dump_titles) => {{
        let v: u64;
        asm!("ld {0}, -32552($gp)", out(reg) v, options(nostack, readonly, pure));
        v
    }};
}

/// Sign-extended 32-bit load, as `lw` leaves it in a register.
#[inline(always)]
unsafe fn lw(addr: u64) -> u64 {
    rd32(addr) as i32 as i64 as u64
}

#[inline(always)]
unsafe fn arm(nf: *mut Nofault) -> u64 {
    fn_5aee4(addr_of_mut!((*nf).jmp) as *mut u64, addr_of_mut!((*nf).saved))
}

#[inline(always)]
unsafe fn disarm(nf: *mut Nofault) {
    fn_5af4c((*nf).saved)
}

/// What an armed diagnostic reports when it faults: banner, error dumps, then `code`.
#[inline(always)]
unsafe fn exception_exit(nf: *mut Nofault, text: u64, name: u64, code: u64) -> u64 {
    printf1(text + T_EXCEPTION_BANNER, name);
    fn_3ecfc();
    fn_3ecb8();
    let t = got!(dump_titles);
    fn_3ec74(t + D_BOARD, t + D_ERRINFO);
    fn_58a40(name, code, text + T_TOOK_EXCEPTION);
    disarm(nf);
    code
}

/// 0x2716c: the console serial diagnostic ("serial_pio"). Loops 'A'..'N' back through the IOC3's two
/// UARTs. `flags` is the mode (low nibble) and option bits; `bridge` and `dev` name the IOC3's slot.
/// Returns 0 or an error code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2716c")]
#[unsafe(link_section = ".text.fn_2716c")]
pub unsafe extern "C" fn serial_pio_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
    let mode = flags & 0xf;
    let mut flags = flags;
    if mode == MODE_SKIP {
        return 0;
    }
    frame_pad!(10);
    let mut nf = MaybeUninit::<Nofault>::uninit();
    let nf = nf.as_mut_ptr();
    let text = got!(text);
    let name = text + T_SERIAL_PIO;
    if arm(nf) != 0 {
        return exception_exit(nf, text, name, E_EXC_SERIAL);
    }
    let mut verbose = flags & F_VERBOSE != 0 || mode == MODE_ALL;
    let mut cont = flags & F_CONTINUE != 0 || mode == MODE_ALL;
    let fifo_check = flags & F_SKIP_RESET_CHECK == 0;
    let mut external = false;
    let mut announce = flags & F_PRINT != 0;
    if mode == MODE_EXTERNAL {
        flags = 3;
        external = true;
        verbose = true;
        cont = true;
        announce = true;
    }
    if announce {
        printf3(text + T_RUNNING, name, bridge, dev);
    }
    let mut code = 0u64;
    let mut errors = 0u64;
    'done: {
        if fn_3e9ac(flags, bridge, dev, name, 1) != 0 {
            break 'done;
        }
        let r = fn_3e9ac(flags, bridge, dev, name, 0);
        if r != 0 {
            disarm(nf);
            return r;
        }
        let base = fn_3e918(bridge, dev);
        if base == 0 {
            printf1(text + T_NO_BASE_A, name);
            fn_58a40(name, E_NO_BASE, text + T_BLANK);
            disarm(nf);
            return E_NO_BASE;
        }
        fn_2712c(base);
        fn_3e7cc(base);
        let regs = base + IOC3_SERIAL_WINDOW;
        // Port A: loopback on (off for the external-cable mode), then drain or check the receive FIFO.
        let mcr = rd8(regs + IOC3_UARTA_MCR);
        wr8(regs + IOC3_UARTA_MCR, if external { mcr & !MCR_LOOPBACK } else { mcr | MCR_LOOPBACK });
        if !fifo_check {
            if rd8(regs + IOC3_UARTA_LSR) & LSR_DATA_READY != 0 {
                for _ in 0..8 {
                    fn_27074(base, 0, name);
                }
            }
        } else if rd8(regs + IOC3_UARTA_LSR) & LSR_DATA_READY != 0 {
            printf1(text + T_FIFO_A, name);
            return fifo_exit(nf, text, regs, name, E_FIFO_A);
        }
        fn_3e824(base);
        // Port B, the same.
        let mcr = rd8(regs + IOC3_UARTB_MCR);
        wr8(regs + IOC3_UARTB_MCR, if external { mcr & !MCR_LOOPBACK } else { mcr | MCR_LOOPBACK });
        if !fifo_check {
            let _ = rd8(regs + IOC3_UARTB_LSR);
            if rd8(regs + IOC3_UARTB_LSR) & LSR_DATA_READY != 0 {
                for _ in 0..8 {
                    fn_27074(base, 1, name);
                }
            }
        } else if rd8(regs + IOC3_UARTB_LSR) & LSR_DATA_READY != 0 {
            printf1(text + T_FIFO_B, name);
            return fifo_exit(nf, text, regs, name, E_FIFO_B);
        }
        // Send 'A'..'N' out of both ports, 10 us apart.
        let mut c = b'A' as u64;
        while c != b'O' as u64 {
            fn_27054(base, c, 0);
            fn_5ad88(10);
            fn_27054(base, c, 1);
            fn_5ad88(10);
            c += 1;
        }
        // Read them back, port A and then port B. A mismatch on A ORs 0x3b into the code; on B it
        // sets 60.
        let mut sent = b'A' as u64;
        loop {
            let recv = fn_27074(base, 0, name) & 0xff;
            if sent != recv {
                code |= 0x3b;
                errors += 1;
                if verbose {
                    printf3(text + T_A_SENT_RECV, name, sent, recv);
                }
                if !cont {
                    break;
                }
            }
            sent += 1;
            if sent == b'O' as u64 {
                break;
            }
        }
        let mut sent = b'A' as u64;
        loop {
            let recv = fn_27074(base, 1, name) & 0xff;
            if sent != recv {
                errors += 1;
                if verbose {
                    printf3(text + T_B_SENT_RECV, name, sent, recv);
                }
                code = 60;
                if !cont {
                    break;
                }
            }
            sent += 1;
            if sent == b'O' as u64 {
                break;
            }
        }
        if !external {
            wr8(regs + IOC3_UARTA_MCR, rd8(regs + IOC3_UARTA_MCR) & !MCR_LOOPBACK);
            wr8(regs + IOC3_UARTB_MCR, rd8(regs + IOC3_UARTB_MCR) & !MCR_LOOPBACK);
        }
    }
    disarm(nf);
    if errors != 0 {
        printf2(text + T_FAILED_N_ERRORS, name, errors);
        fn_58a40(name, code, text + T_BLANK);
        return code;
    }
    if verbose {
        fn_548b0(name, flags);
    }
    0
}

/// Loopback off on both UARTs, then fail with `code` (receive FIFO not empty after reset).
#[inline(always)]
unsafe fn fifo_exit(nf: *mut Nofault, text: u64, regs: u64, name: u64, code: u64) -> u64 {
    let a = rd8(regs + IOC3_UARTA_MCR);
    wr8(regs + IOC3_UARTA_MCR, a & !MCR_LOOPBACK);
    let b = rd8(regs + IOC3_UARTB_MCR);
    wr8(regs + IOC3_UARTB_MCR, b & !MCR_LOOPBACK);
    fn_58a40(name, code, text + T_BLANK);
    disarm(nf);
    code
}

/// 0x276c4: the PCI bus diagnostic ("pcibus_sanity"). Walks a one, all ones and a zero through the
/// IOC3's 0x144 register. Arguments and result as for `serial_pio_diag`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_276c4")]
#[unsafe(link_section = ".text.fn_276c4")]
pub unsafe extern "C" fn pcibus_sanity_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
    frame_pad!(2);
    let mut nf = MaybeUninit::<Nofault>::uninit();
    let nf = nf.as_mut_ptr();
    let text = got!(text);
    let name = text + T_PCIBUS_SANITY;
    if arm(nf) != 0 {
        return exception_exit(nf, text, name, E_EXC_PCI);
    }
    let mode = flags & 0xf;
    if mode == MODE_SKIP {
        disarm(nf);
        return 0;
    }
    if flags & F_PRINT != 0 {
        printf3(text + T_RUNNING, name, bridge, dev);
    }
    if fn_3e9ac(flags, bridge, dev, name, 1) != 0 {
        printf1(text + T_NO_IOC3_OR_IOC4, name);
        disarm(nf);
        fn_58a40(name, E_NO_BASE, text + T_BLANK);
        return E_NO_BASE;
    }
    let r = fn_3e9ac(flags, bridge, dev, name, 0);
    if r != 0 {
        disarm(nf);
        return r;
    }
    let base = fn_3e918(bridge, dev);
    if base == 0 {
        printf1(text + T_NO_BASE_B, name);
        disarm(nf);
        fn_58a40(name, E_NO_BASE, text + T_BLANK);
        return E_NO_BASE;
    }
    let mut errors = 0u64;
    if flags & F_SKIP_RESET_CHECK == 0 {
        let v = lw(base + IOC3_EHAR_L);
        if v != 0 {
            printf3(text + T_EHAR_RESET, name, 0, v as u32 as u64);
            errors = 1;
        }
    }
    let report = flags & F_VERBOSE != 0 || mode == MODE_ALL;
    let stop = flags & F_CONTINUE == 0 && mode != MODE_ALL;
    // Walk a one through the register.
    let mut bit = 0u32;
    loop {
        let want = (1u32 << bit) as i32 as i64 as u64;
        wr32(base + IOC3_EHAR_L, want as u32);
        let _ = rd32(base + IOC3_EHAR_H);
        let have = lw(base + IOC3_EHAR_L);
        if want != have {
            errors += 1;
            if report {
                printf3(text + T_WALK_ONE, name, want, have as u32 as u64);
            }
            if stop {
                break;
            }
        }
        bit += 1;
        if bit == 32 {
            break;
        }
    }
    // All ones; a mismatch is reported with the walk-zero text.
    wr32(base + IOC3_EHAR_L, 0xffff_ffff);
    let _ = rd32(base + IOC3_EHAR_H);
    let have = lw(base + IOC3_EHAR_L);
    if have != u64::MAX {
        errors += 1;
        if report {
            printf3(text + T_WALK_ZERO, name, 0xffff_ffff, have as u32 as u64);
        }
    }
    // Walk a zero through the register.
    let mut bit = 0u32;
    loop {
        let want = !((1u32 << bit) as i32 as i64 as u64);
        wr32(base + IOC3_EHAR_L, want as u32);
        let _ = rd32(base + IOC3_EHAR_H);
        let have = lw(base + IOC3_EHAR_L);
        if want != have {
            errors += 1;
            if report {
                printf3(text + T_WALK_ZERO, name, !(1u64 << bit), have as u32 as u64);
            }
            if stop {
                break;
            }
        }
        bit += 1;
        if bit == 32 {
            break;
        }
    }
    wr32(base + IOC3_EHAR_L, 0);
    disarm(nf);
    if errors != 0 {
        fn_58a40(name, E_PCI_WALK, text + T_BLANK);
        return E_PCI_WALK;
    }
    if report {
        fn_548b0(name, flags);
    }
    0
}

/// 0x27abc: offset of a PCI device's memory window in the Bridge's address space: devices 0 and 1 at 2
/// and 4 MB, device 2 at 6 MB, then 1 MB each from 7 MB; `bus` adds 16 MB steps. Larger than SGI's
/// function, so it sits in the flash tail behind a jump.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27abc")]
#[unsafe(link_section = ".text.ovf.fn_27abc")]
pub unsafe extern "C" fn pci_window_offset(dev: u64, bus: u64) -> u64 {
    let slot = if (dev as i64) < 3 { dev.wrapping_add(dev).wrapping_add(2) } else { dev.wrapping_add(4) };
    let v = slot.wrapping_add(bus << 4);
    ((v as u32) << 20) as i32 as i64 as u64
}

/// 0x27ae0: enable an IOC3 (memory space, bus master, maximum latency timer) and, when its identity
/// word matches, set its control, GPIO set and 0x3c registers. `regs` is its register window, `cfg` its
/// PCI configuration space.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27ae0")]
#[unsafe(link_section = ".text.fn_27ae0")]
pub unsafe extern "C" fn ioc3_enable(regs: u64, cfg: u64) {
    let id = rd32(cfg);
    let cmd = rd32(cfg + PCI_COMMAND);
    // Keeps the identity constant above the stores so the last store fills the branch's delay slot.
    let mut want = IOC3_ID;
    asm!("/* {0} */", inout(reg) want, options(nostack));
    wr32(cfg + PCI_COMMAND, cmd | PCI_COMMAND_MEM_MASTER);
    wr32(cfg + PCI_LATENCY, PCI_LATENCY_MAX);
    if id == want {
        wr32(regs + IOC3_SIO_CR, IOC3_SIO_CR_VALUE);
        wr32(regs + IOC3_REG_3C, 0);
        wr32(regs + IOC3_GPCR_S, IOC3_GPCR_S_VALUE);
    }
}

/// 0x27b28: a 16-bit value (sign-extended) that fn_3c674 and fn_55590 produce from an IOC3 window.
/// `win` is the window, `cfg` its PCI configuration space; when the identity word at `cfg` is not the
/// IOC3's, SGI's code passes an uninitialised stack word as the window.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27b28")]
#[unsafe(link_section = ".text.ovf.fn_27b28")]
pub unsafe extern "C" fn ioc3_window_value(win: u64, cfg: u64) -> u64 {
    let mut buf = MaybeUninit::<[u64; 2]>::uninit();
    let stale = MaybeUninit::<u64>::uninit();
    let mut a0 = read_volatile(stale.as_ptr());
    if rd32(cfg) == IOC3_ID {
        a0 = win + 0x80000;
    }
    fn_3c674(a0, 663, 5, buf.as_mut_ptr() as *mut u64);
    let v = fn_55590(buf.as_mut_ptr() as *mut u64);
    ((v << 48) as i64 >> 48) as u64
}

/// 0x27b80: clear all Bridge interrupts (write 1 to the low word of its reset register) under a fault
/// handler. Returns 1, or 0 after reporting a fault.
#[inline(never)]
#[unsafe(export_name = "rb_fn_27b80")]
#[unsafe(link_section = ".text.ovf.fn_27b80")]
pub unsafe extern "C" fn bridge_clear_interrupts(bridge: u64) -> u64 {
    let mut fr = MaybeUninit::<Frame27b80>::uninit();
    let fr = fr.as_mut_ptr();
    wr64(addr_of_mut!((*fr).bridge) as u64, bridge);
    if arm(addr_of_mut!((*fr).nf)) != 0 {
        printf0(got!(text) + T_BRIDGE_FAULT);
        disarm(addr_of_mut!((*fr).nf));
        // Keeps the two exits apart: merged, the result lives in a saved register.
        asm!("", options(nomem, nostack));
        return 0;
    }
    wr32(rd64(addr_of!((*fr).bridge) as u64) + BRIDGE_INT_RST_STAT_LO, INT_RST_ALL_CLEAR);
    disarm(addr_of_mut!((*fr).nf));
    1
}

/// 0x27bdc: find the IOC3 on a Bridge slot and fill console records. `a0` is the widget's address
/// word (nasid in bits 39:32, widget in 31:24), `a2` the PCI device number. A record is filled only
/// while its first word is zero: `second` (optional, baud 9600) at once, `rec` once fn_3ff10 accepts the
/// device. Returns nothing (SGI's callers ignore v0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_27bdc")]
#[unsafe(link_section = ".text.fn_27bdc")]
pub unsafe extern "C" fn ioc3_console_probe(a0: u64, a1: u64, a2: u64, rec: u64, second: u64, a5: u64, a6: u64) {
    frame_pad!(6);
    let widget = (a0 >> 24) & 0xff;
    fn_3f6b8(a0, a1, a2, a5);
    let word = (widget << 40) | (((a0 >> 32) & 0xff) << 48) | (a2 << 32);
    let dev = (word >> 32) & 0xff;
    let func = (word >> 39) & 1;
    let widget_field = (word >> 40) & 0xff;
    let high = ((word >> 48) as u16 as i16 as i64 as u64) << 32;
    let slot_win = if dev < 2 { ((dev as u32) << 21) + 0x20_0000 } else { ((dev as u32) << 20) + 0x40_0000 };
    let region = high + (widget_field << 24) + ((-55i64 as u64) << 57);
    let cfg_off = (((dev as u32) << 12) + ((func as u32) << 8) + 0x20000) as i32 as i64 as u64;
    let cfg = region | cfg_off;
    let id = lw(cfg);
    let win = ((func as u32) << 19) as i32 as i64 as u64 | (slot_win as i32 as i64 as u64 | region);
    let mut uart = MaybeUninit::<u64>::uninit();
    if id == IOC3_ID as u64 {
        uart.write(win + (IOC3_SERIAL_WINDOW | IOC3_UARTA_REGS));
    }
    if second != 0 && rd64(second) == 0 {
        wr16(second + 26, 1);
        wr16(second + 24, DEFAULT_BAUD);
        wr64(second, read_volatile(uart.as_ptr()));
        let w = lw(cfg);
        wr64(second + 48, a0);
        wr8(second + 34, widget as u8);
        wr8(second + 35, a2 as u8);
        wr64(second + 8, cfg);
        wr64(second + 16, win);
        wr32(second + 28, w as u32);
    }
    if rd64(rec) == 0 {
        if fn_3ff10(win, cfg, a6, 1, a5) == 0 {
            return;
        }
        wr64(rec, read_volatile(uart.as_ptr()));
        let v = fn_27b28(win, cfg);
        wr16(rec + 26, 1);
        wr16(rec + 24, v as u16);
        let w = lw(cfg);
        wr8(rec + 34, widget as u8);
        wr8(rec + 35, a2 as u8);
        wr64(rec + 8, cfg);
        wr64(rec + 48, a0);
        wr64(rec + 16, win);
        wr32(rec + 28, w as u32);
    }
}
