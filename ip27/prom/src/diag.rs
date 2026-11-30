//! diag subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unsafe_op_in_unsafe_fn, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use crate::hw::{*, rd32, rd64, rd8, wr32, wr64, wr8};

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

macro_rules! S_DIAG_NAME { () => { pool_a(0x6ff00) }; }

macro_rules! S_DIAG_EXC { () => { pool_a(0x6ff10) }; }

macro_rules! S_ERRSTATE_BEGIN { () => { pool_b(0x6a1e0) }; }

macro_rules! S_ERRSTATE_END { () => { pool_b(0x6a210) }; }

macro_rules! S_TOOK_EXC { () => { pool_a(0x6ff40) }; }

macro_rules! S_RUNNING { () => { pool_a(0x6ff58) }; }

macro_rules! S_QLOGIC { () => { pool_a(0x6ff88) }; }

macro_rules! S_DEVICE_LINE { () => { pool_a(0x6ff98) }; }

macro_rules! S_CMD_MISCOMPARE { () => { pool_a(0x6fff8) }; }

macro_rules! S_BAR_MISCOMPARE { () => { pool_a(0x70078) }; }

macro_rules! S_NO_IOC3 { () => { pool_a(0x70150) }; }

macro_rules! S_QLOGIC_COUNT { () => { pool_a(0x70178) }; }

macro_rules! S_SPACE { () => { pool_a(0x701b8) }; }

macro_rules! S_UNKNOWN { () => { pool_b(0x6ccc8) }; }

macro_rules! S_IOC3 { () => { pool_c(0x5dff8) }; }

/// `ld` from SGI's global-pointer table, which holds the addresses and strings the PROM uses.
macro_rules! got_x {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// `ld` from SGI's global-pointer table, which holds every register address and string base.
macro_rules! got_l2 {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

const T_BLANK: u64 = 8656;

const T_SERIAL_PIO: u64 = 8824;

const T_RUNNING: u64 = 8840;

const T_NO_BASE_A: u64 = 8896;

const T_FIFO_A: u64 = 8936;

const T_FIFO_B: u64 = 8992;

const T_A_SENT_RECV: u64 = 9048;

const T_B_SENT_RECV: u64 = 9080;

const T_FAILED_N_ERRORS: u64 = 9112;

const T_PCIBUS_SANITY: u64 = 18376;

const T_NO_IOC3_OR_IOC4: u64 = 18392;

const T_NO_BASE_B: u64 = 18440;

const T_EHAR_RESET: u64 = 18480;

const T_WALK_ONE: u64 = 18552;

const T_WALK_ZERO: u64 = 18608;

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

const IOC3_SERIAL_WINDOW: u64 = 0x20000;

const IOC3_UARTB_MCR: u64 = 0x174;

const IOC3_UARTB_LSR: u64 = 0x175;

const IOC3_UARTA_MCR: u64 = 0x17c;

const IOC3_UARTA_LSR: u64 = 0x17d;

const IOC3_EHAR_H: u64 = 0x140;

const IOC3_EHAR_L: u64 = 0x144;

const MCR_LOOPBACK: u8 = 0x10;

const LSR_DATA_READY: u8 = 0x01;

/// Jump buffer of fn_5aee4 (which returns a second time on a fault) and the slot it saves the old
/// fault handler in.
#[repr(C)]
struct Nofault {
    jmp: [u64; 13],
    saved: u64,
}

/// Sign-extended 32-bit load, as `lw` leaves it in a register.
#[inline(always)]
unsafe fn lw(addr: u64) -> u64 {
    rd32(addr) as i32 as i64 as u64
}

#[inline(always)]
unsafe fn arm(nf: *mut Nofault) -> u64 {
    names::set_handler(addr_of_mut!((*nf).jmp) as u64, addr_of_mut!((*nf).saved) as u64)
}

#[inline(always)]
unsafe fn disarm(nf: *mut Nofault) {
    names::set_handler_plain(rd64(addr_of_mut!((*nf).saved) as u64))
}

/// What an armed diagnostic reports when it faults: banner, error dumps, then `code`.
#[inline(always)]
unsafe fn exception_exit(nf: *mut Nofault, text: u64, name: u64, code: u64) -> u64 {
    names::console_printf(text + T_EXCEPTION_BANNER, name);
    names::print_exception_registers();
    names::print_all_error_nodes();
    let t = got!(dump_titles);
    names::print_error_nodes(t + D_BOARD, t + D_ERRINFO);
    names::report_diag_failure(name, code, text + T_TOOK_EXCEPTION);
    disarm(nf);
    code
}

/// Loopback off on both UARTs, then fail with `code` (receive FIFO not empty after reset).
#[inline(always)]
unsafe fn fifo_exit(nf: *mut Nofault, text: u64, regs: u64, name: u64, code: u64) -> u64 {
    let a = rd8(regs + IOC3_UARTA_MCR);
    wr8(regs + IOC3_UARTA_MCR, a & !MCR_LOOPBACK);
    let b = rd8(regs + IOC3_UARTB_MCR);
    wr8(regs + IOC3_UARTB_MCR, b & !MCR_LOOPBACK);
    names::report_diag_failure(name, code, text + T_BLANK);
    disarm(nf);
    code
}

// Offsets from the gp table's text pointer (gp - 32512): the messages and names the diagnostics print.
const T_EXCEPTION_BANNER: u64 = 7976;

const T_TOOK_EXCEPTION: u64 = 8024;

// Offsets from the gp table's dump-title pointer (gp - 32552).
const D_BOARD: u64 = 16888;

const D_ERRINFO: u64 = 16936;

const PCI_CFG_SLOT_BASE: u64 = 0x2_0000;

const PCI_CFG_SLOT_STRIDE: u64 = 0x1000;

const PCI_CFG_STATUS_CMD: u64 = 0x04;

const PCI_CFG_CLASS_REV: u64 = 0x08;

const PCI_CFG_BAR0: u64 = 0x10;

// PCI ids (device << 16 | vendor).
const PCI_ID_IOC3: u32 = 0x0003_10a9;

const PCI_ID_QLOGIC: u32 = 0x1020_1077;

#[inline(always)]
unsafe fn pool_a(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_A>() + (flash - 0x6dfe8) }
}

#[inline(always)]
unsafe fn pool_b(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_B>() + (flash - 0x65fe8) }
}

#[inline(always)]
unsafe fn pool_c(flash: u64) -> u64 {
    unsafe { gp_ptr::<GP_STRINGS_C>() + (flash - 0x5dfe8) }
}

// SGI's code finds its constants through a pointer table addressed from gp (flash 0xe5028).
const GP_STRINGS_A: i64 = -31184; // string pool at flash 0x6dfe8

const GP_STRINGS_B: i64 = -31200; // string pool at flash 0x65fe8

const GP_STRINGS_C: i64 = -31216; // string pool at flash 0x5dfe8

// SGI's own strings, read in place from the flash image through the pools above.
/// The doubleword at `gp + OFF`, the way SGI's code loads its pointer-table entries.
#[inline(always)]
unsafe fn gp_ptr<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { core::arch::asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nomem, nostack, preserves_flags, pure)) };
    v
}

const PI_BASE: u32 = 0x0180_0000; // processor interface registers (PI)

// II registers (offset in the II block; chips lists them at 0x400000 plus this).
const IIO_WCR: u64 = 0x20;

const PI_INT_PEND_MOD: u64 = 0x90;

const PI_INT_PEND0: u64 = 0x98;

const BR_WID_STAT: u64 = 0x0c;

const BR_WID_CONTROL: u64 = 0x24;

const BR_WID_REQ_TIMEOUT: u64 = 0x2c;

const BR_WID_INT_UPPER: u64 = 0x34;

const BR_WID_INT_LOWER: u64 = 0x3c;

const BR_SCRATCH_7C: u64 = 0x7c; // slot 0x78, not named in chips

const BR_INT_STATUS: u64 = 0x104;

const BR_INT_ENABLE: u64 = 0x10c;

const BR_INT_RST_STAT: u64 = 0x114;

const BR_INT_HOST_ERR: u64 = 0x12c;

const BR_DEVICE_0: u64 = 0x204; // device(n) at 0x204 + 8 * n

// Part numbers in the widget id register (bits 27:12).
const PART_BRIDGE: i64 = 0xc002;

const PART_XBRIDGE: u64 = 0xd002;

const PART_PIC: u64 = 0xd102;

const PART_PBRIDGE: u64 = 0xd112;

// Message text stays in SGI's image: flash addresses of its strings, read by printf.
const MSG: u64 = 0xc000_0000_1fc6_dfe8;

const MSG2: u64 = 0xc000_0000_1fc6_5fe8;

/// A 32-bit load as the register holds it: sign-extended to 64 bits.
#[inline(always)]
unsafe fn lw_j(addr: u64) -> u64 {
    unsafe { rd32(addr) as i32 as i64 as u64 }
}

/// Uncached I/O address of a register window on node `nasid`.
#[inline(always)]
fn node_window(nasid: u64, window: u32) -> u64 {
    (nasid << 32) + (opaque(0x9200_0000u32 as i32 as i64 as u64) << 32 | opaque(window as u64))
}

#[inline(always)]
fn ii(nasid: u64) -> u64 {
    node_window(nasid, II_BASE)
}

// Hub register windows. A node's registers are reached at `nasid << 32` added to these bases.
const II_BASE: u32 = 0x01c0_0000; // I/O interface registers (II), the node-indexed alias

/// `x`, opaque to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

const POOL_A: u64 = FL + 0x6dfe8;

const POOL_B: u64 = FL + 0x65fe8;

/// Where the PROM keeps its scratch buffers: a table of 64-bit slots in flash.
const SLOT_TABLE: u64 = FL + 0xd4cc8;

const FL: u64 = 0xc000_0000_1fc0_0000;

const POOL_C: u64 = FL + 0x5dfe8;

/// The failure line of a diagnostic: the time and processor (0x569a8, 0x5aa80) to 0x53744 under the test's name, then the
/// code's text to 0x58a40.
#[inline(always)]
unsafe fn report(name: u64, code: u64) {
    unsafe {
        let t = names::slot_nibble();
        let cpu = names::cpu_number();
        names::print_hub_diag_failure(name, (t as u64), cpu);
        let msg = names::error_code_text(code);
        names::report_diag_failure(name, code, msg);
    }
}

const GOT_POOL_B: i32 = -31000; // flash 0x65fe8, second string base

const GOT_PI_WAIT_STATE: i32 = -30864; // LOCAL + 0x90

const B_L2_TEXT: u64 = 19840;

const B_L2_NO_RECV: u64 = 19848;

const B_DIAG_TAG: u64 = 19904;

const B_L2_NO_CLEAR: u64 = 19920;

const B_L3_TEXT: u64 = 19976;

/// The failure report both interrupt tests end in. Returns the slot nibble.
#[inline(always)]
unsafe fn interrupt_diag_failed(tag: u64) -> u64 {
    unsafe {
        names::make_diag_code(0, 157);
        let slot = names::slot_nibble();
        let cpu = names::cpu_number();
        names::print_hub_diag_failure(tag, cpu, cpu);
        names::report_diag_failure(tag, (slot as u64), names::error_code_text((slot as u64)));
        (slot as u64)
    }
}



/// 0x2716c: the console serial diagnostic ("serial_pio"). Loops 'A'..'N' back through the IOC3's two
/// UARTs. `flags` is the mode (low nibble) and option bits; `bridge` and `dev` name the IOC3's slot.
/// Returns 0 or an error code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2716c")]
#[unsafe(link_section = ".text.fn_2716c")]
pub unsafe extern "C" fn console_serial_loopback_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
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
        names::console_printf(text + T_RUNNING, name, bridge, dev);
    }
    let mut code = 0u64;
    let mut errors = 0u64;
    'done: {
        if names::ioc3_check_and_enable(flags, bridge, dev, name, 1) != 0 {
            break 'done;
        }
        let r = names::ioc3_check_and_enable(flags, bridge, dev, name, 0);
        if r != 0 {
            disarm(nf);
            return r;
        }
        let base = names::bridge_device_window(bridge, dev);
        if base == 0 {
            names::console_printf(text + T_NO_BASE_A, name);
            names::report_diag_failure(name, E_NO_BASE, text + T_BLANK);
            disarm(nf);
            return E_NO_BASE;
        }
        names::ioc3_reset(base);
        names::program_ioc3_uart(base);
        let regs = base + IOC3_SERIAL_WINDOW;
        // Port A: loopback on (off for the external-cable mode), then drain or check the receive FIFO.
        let mcr = rd8(regs + IOC3_UARTA_MCR);
        wr8(regs + IOC3_UARTA_MCR, if external { mcr & !MCR_LOOPBACK } else { mcr | MCR_LOOPBACK });
        if !fifo_check {
            if rd8(regs + IOC3_UARTA_LSR) & LSR_DATA_READY != 0 {
                for _ in 0..8 {
                    names::ioc3_uart_read(base, 0, name);
                }
            }
        } else if rd8(regs + IOC3_UARTA_LSR) & LSR_DATA_READY != 0 {
            names::console_printf(text + T_FIFO_A, name);
            return fifo_exit(nf, text, regs, name, E_FIFO_A);
        }
        names::program_ioc3_uart_b(base);
        // Port B, the same.
        let mcr = rd8(regs + IOC3_UARTB_MCR);
        wr8(regs + IOC3_UARTB_MCR, if external { mcr & !MCR_LOOPBACK } else { mcr | MCR_LOOPBACK });
        if !fifo_check {
            let _ = rd8(regs + IOC3_UARTB_LSR);
            if rd8(regs + IOC3_UARTB_LSR) & LSR_DATA_READY != 0 {
                for _ in 0..8 {
                    names::ioc3_uart_read(base, 1, name);
                }
            }
        } else if rd8(regs + IOC3_UARTB_LSR) & LSR_DATA_READY != 0 {
            names::console_printf(text + T_FIFO_B, name);
            return fifo_exit(nf, text, regs, name, E_FIFO_B);
        }
        // Send 'A'..'N' out of both ports, 10 us apart.
        let mut c = b'A' as u64;
        while c != b'O' as u64 {
            names::ioc3_uart_write(base, c, 0);
            names::delay_usec(10);
            names::ioc3_uart_write(base, c, 1);
            names::delay_usec(10);
            c += 1;
        }
        // Read them back, port A and then port B. A mismatch on A ORs 0x3b into the code; on B it
        // sets 60.
        let mut sent = b'A' as u64;
        loop {
            let recv = names::ioc3_uart_read(base, 0, name) & 0xff;
            if sent != recv {
                code |= 0x3b;
                errors += 1;
                if verbose {
                    names::console_printf(text + T_A_SENT_RECV, name, sent, recv);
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
            let recv = names::ioc3_uart_read(base, 1, name) & 0xff;
            if sent != recv {
                errors += 1;
                if verbose {
                    names::console_printf(text + T_B_SENT_RECV, name, sent, recv);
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
        names::console_printf(text + T_FAILED_N_ERRORS, name, errors);
        names::report_diag_failure(name, code, text + T_BLANK);
        return code;
    }
    if verbose {
        names::print_name_tag(name, flags);
    }
    0
}

/// 0x276c4: the PCI bus diagnostic ("pcibus_sanity"). Walks a one, all ones and a zero through the
/// IOC3's 0x144 register. Arguments and result as for `serial_pio_diag`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_276c4")]
#[unsafe(link_section = ".text.fn_276c4")]
pub unsafe extern "C" fn pci_bus_walk_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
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
        names::console_printf(text + T_RUNNING, name, bridge, dev);
    }
    if names::ioc3_check_and_enable(flags, bridge, dev, name, 1) != 0 {
        names::console_printf(text + T_NO_IOC3_OR_IOC4, name);
        disarm(nf);
        names::report_diag_failure(name, E_NO_BASE, text + T_BLANK);
        return E_NO_BASE;
    }
    let r = names::ioc3_check_and_enable(flags, bridge, dev, name, 0);
    if r != 0 {
        disarm(nf);
        return r;
    }
    let base = names::bridge_device_window(bridge, dev);
    if base == 0 {
        names::console_printf(text + T_NO_BASE_B, name);
        disarm(nf);
        names::report_diag_failure(name, E_NO_BASE, text + T_BLANK);
        return E_NO_BASE;
    }
    let mut errors = 0u64;
    if flags & F_SKIP_RESET_CHECK == 0 {
        let v = lw(base + IOC3_EHAR_L);
        if v != 0 {
            names::console_printf(text + T_EHAR_RESET, name, 0, v as u32 as u64);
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
                names::console_printf(text + T_WALK_ONE, name, want, have as u32 as u64);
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
            names::console_printf(text + T_WALK_ZERO, name, 0xffff_ffff_u64, have as u32 as u64);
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
                names::console_printf(text + T_WALK_ZERO, name, !(1u64 << bit), have as u32 as u64);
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
        names::report_diag_failure(name, E_PCI_WALK, text + T_BLANK);
        return E_PCI_WALK;
    }
    if report {
        names::print_name_tag(name, flags);
    }
    0
}

/// Probes the PCI slots behind a bridge, compares each known device's command/status and BAR0
/// with their reset values (unless `flags` bit 6), resets BAR0, and counts IOC3 and Qlogic
/// devices. Returns 0, 53 after mismatches or 82 after an exception.
#[inline(never)]
#[unsafe(export_name = "rb_fn_37594")]
#[unsafe(link_section = ".text.ovf.fn_37594")]
pub unsafe extern "C" fn io_config_space_diag(flags: u64, win: u64) -> i64 {
    unsafe {
        let mode = flags & 0xf;
        if mode == 2 {
            return 0;
        }
        let mut jmp = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if names::set_handler(jmp.as_mut_ptr() as u64, old.as_mut_ptr() as u64) != 0 {
            names::console_printf(S_DIAG_EXC!(), S_DIAG_NAME!());
            names::print_exception_registers();
            names::print_all_error_nodes();
            names::print_error_nodes(S_ERRSTATE_BEGIN!(), S_ERRSTATE_END!());
            names::report_diag_failure(S_DIAG_NAME!(), 82, S_TOOK_EXC!());
            names::set_handler_plain(rd64(old.as_ptr() as u64));
            return 82;
        }
        let name = S_DIAG_NAME!();
        if flags & 1 != 0 {
            names::console_printf(S_RUNNING!(), name, win);
        }
        let write_mode = flags & 0x40;
        let verbose = flags & 0x10;
        let widget = (win >> 24) & 0xff;
        let mut ioc3_count: i64 = 0;
        let mut qlogic_count: i64 = 0;
        let mut errors: u64 = 0;
        let mut cfg = win + PCI_CFG_SLOT_BASE;
        let mut slot = 0u64;
        while slot != 8 {
            let mut res: u32 = 0;
            if names::probe_device_id(win, slot, 0, widget, &mut res as *mut u32 as u64, 1) != 0 {
                let id = read_volatile(&res);
                let known;
                let kind;
                let mut bar_exp = 0u32;
                let mut cmd_exp = 0u32;
                if id == PCI_ID_IOC3 {
                    known = true;
                    kind = S_IOC3!();
                    cmd_exp = 0x0280_0000;
                    ioc3_count += 1;
                } else if id == PCI_ID_QLOGIC {
                    known = true;
                    kind = S_QLOGIC!();
                    bar_exp = 1;
                    cmd_exp = 0x0200_0000;
                    qlogic_count += 1;
                } else {
                    known = false;
                    kind = S_UNKNOWN!();
                }
                if verbose != 0 || mode == 3 {
                    let rev = rd32(cfg + PCI_CFG_CLASS_REV) as i32 as i64 as u64;
                    names::console_printf(S_DEVICE_LINE!(), name, slot, kind, id as i32 as i64 as u64, 0xff_ffff & rev);
                }
                if known {
                    if write_mode == 0 {
                        let cmd = rd32(cfg + PCI_CFG_STATUS_CMD);
                        if cmd != cmd_exp {
                            errors += 1;
                            names::console_printf(
                                S_CMD_MISCOMPARE!(),
                                name,
                                slot,
                                kind,
                                cmd_exp as u64,
                                cmd as i32 as i64 as u64,
                                cmd_exp as u64,
                            );
                        }
                        let bar = rd32(cfg + PCI_CFG_BAR0);
                        if bar != bar_exp {
                            errors += 1;
                            names::console_printf(S_BAR_MISCOMPARE!(), name, slot, kind, bar_exp as u64, bar as i32 as i64 as u64);
                        }
                    }
                    wr32(cfg + PCI_CFG_BAR0, bar_exp);
                }
            }
            slot += 1;
            cfg += PCI_CFG_SLOT_STRIDE;
        }
        if ioc3_count == 0 {
            names::console_printf(S_NO_IOC3!(), name);
            errors += 1;
        }
        if qlogic_count <= 0 {
            names::console_printf(S_QLOGIC_COUNT!(), name, qlogic_count as u64, 1);
            errors += 1;
        }
        names::set_handler_plain(rd64(old.as_ptr() as u64));
        if errors != 0 {
            names::report_diag_failure(name, 53, S_SPACE!());
            return 53;
        }
        if verbose != 0 || mode == 3 {
            names::print_name_tag(name, flags);
        }
        0
    }
}

/// 0x3f900: the IOC3 serial DMA diagnostic (spec-ip27prom-w): letter patterns through both ports in loopback, polled for
/// 50,000 tries of 100 us. Gives 0, 52 (no IOC3 base), 85 (exception) or the pattern-check codes.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f900")]
#[unsafe(link_section = ".text.fn_3f900")]
pub unsafe extern "C" fn serial_dma_diag(flags: u64, bridge: u64, dev: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let name = POOL_A + 9288;
        let kind = flags & 0xf;
        if kind == 2 {
            return 0;
        }
        if names::set_handler(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            names::console_printf(POOL_A + 7976, name);
            names::print_exception_registers();
            names::print_all_error_nodes();
            names::print_error_nodes(POOL_B + 16888, POOL_B + 16936);
            names::report_diag_failure(name, 85, POOL_A + 8024);
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 85;
        }
        if flags & 1 != 0 {
            names::console_printf(POOL_A + 9304, name, bridge, dev);
        }
        if names::ioc3_check_and_enable(flags, bridge, dev, POOL_A + 8824, 1) != 0 {
            return 0;
        }
        let r = names::ioc3_check_and_enable(flags, bridge, dev, name, 0);
        if r != 0 {
            names::set_handler_plain(rd64(&raw const saved as u64));
            return r;
        }
        names::delay_usec(100_000);
        let base = names::bridge_device_window(bridge, dev);
        if base == 0 {
            names::console_printf(POOL_A + 9360, name);
            names::set_handler_plain(rd64(&raw const saved as u64));
            names::report_diag_failure(name, 52, POOL_A + 8656);
            return 52;
        }
        let buf = (rd64(SLOT_TABLE + 11080) + 4096) & !4095;
        names::clear_blocks(buf, 4);
        names::fill_letters(buf, 0);
        names::fill_letters(buf, 1);
        let w = rd32(base + 44);
        wr32(base + 44, w & !0x4000_0000);
        wr32(base + 40, 0x7ae5e);
        wr32(base + 60, 0);
        wr32(base + 52, 0x30_00c0);
        names::program_ioc3_uart_b(base);
        if flags & 0x40 != 0 {
            names::program_ioc3_uart(base);
        }
        let u = base + 0x2_0000;
        wr8(u + 377, 0);
        wr8(u + 383, 8);
        wr8(u + 380, 3);
        wr8(u + 378, 7);
        wr8(u + 378, 1);
        wr8(u + 369, 0);
        wr8(u + 375, 8);
        wr8(u + 372, 3);
        wr8(u + 370, 7);
        wr8(u + 370, 1);
        names::pulse_command_words(base);
        names::reset_command_words(base);
        let (a, b) = if kind == 4 {
            let a = rd8(u + 380) & 0xef;
            wr8(u + 380, a);
            wr32(base + 208, (a as u32) << 24);
            let b = rd8(u + 372) & 0xef;
            wr8(u + 372, b);
            wr32(base + 236, (b as u32) << 24);
            (a, b)
        } else {
            let a = rd8(u + 380) | 0x10;
            wr8(u + 380, a);
            wr32(base + 208, (a as u32) << 24);
            let b = rd8(u + 372) | 0x10;
            wr8(u + 372, b);
            wr32(base + 236, (b as u32) << 24);
            (a, b)
        };
        let _ = (a, b);
        names::setup_request_block(base, buf);
        wr32(base + 188, 0x3f8);
        wr32(base + 216, 0x3f8);
        const DONE: u64 = 0x8080_8080;
        let mut i = 0u64;
        if rd64(buf + 2024) & DONE != DONE {
            loop {
                names::delay_usec(100);
                let v = rd64(buf + 2024) & DONE;
                i += 1;
                if v == DONE || i >= 50_000 {
                    break;
                }
            }
        }
        let mut j = 0u64;
        if rd64(buf + 4072) & DONE != DONE {
            loop {
                names::delay_usec(100);
                let v = rd64(buf + 4072) & DONE;
                j += 1;
                if v == DONE || j >= 50_000 {
                    break;
                }
            }
        }
        wr32(base + 184, 0);
        wr8(u + 380, rd8(u + 380) & 0xef);
        wr32(base + 212, 0);
        wr8(u + 372, rd8(u + 372) & 0xef);
        if i == 50_000 {
            names::console_printf(POOL_A + 9408, name);
        }
        if j == 50_000 {
            names::console_printf(POOL_A + 9440, name);
        }
        let verbose = flags & 0x10 != 0 || kind == 3;
        let go_on = flags & 0x20 != 0 || kind == 3;
        let first = names::check_letters(verbose as u64, go_on as u64, buf, 0, name);
        let mut code = if first == 0 { 0 } else { 75 };
        let second = names::check_letters(verbose as u64, go_on as u64, buf, 1, name);
        if second != 0 {
            code |= 0x4c;
        }
        names::set_handler_plain(rd64(&raw const saved as u64));
        if first.wrapping_add(second) != 0 {
            names::report_diag_failure(name, code, POOL_A + 8656);
            return code;
        }
        if flags & 0x10 != 0 || kind == 3 {
            names::print_name_tag(name, flags);
        }
        0
    }
}

/// 0x444b0: the Bridge sanity diagnostic. `flags` bit 0 prints, 0x10 and kind 3 hand the name to the
/// summary, 0x20 keeps going after an error, 0x40 skips the reset-value checks; `bridge` is its address.
/// Returns 0, 51 when a check failed and 81 when it took an exception.
#[unsafe(export_name = "rb_fn_444b0")]
#[unsafe(link_section = ".text.fn_444b0")]
#[inline(never)]
pub unsafe extern "C" fn bridge_sanity(flags: u64, bridge: u64) -> u64 {
    unsafe {
        let mut jb = core::mem::MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        let name = MSG + 21408;
        if names::set_handler((jb.as_mut_ptr() as *mut u64 as u64), (&raw mut saved as u64)) != 0 {
            names::console_printf(MSG + 21360, name);
            names::print_exception_registers();
            names::print_all_error_nodes();
            names::print_error_nodes(MSG2 + 16888, MSG2 + 16936);
            names::report_diag_failure(name, 81, MSG + 8024);
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 81;
        }
        let kind = flags & 0xf;
        if kind == 2 {
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 0;
        }
        if flags & 1 != 0 {
            names::console_printf(MSG + 21424, name, bridge);
        }
        let part = names::bridge_id_check(bridge, name);
        let mut errs: u64 = (part < 0) as u64;
        if part == PART_BRIDGE && lw_j(bridge + BR_WID_STAT) & 0x20 == 0 {
            errs += 1;
            names::console_printf(MSG + 21464, name);
        }
        let mask: u64 = 0xf_ffff;
        if flags & 0x40 == 0 {
            let t = lw_j(bridge + BR_WID_REQ_TIMEOUT);
            if mask & t != mask {
                errs += 1;
                names::console_printf(MSG + 21504, name, mask, t);
            }
            let part = part as u64;
            let ctl = lw_j(bridge + BR_WID_CONTROL);
            let wide_part = part == PART_XBRIDGE || part == PART_PIC || part == PART_PBRIDGE;
            let (exp_a, exp_b, got) = if wide_part {
                (0x0f00_3200u64, 0x0f00_4200u64, ctl & !0xff)
            } else {
                (0x7f00_33ffu64, 0x7f00_43ffu64, ctl)
            };
            if exp_a != got && exp_b != got {
                errs += 1;
                if wide_part {
                    names::console_printf(
                        MSG + 21544,
                        name,
                        (exp_a as u32 >> 8) as u64,
                        (exp_b as u32 >> 8) as u64,
                        got,
                    );
                } else {
                    names::console_printf(MSG + 21600, name, exp_a, exp_b, got);
                }
            }
            let a2 = 0x1800_1000u64;
            let a3 = lw_j(bridge + BR_DEVICE_0);
            if a2 != a3 {
                errs += 1;
                names::console_printf(MSG + 21656, name, a2, a3);
            }
            let a2 = 0x1800_1002u64;
            let a3 = lw_j(bridge + BR_DEVICE_0 + 8);
            if a2 != a3 {
                errs += 1;
                names::console_printf(MSG + 21656, name, a2, a3);
            }
            let n = if part == PART_PIC || part == PART_PBRIDGE { 4 } else { 8 };
            let mut i = 0;
            while i < n - 2 {
                let exp = 0x1800_1004u64 + i;
                let got = lw_j(bridge + BR_DEVICE_0 + 16 + 8 * i);
                if exp != got {
                    errs += 1;
                    names::console_printf(MSG + 21656, name, exp, got);
                }
                i += 1;
            }
        }
        if lw_j(bridge + BR_INT_STATUS) != 0 {
            errs += 1;
            names::console_printf(MSG + 21704, name, lw_j(bridge + BR_INT_STATUS));
        }
        wr32(bridge + BR_WID_INT_LOWER, 0xa5a5_a5a5);
        wr32(bridge + BR_WID_INT_UPPER, 0x5a5a_5a5a);
        let t = lw_j(bridge + BR_WID_INT_LOWER);
        if t != 0xffff_ffff_a5a5_a5a5 {
            errs += 1;
            names::console_printf(MSG + 21760, name, 0xffff_ffff_a5a5_a5a5u64, t);
        }
        let t = lw_j(bridge + BR_WID_INT_UPPER) & mask;
        if t != 0xa_5a5a {
            errs += 1;
            names::console_printf(MSG + 21760, name, 0xa_5a5au64, t);
        }
        let node = (bridge >> 32) & 0xff;
        let wid = rd64(ii(node) + IIO_WCR) & 0xf;
        let pi = node_window(node, PI_BASE);
        wr32(
            bridge + BR_WID_INT_UPPER,
            ((node << 6 | 0x8000) & 0xffff | wid << 16) as u32,
        );
        wr32(bridge + BR_WID_INT_LOWER, (pi + PI_INT_PEND_MOD) as u32);
        wr32(bridge + BR_INT_ENABLE, 0x100_0000);
        let mut irq = 0u64;
        while irq != 20 {
            if irq > 0 && irq < 7 {
                irq += 1;
                continue;
            }
            wr32(bridge + BR_INT_HOST_ERR, irq as u32);
            if lw_j(bridge + BR_INT_HOST_ERR) == irq {
                wr32(bridge + BR_SCRATCH_7C, 0xdead_beef);
            }
            let want = 0x100_0000u64;
            if rd32(bridge + BR_INT_STATUS) as u64 != want {
                let mut tries = 0;
                loop {
                    names::delay_usec(100);
                    let t = rd32(bridge + BR_INT_STATUS) as u64;
                    tries += 1;
                    if t == want || tries >= 1000 {
                        break;
                    }
                }
            }
            let got = lw_j(bridge + BR_INT_STATUS);
            if got as u32 as u64 != want {
                errs += 1;
                names::console_printf(MSG + 21800, name, want, got);
            }
            let bit = 1u64 << (irq & 63);
            let mut pend;
            let mut spins = 0u64;
            loop {
                pend = rd64(pi + PI_INT_PEND0);
                if pend & bit == bit {
                    break;
                }
                names::delay_usec(100);
                spins += 1;
                if spins == 1000 {
                    errs += 1;
                    names::console_printf(MSG + 21872, name, irq, bit, pend);
                    break;
                }
            }
            wr32(bridge + BR_INT_RST_STAT, 8);
            wr64(pi + PI_INT_PEND_MOD, irq);
            let _ = rd64(pi + PI_INT_PEND0);
            if flags & 0x20 == 0 && kind != 3 && errs != 0 {
                break;
            }
            irq += 1;
        }
        wr32(bridge + BR_INT_ENABLE, 0);
        wr32(bridge + BR_WID_INT_UPPER, 0);
        wr32(bridge + BR_WID_INT_LOWER, 0);
        names::set_handler_plain(rd64(&raw const saved as u64));
        if errs != 0 {
            names::report_diag_failure(name, 51, MSG + 8656);
            names::console_printf(MSG + 21944, name, errs);
            return 51;
        }
        if flags & 0x10 != 0 || kind == 3 {
            names::print_name_tag(name, flags);
        }
        0
    }
}

/// 0x492d0: tests the node's CPUs under the bus-error catcher and prints "One or both CPUs might be bad. Disabling both." when they fault. SGI's
/// instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_492d0")]
#[unsafe(link_section = ".text.fn_492d0")]
pub unsafe extern "C" fn test_node_cpus(a0: u64, a1: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-288",
        "sd $5,224($29)",
        "daddiu $5,$29,104",
        "sd $18,232($29)",
        "or $18,$4,$0",
        "sd $31,240($29)",
        "jal fn_5aee4",
        "daddiu $4,$29,0",
        "addiu $5,$0,-53",
        "sd $20,256($29)",
        "lui $8,0xc000",
        "lui $6,0xc000",
        "beq $2,$0,L492d0_49338",
        "sd $17,272($29)",
        "lui $4,0xc000",
        "lui $5,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $5,$5,24552",
        "dsll32 $4,$4,0x0",
        "dadd $4,$4,$5",
        "jal fn_57844",
        "daddiu $4,$4,24488",
        "jal fn_5af4c",
        "ld $4,104($29)",
        "beq $0,$0,L492d0_494bc",
        "addiu $2,$0,-1",
        "L492d0_49338:",
        "lw $2,8($18)",
        "or $17,$0,$0",
        "sd $16,264($29)",
        "or $16,$18,$0",
        "blez $2,L492d0_494a4",
        "sd $19,280($29)",
        "dsll32 $5,$5,0x19",
        "addiu $19,$0,1",
        "daddiu $8,$8,0",
        "lui $9,0x1fc6",
        "daddiu $9,$9,-8216",
        "dsll32 $8,$8,0x0",
        "daddiu $6,$6,0",
        "dadd $8,$8,$9",
        "daddiu $7,$8,1584",
        "sd $7,176($29)",
        "lui $7,0x1fc6",
        "dsll32 $6,$6,0x0",
        "daddiu $7,$7,24552",
        "daddiu $8,$8,1568",
        "sd $8,192($29)",
        "dadd $6,$6,$7",
        "addiu $4,$0,-1",
        "daddiu $8,$6,24664",
        "sd $8,184($29)",
        "dsrl $4,$4,0x18",
        "daddiu $7,$6,24608",
        "sd $7,208($29)",
        "daddiu $6,$6,24544",
        "beq $0,$0,L492d0_493c8",
        "sd $6,200($29)",
        "L492d0_493b4:",
        "lw $2,8($18)",
        "L492d0_493b8:",
        "addiu $17,$17,1",
        "slt $6,$17,$2",
        "beq $6,$0,L492d0_494a4",
        "daddiu $16,$16,512",
        "L492d0_493c8:",
        "lbu $7,32($16)",
        "bne $19,$7,L492d0_493b8",
        "sll $0,$0,0x0",
        "lbu $9,40($16)",
        "ld $8,224($29)",
        "bne $8,$9,L492d0_493b8",
        "lui $10,0x4000",
        "lw $11,36($16)",
        "and $10,$10,$11",
        "beq $10,$0,L492d0_493b8",
        "sll $0,$0,0x0",
        "lh $7,34($16)",
        "dsll32 $7,$7,0x0",
        "daddu $9,$5,$7",
        "ori $10,$9,0x2000",
        "ld $10,72($10)",
        "and $10,$10,$4",
        "or $9,$9,$10",
        "lw $9,20($9)",
        "beq $9,$0,L492d0_49428",
        "or $2,$0,$0",
        "daddu $2,$9,$7",
        "and $2,$4,$2",
        "or $2,$5,$2",
        "L492d0_49428:",
        "or $4,$2,$0",
        "jal fn_45884",
        "addiu $5,$0,17",
        "addiu $4,$0,-1",
        "or $20,$2,$0",
        "dsrl $4,$4,0x18",
        "addiu $5,$0,-53",
        "beq $2,$0,L492d0_493b4",
        "dsll32 $5,$5,0x19",
        "or $4,$2,$0",
        "jal fn_50320",
        "addiu $5,$0,1",
        "sd $20,248($29)",
        "or $5,$2,$0",
        "or $4,$20,$0",
        "sd $2,216($29)",
        "jal fn_474a8",
        "addiu $6,$0,1",
        "ld $7,248($29)",
        "lbu $7,9($7)",
        "andi $5,$7,0x1",
        "or $20,$2,$0",
        "beq $5,$0,L492d0_4948c",
        "andi $8,$7,0x2",
        "beq $8,$0,L492d0_494d0",
        "L492d0_4948c:",
        "addiu $4,$0,-1",
        "L492d0_49490:",
        "dsrl $4,$4,0x18",
        "lw $2,8($18)",
        "addiu $5,$0,-53",
        "beq $0,$0,L492d0_493b8",
        "dsll32 $5,$5,0x19",
        "L492d0_494a4:",
        "ld $19,280($29)",
        "ld $17,272($29)",
        "ld $16,264($29)",
        "jal fn_5af4c",
        "ld $4,104($29)",
        "or $2,$0,$0",
        "L492d0_494bc:",
        "ld $31,240($29)",
        "ld $20,256($29)",
        "ld $18,232($29)",
        "jr $31",
        "daddiu $29,$29,288",
        "L492d0_494d0:",
        "ld $5,216($29)",
        "beq $5,$0,L492d0_494f4",
        "sll $0,$0,0x0",
        "lbu $7,2($5)",
        "andi $6,$7,0x1",
        "beq $6,$0,L492d0_4948c",
        "andi $8,$7,0x2",
        "bne $8,$0,L492d0_49490",
        "addiu $4,$0,-1",
        "L492d0_494f4:",
        "beq $20,$0,L492d0_49514",
        "ld $4,200($29)",
        "lbu $7,2($20)",
        "andi $9,$7,0x1",
        "beq $9,$0,L492d0_4948c",
        "andi $10,$7,0x2",
        "bne $10,$0,L492d0_4948c",
        "ld $4,200($29)",
        "L492d0_49514:",
        "lbu $6,43($16)",
        "jal fn_57844",
        "lbu $5,44($16)",
        "jal fn_57844",
        "ld $4,208($29)",
        "lh $13,34($16)",
        "lui $11,0x9200",
        "lui $12,0x180",
        "dsll32 $11,$11,0x0",
        "dsll32 $13,$13,0x0",
        "or $11,$11,$12",
        "daddu $13,$11,$13",
        "sd $0,80($13)",
        "lh $12,34($16)",
        "dsll32 $12,$12,0x0",
        "daddu $11,$11,$12",
        "ld $12,216($29)",
        "beq $12,$0,L492d0_49584",
        "sd $0,88($11)",
        "lbu $24,2($12)",
        "addiu $25,$0,33",
        "sh $25,4($12)",
        "addiu $14,$0,-2",
        "and $14,$14,$24",
        "bne $20,$0,L492d0_4958c",
        "sb $14,2($12)",
        "beq $0,$0,L492d0_495a8",
        "lh $24,34($16)",
        "L492d0_49584:",
        "beq $20,$0,L492d0_495a4",
        "sll $0,$0,0x0",
        "L492d0_4958c:",
        "lbu $1,2($20)",
        "addiu $2,$0,33",
        "sh $2,4($20)",
        "addiu $31,$0,-2",
        "and $31,$31,$1",
        "sb $31,2($20)",
        "L492d0_495a4:",
        "lh $24,34($16)",
        "L492d0_495a8:",
        "lui $20,0x9200",
        "lui $25,0x180",
        "dsll32 $20,$20,0x0",
        "dsll32 $24,$24,0x0",
        "or $20,$20,$25",
        "daddu $20,$20,$24",
        "ld $20,264($20)",
        "addiu $4,$0,33",
        "jal fn_58ac4",
        "andi $20,$20,0xff",
        "or $8,$2,$0",
        "addiu $6,$0,33",
        "daddiu $4,$29,112",
        "ld $5,184($29)",
        "jal fn_581b4",
        "or $7,$20,$0",
        "or $8,$0,$0",
        "ld $5,192($29)",
        "or $9,$0,$0",
        "daddiu $6,$29,112",
        "lh $4,34($16)",
        "jal fn_55220",
        "or $7,$6,$0",
        "or $8,$0,$0",
        "ld $5,176($29)",
        "or $9,$0,$0",
        "daddiu $6,$29,112",
        "lh $4,34($16)",
        "jal fn_55220",
        "or $7,$6,$0",
        "addiu $5,$0,1",
        "jal fn_4a90c",
        "lh $4,34($16)",
        "beq $0,$0,L492d0_49490",
        "addiu $4,$0,-1",
        ".set pop",
    )
}

/// 0x50340: the local network-link diagnostic. Mode 2 does nothing; with the link up it reads the interface's status
/// 32 times through 0x53954 and checks the link register; with the link down mode 3 prints why (0x2dab8). Gives 0 or a code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50340")]
#[unsafe(link_section = ".text.ovf.fn_50340")]
pub unsafe extern "C" fn local_link_diag(mode: u64) -> u64 {
    unsafe {
        if mode == 2 {
            return 0;
        }
        let name = POOL_B + 19216;
        let mut out = MaybeUninit::<[u64; 1]>::uninit();
        let o = out.as_mut_ptr() as u64;
        if names::link_is_up() == 0 {
            if mode == 3 {
                if names::link_in_reset() != 0 {
                    names::console_printf(POOL_B + 19144);
                } else {
                    names::console_printf(POOL_B + 19184);
                }
            }
            return 0;
        }
        let _ = rd64(got_x!(-30336));
        for _ in 0..32 {
            let err = (names::hub_block_read_local(0, 0, 0x60_0000, o) as u64);
            if err != 0 {
                let code = names::diag_code_for_access_error((err as u64));
                report(name, code);
                return code;
            }
        }
        let w = rd64(got_x!(-30632));
        if w == 0 || (w >> 8) & 0xff < 6 {
            let code = names::make_diag_code(0, 0);
            names::print_name_tag(POOL_B + 19240, mode);
            return code;
        }
        let code = names::make_diag_code(0, 150);
        report(name, code);
        code
    }
}

/// 0x504f4: the block transfer engine diagnostic: two 512 KB copies, polled for 30,000,000 ticks, then compared (0x47308).
/// Mode 2 does nothing. Gives 0, 160 (timeout) or 159 (mismatch).
#[inline(never)]
#[unsafe(export_name = "rb_fn_504f4")]
#[unsafe(link_section = ".text.ovf.fn_504f4")]
pub unsafe extern "C" fn bte_diag(mode: u64) -> u64 {
    unsafe {
        if mode == 2 {
            return 0;
        }
        const LEN: u64 = 0x8_0000;
        let b0 = got_x!(-30168);
        names::memset(b0, 0xc3c3, LEN);
        let b1 = got_x!(-30160);
        names::memset(b1, 0xa5a5, LEN);
        let b2 = got_x!(-30152);
        names::memset(b2, 0xdead, LEN);
        let b3 = got_x!(-30144);
        names::memset(b3, 0xdead, LEN);
        wr64(got_x!(-30136), 0x10_1000);
        wr64(got_x!(-30128), b0);
        wr64(got_x!(-30120), b2);
        wr64(got_x!(-30112), 0x3f_0000);
        wr64(got_x!(-30104), 0x10_1000);
        wr64(got_x!(-30096), b1);
        wr64(got_x!(-30088), b3);
        wr64(got_x!(-30080), 0x3e_0000);
        wr64(got_x!(-30072), 0);
        wr64(got_x!(-30064), 0);
        let deadline = names::usec_now().wrapping_add(0x1c9_c380);
        let status = got_x!(-30872);
        while (rd64(status) as i64) >= 0 {
            if deadline < names::usec_now() {
                let name = POOL_B + 20064;
                names::console_printf(POOL_B + 20032, rd64(status));
                names::console_printf(POOL_B + 20048, rd64(got_x!(-30056)));
                let code = names::make_diag_code(0, 160);
                report(name, code);
                return code;
            }
        }
        let verbose = mode & 1 != 0;
        if verbose {
            names::console_printf(POOL_B + 19984);
        }
        let heading = POOL_C + 6560;
        names::console_printf(heading);
        if (rd64(status) << 1) as i64 >= 0 {
        } else {
            if verbose {
                names::console_printf(POOL_B + 20008);
            }
            names::console_printf(heading);
            wr64(got_x!(-30864), 63);
            wr64(got_x!(-30864), 62);
        }
        let name = POOL_B + 20064;
        if names::compare_words(b0, b2, LEN) != 0 || names::compare_words(b1, b3, LEN) != 0 {
            let code = names::make_diag_code(0, 159);
            report(name, code);
            return code;
        }
        names::print_name_tag(name, mode);
        0
    }
}

/// 0x56038: Hub interrupt diagnostic: raise and clear the L2, then the L3 interrupt. Returns 0 when
/// `mode` is 2 or both pass, else the slot nibble.
#[unsafe(export_name = "rb_fn_56038")]
#[unsafe(link_section = ".text.fn_56038")]
#[inline(never)]
pub unsafe extern "C" fn hub_interrupt_diag(mode: u64) -> u64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as u64;
        if mode == 2 {
            return 0;
        }
        wr64(got_l2!(GOT_PI_WAIT_STATE), 319);
        names::interrupt_mask_set(63);
        wr64(k + 8, got_l2!(GOT_POOL_B) + B_L2_TEXT);
        if names::wait_register_13(1024, 1024, rd64(k + 8)) < 0 {
            if mode == 3 {
                let cpu = names::cpu_number();
                names::console_printf(got_l2!(GOT_POOL_B) + B_L2_NO_RECV, cpu, names::slot_nibble());
            }
            return interrupt_diag_failed(got_l2!(GOT_POOL_B) + B_DIAG_TAG);
        }
        wr64(got_l2!(GOT_PI_WAIT_STATE), 63);
        if names::wait_register_13(1024, 0, rd64(k + 8)) < 0 {
            if mode == 3 {
                let cpu = names::cpu_number();
                names::console_printf(got_l2!(GOT_POOL_B) + B_L2_NO_CLEAR, cpu, names::slot_nibble());
            }
            return interrupt_diag_failed(got_l2!(GOT_POOL_B) + B_DIAG_TAG);
        }
        names::interrupt_mask_clear(63);
        names::interrupt_mask_set(64);
        wr64(got_l2!(GOT_PI_WAIT_STATE), 320);
        wr64(k, got_l2!(GOT_POOL_B) + B_L3_TEXT);
        if names::wait_register_13(2048, 2048, rd64(k)) < 0 {
            return interrupt_diag_failed(got_l2!(GOT_POOL_B) + B_DIAG_TAG);
        }
        wr64(got_l2!(GOT_PI_WAIT_STATE), 64);
        if names::wait_register_13(2048, 0, rd64(k)) < 0 {
            return interrupt_diag_failed(got_l2!(GOT_POOL_B) + B_DIAG_TAG);
        }
        names::interrupt_mask_clear(64);
        names::print_name_tag(got_l2!(GOT_POOL_B) + B_DIAG_TAG, mode);
        0
    }
}

/// 0x1d2ac: writes 0x5555 then 0xaaaa to a scratch register of node `node`'s hub and reads each back; a fault, or a
/// readback that differs, prints a line for the node. Gives 1 when both match, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d2ac")]
#[unsafe(link_section = ".text.fn_1d2ac")]
pub unsafe extern "C" fn test_remote_access(node: u64) -> u64 {
    unsafe {
        let mut nf = MaybeUninit::<Nofault>::uninit();
        let nf = nf.as_mut_ptr();
        let text = got_x!(-32744);
        let ok = if arm(nf) != 0 {
            names::console_printf(text + 13216, node);
            0
        } else {
            let reg = (node << 32) + got_x!(-30760) + 56;
            wr64(reg, 0x5555);
            if rd64(reg) & 0xffff != 0x5555 {
                names::console_printf(text + 13264, node);
                0
            } else {
                wr64(reg, 0xaaaa);
                if rd64(reg) & 0xffff != 0xaaaa {
                    names::console_printf(text + 13320, node);
                    0
                } else {
                    1
                }
            }
        };
        disarm(nf);
        ok
    }
}

/// 0x2dab8: bit 28 of the Hub's network-interface status, set while the local link is held in reset.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2dab8")]
#[unsafe(link_section = ".text.fn_2dab8")]
pub unsafe extern "C" fn link_in_reset() -> u64 {
    unsafe { ((rd64(got_x!(-30624)) as i64) >> 28) as u64 & 1 }
}

/// How `router_link_vector_diag` ends: with the result, a read error to translate, or a code to print.
enum LinkEnd {
    Done(u64),
    ReadFailed(u64),
    Code(u64),
}

/// A router register offset: port `p` in bits 18:16 of a register at 8.
#[inline(always)]
fn port_reg(p: u64) -> u64 {
    ((p as u32) << 16 | 8) as i32 as u64
}

/// Bits 15:8 of a router status word: the port's error count.
#[inline(always)]
fn error_count(v: u64) -> u64 {
    (v >> 8) & 0xff
}

/// Sets `bit` in the error flags byte (160) of record `rec`, 512 bytes apiece.
#[inline(always)]
unsafe fn flag_link(rec: u64, bit: u32) {
    wr8(rec + 160, rd8(rec + 160) | bit as u8);
}

/// The body of `router_link_vector_diag`; the caller prints a failure line.
#[inline(always)]
unsafe fn router_link_vector_body(mode: u64, recs: u64, idx_a: u64, port: u64, idx_b: u64, peer: u64, vec: u64) -> LinkEnd {
    let mut out: u64 = 0;
    let o = addr_of_mut!(out) as u64;
    macro_rules! read_reg {
        ($v:expr, $reg:expr) => {{
            let e = (names::hub_block_read_local($v, 0, $reg, o) as u64);
            if e != 0 {
                return LinkEnd::ReadFailed(e as u64);
            }
            rd64(o)
        }};
    }
    macro_rules! peer_count {
        ($rec:expr) => {{
            let v = if rd8($rec + 32) == 1 {
                if peer != 0 { read_reg!(peer, 0x60_8008) } else { rd64(got_x!(-30632)) }
            } else {
                read_reg!(peer, port_reg(port))
            };
            v
        }};
    }
    macro_rules! flag_and_report {
        ($rec_a:expr, $rec_b:expr, $lp:expr, $kind_code:expr) => {{
            let bit = 1u32.wrapping_shl($lp as u32);
            flag_link($rec_b, bit);
            let code = if rd8($rec_a + 32) == 1 {
                wr32($rec_a + 36, rd32($rec_a + 36) | 0x200_0000);
                names::make_diag_code(0, $kind_code)
            } else {
                flag_link($rec_a, 1u32.wrapping_shl(port as u32));
                names::make_diag_code(0, 206)
            };
            return LinkEnd::Code(code);
        }};
    }
    if mode == MODE_SKIP {
        return LinkEnd::Done(0);
    }
    let lp = (read_reg!(vec, 0) >> 46) & 7;
    let status = read_reg!(vec, port_reg(lp));
    let before = if status == 0 { 0 } else { error_count(status) };
    let rec = recs + (idx_a << 9);
    let rec_b = recs + (idx_b << 9);
    let peer_before = error_count(peer_count!(rec));
    for _ in 0..64 {
        read_reg!(vec, 32);
    }
    let status = read_reg!(vec, port_reg(lp));
    if status != 0 && (error_count(status) as i32 - before as i32) >= 6 {
        flag_and_report!(rec, rec_b, lp, 206);
    }
    let now = peer_count!(rec);
    if now != 0 && (error_count(now) as i32 - peer_before as i32) >= 6 {
        flag_and_report!(rec, rec_b, lp, 150);
    }
    names::print_name_tag(got_x!(-32592) + 19816, mode);
    LinkEnd::Done(0)
}

/// 0x21828: router link vector diagnostic. Reads the router at `vec`, loads its link port with 64 register reads, and
/// flags the link in the records (`recs`, 512 bytes each; `idx_a` is the router's, `idx_b` the one whose flags get the
/// port's bit) when the port's or the peer's (`peer`, 0 for the local hub) error count rose by 6 or more.
/// Mode 2 does nothing. Gives 0, or the code it printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_21828")]
#[unsafe(link_section = ".text.fn_21828")]
pub unsafe extern "C" fn router_link_vector_diag(mode: u64, recs: u64, idx_a: u64, port: u64, idx_b: u64, peer: u64, vec: u64) -> u64 {
    unsafe {
        let code = match router_link_vector_body(mode, recs, idx_a, port, idx_b, peer, vec) {
            LinkEnd::Done(v) => return v,
            LinkEnd::ReadFailed(e) => names::diag_code_for_access_error(e),
            LinkEnd::Code(c) => c,
        };
        let msg = names::error_code_text(code);
        names::report_diag_failure(got_x!(-32592) + 19816, code, msg);
        code
    }
}



/// The scan engine's access routine: operation, buffer, node. Negative gives an error.
type ScanAccess = unsafe extern "C" fn(op: u64, buf: *mut u64, node: u64) -> i64;

/// The word at the bottom of this frame, which SGI's routines read before anything wrote it.
#[inline(always)]
unsafe fn stale_frame_word() -> u64 {
    let v: u64;
    asm!("lw {v}, 0($sp)", v = out(reg) v, options(nostack, readonly, preserves_flags));
    v
}

/// 0x2d02c: reads the Hub's array self test chain of node `node` and decodes it: a 12-bit result and a 2-bit status.
/// With `mode` 3 (or whatever a stale stack word holds otherwise) it prints both. Gives the status or the read's error.
/// Eight bytes over SGI's range, so an overflow function.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d02c")]
#[unsafe(link_section = ".text.ovf.fn_2d02c")]
pub unsafe extern "C" fn print_abist_results(node: u64, mode: u64) -> i64 {
    unsafe {
        let stale = stale_frame_word();
        let mut buf = MaybeUninit::<[u64; 6]>::uninit();
        let p = buf.as_mut_ptr() as *mut u64;
        write_volatile(p.add(3), if mode == 3 { 1 } else { stale });
        let err = names::read_scan_chain(got_x!(-32456), node, 2, p as u64, 110);
        if err < 0 {
            return err;
        }
        write_volatile(p.add(2), names::extract_scan_bits(p as u64, 114, 12));
        write_volatile(p.add(4), names::extract_scan_bits(p as u64, 126, 2) as i32 as i64 as u64);
        if read_volatile(p.add(3)) != 0 {
            names::console_printf(got_x!(-32544) + 18512, read_volatile(p.add(2)) as i32 as i64 as u64);
            names::console_printf(got_x!(-32544) + 18264, read_volatile(p.add(4)));
        }
        read_volatile(p.add(4)) as i64
    }
}

/// 0x2cb8c: `(access, node)`: reads the Hub scan status (operation 3) through `access` until bit 0 is set. Gives 0, or the read's error.
/// 12 bytes over SGI's 92, so an overflow function: Rust keeps the buffer's address in a third saved register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2cb8c")]
#[unsafe(link_section = ".text.ovf.fn_2cb8c")]
pub unsafe extern "C" fn wait_scan_ready(access: ScanAccess, node: u64) -> i64 {
    unsafe {
        let mut status = MaybeUninit::<u64>::uninit();
        loop {
            let err = access(3, status.as_mut_ptr(), node);
            if err < 0 {
                return err;
            }
            if rd64(status.as_mut_ptr() as u64) & 1 != 0 {
                return 0;
            }
        }
    }
}

/// 0x2cce0: `(access, node, chain, buf, bits)`: reads `bits` bits of scan chain `chain` a doubleword at a time into `buf`, last
/// doubleword first, each bit-reversed. Gives 0, or the first error of the access routine or the ready wait.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2cce0")]
#[unsafe(link_section = ".text.fn_2cce0")]
pub unsafe extern "C" fn read_scan_chain(access: ScanAccess, node: u64, chain: u64, buf: *mut u64, bits: i32) -> i64 {
    unsafe {
        let mut io = MaybeUninit::<[u64; 3]>::uninit();
        let io = io.as_mut_ptr() as *mut u64;
        let words = bits.wrapping_add(63) / 64;
        let tail = (bits & 0x3f) as u64;
        wr64(io as u64, 0);
        let mut i = 0;
        while i < words {
            let len = if i < words - 1 { 64 } else { tail };
            wr64(io.add(1) as u64, (chain << 6) | (len & 0x3f));
            let mut err = names::wait_scan_ready(access as u64, node);
            if err >= 0 {
                err = access(2, io.add(1), node);
            }
            if err >= 0 {
                err = names::wait_scan_ready(access as u64, node);
            }
            if err >= 0 {
                err = access(5, io, node);
            }
            if err >= 0 {
                err = names::wait_scan_ready(access as u64, node);
            }
            if err >= 0 {
                err = access(1, io.add(2), node);
            }
            if err < 0 {
                return err;
            }
            let shifted = rd64(io.add(2) as u64) << ((64u64.wrapping_sub(len)) & 63);
            *buf.add((words - 1 - i) as usize) = names::reverse_bits64(shifted);
            i += 1;
        }
        0
    }
}

/// 0x2d168: `(node, mode)`: reads the Hub's logic self test scan chain of node `node` and decodes a 62-bit result and a 2-bit
/// status, printing both when `mode` is 3 (or whatever a stale stack word holds otherwise). Gives the status or the read's error.
/// Four bytes over SGI's range, so an overflow function.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d168")]
#[unsafe(link_section = ".text.ovf.fn_2d168")]
pub unsafe extern "C" fn print_lbist_results(node: u64, mode: u64) -> i64 {
    unsafe {
        let stale = stale_frame_word();
        let mut buf = MaybeUninit::<[u64; 6]>::uninit();
        let p = buf.as_mut_ptr() as *mut u64;
        write_volatile(p.add(4), if mode == 3 { 1 } else { stale });
        let err = names::read_scan_chain(got_x!(-32456), node, 1, p as u64, 191);
        if err < 0 {
            return err;
        }
        write_volatile(p.add(3), names::extract_scan_bits(p as u64, 128, 62));
        write_volatile(p.add(5), names::extract_scan_bits(p as u64, 190, 2) as i32 as i64 as u64);
        if read_volatile(p.add(4)) != 0 {
            names::console_printf(got_x!(-32544) + 18488, read_volatile(p.add(3)) as i32 as i64 as u64);
            names::console_printf(got_x!(-32544) + 18096, read_volatile(p.add(5)));
        }
        read_volatile(p.add(5)) as i64
    }
}

/// 0x2d218: before a self test, checks the local link is up and sets up scan chains 3 and 1 and the scan engine
/// (0x2ced0, 0x2ce60); with the link down it says whether it never left reset or failed after, and gives 155.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d218")]
#[unsafe(link_section = ".text.fn_2d218")]
pub unsafe extern "C" fn wait_link_reset_for_bist(node: u64) -> i64 {
    unsafe {
        if names::link_is_up() == 0 {
            if names::link_in_reset() != 0 {
                names::console_printf(got_x!(-32544) + 18368);
            } else {
                names::console_printf(got_x!(-32544) + 18432);
            }
            return 155;
        }
        let err = names::load_scan_chain(got_x!(-32456), node, 3, got_x!(-32496) + 28112, 1);
        if err < 0 {
            return err;
        }
        let err = names::load_scan_chain(got_x!(-32456), node, 1, got_x!(-32496) + 28120, 191);
        if err < 0 {
            return err;
        }
        let err = names::start_scan(got_x!(-32456), node, 1);
        if err < 0 {
            return err;
        }
        0
    }
}

/// 0x2d2e8: the Hub array self test's check. Reads the chain, prints the result with `mode` 3, and for a Hub revision
/// of 2 or 3 passes a status of 2 only when the 12-bit result is 0x600. Gives 0, or the code it printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d2e8")]
#[unsafe(link_section = ".text.fn_2d2e8")]
pub unsafe extern "C" fn run_hub_abist(node: u64, mode: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 2]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let err = names::read_scan_chain(got_x!(-32448), node, 2, b, 114);
        if err < 0 {
            return err;
        }
        let gram = names::extract_scan_bits(b, 114, 12) as i32;
        let status = names::extract_scan_bits(b, 126, 2) as i32 as i64;
        if mode == 3 {
            names::console_printf(got_x!(-32440) + 18240, gram as i64 as u64);
            names::console_printf(got_x!(-32440) + 18264, status as u64);
        }
        let rev = (rd64(got_x!(-30624)) >> 4) & 0xf;
        let text = got_x!(-32440);
        let name = text + 18288;
        if status != 2 {
            let code = names::make_diag_code(0, 154);
            names::report_diag_failure(name, code, text + 18328);
            return code as i64;
        }
        if rev != 2 && rev != 3 {
            if mode == 3 {
                names::console_printf(text + 18152, rev);
            }
            return 0;
        }
        if gram == 0x600 {
            let code = names::make_diag_code(0, 0);
            names::print_name_tag(name, mode);
            return code as i64;
        }
        let code = names::make_diag_code(0, 154);
        let t = names::slot_nibble();
        let cpu = names::cpu_number();
        names::print_hub_diag_failure(name, (t as u64), cpu);
        names::report_diag_failure(name, code, text + 18304);
        code as i64
    }
}

/// 0x2dacc: runs the local network-link diagnostic quietly (mode 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2dacc")]
#[unsafe(link_section = ".text.fn_2dacc")]
pub unsafe extern "C" fn local_link_diag_quiet() -> u64 {
    unsafe {
        let r = names::local_link_diag(1);
        asm!("");
        r
    }
}

/// 0x537d8: a diagnostic code from a class word and a code: the class in bits 31:16, sign-extended as the 32-bit shift
/// leaves it. Every caller passes class 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_537d8")]
#[unsafe(link_section = ".text.fn_537d8")]
pub unsafe extern "C" fn make_diag_code(class: u64, code: u64) -> u64 {
    let shifted: u64;
    asm!("sll {r}, {c}, 16", r = out(reg) shifted, c = in(reg) class, options(pure, nomem, nostack));
    shifted | code
}

/// The failure line of `hub_link_vector_diag`: the code for a failed register read, reported under the test's name.
#[inline(always)]
unsafe fn hub_link_read_failed(err: u64) -> u64 {
    unsafe {
        let code = names::diag_code_for_access_error(err);
        report(got_x!(-32592) + 19592, code);
        code
    }
}

/// Marks `rec_a` and `rec_b` as SGI's code does after a link's error count rose: with record kind 1 a bit in the
/// word at +36 of both, else the port's bit in the flags byte at +160 of `rec_a` and the word bit in `rec_b`'s.
#[inline(always)]
unsafe fn hub_link_flag(rec_a: u64, port: u64) -> u64 {
    unsafe {
        let code = if rd8(rec_a + 32) == 1 {
            wr32(rec_a + 36, rd32(rec_a + 36) | 0x200_0000);
            names::make_diag_code(0, 150)
        } else {
            wr8(rec_a + 160, rd8(rec_a + 160) | 1u32.wrapping_shl(port as u32) as u8);
            names::make_diag_code(0, 206)
        };
        report(got_x!(-32592) + 19592, code);
        code
    }
}

/// 0x2216c: the Hub link vector diagnostic. Reads the error count of the router at `vec` (port status 0x608008), reads
/// the Hub and router status 32 times over, and flags the link in the records (`recs`, 512 bytes each; `idx_a` is the
/// local side's, `idx_b` the one whose word gets the flag) when either side's count rose by 6 or more; `peer` is the far
/// side's access handle, 0 for the local Hub. Mode 2 does nothing. Gives 0, or the code it printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2216c")]
#[unsafe(link_section = ".text.fn_2216c")]
pub unsafe extern "C" fn hub_link_vector_diag(mode: u64, recs: u64, idx_a: u64, port: u64, idx_b: u64, peer: u64, vec: u64) -> u64 {
    unsafe {
        if mode == MODE_SKIP {
            return 0;
        }
        let mut out: u64 = 0;
        let o = addr_of_mut!(out) as u64;
        macro_rules! read_reg {
            ($h:expr, $reg:expr) => {{
                let e = (names::hub_block_read_local($h, 0, $reg, o) as u64);
                if e != 0 {
                    return hub_link_read_failed(e as u64);
                }
                rd64(o)
            }};
        }
        macro_rules! peer_status {
            ($rec:expr) => {{
                if rd8($rec + 32) == 1 {
                    if peer != 0 {
                        read_reg!(peer, 0x60_8008)
                    } else {
                        rd64(got_x!(-30632))
                    }
                } else {
                    read_reg!(peer, port_reg(port))
                }
            }};
        }
        let rec_a = recs + (idx_a << 9);
        let before = error_count(read_reg!(vec, 0x60_8008));
        let peer_before = error_count(peer_status!(rec_a));
        for _ in 0..32 {
            read_reg!(vec, 0x60_0100);
            read_reg!(vec, 0x60_0108);
            let e = (names::hub_block_write_local(vec, 0, 0x60_0400, !0) as u64);
            if e != 0 {
                return hub_link_read_failed((e as u64));
            }
        }
        let status = read_reg!(vec, 0x60_8008);
        let mut count = if status == 0 { 0 } else { error_count(status) };
        if before < count && count as i64 - before as i64 >= 6 {
            names::console_printf(got_x!(-32592) + 19616, count - before);
            names::console_printf(got_x!(-32592) + 19688, before);
            let code = hub_link_flag(rec_a, port);
            wr32(recs + (idx_b << 9) + 36, rd32(recs + (idx_b << 9) + 36) | 0x200_0000);
            return code;
        }
        let status = peer_status!(rec_a);
        if status != 0 {
            count = error_count(status);
        }
        if peer_before < count && count as i64 - peer_before as i64 >= 6 {
            names::console_printf(got_x!(-32592) + 19744, count - peer_before);
            names::console_printf(got_x!(-32592) + 19688, peer_before);
            wr32(recs + (idx_b << 9) + 36, rd32(recs + (idx_b << 9) + 36) | 0x200_0000);
            return hub_link_flag(rec_a, port);
        }
        names::print_name_tag(got_x!(-32592) + 19592, mode);
        0
    }
}



// Local Hub network-interface registers; the roles of 0x600110 and 0x600400 are inferred from the tests that use them.
const NI_STATUS_REV: u64 = 0x60_0000;
const NI_ERR_INJECT: u64 = 0x60_0110;
const NI_ERR_CLEAR: u64 = 0x60_0400;
const NI_ERR_COUNTS: u64 = 0x60_8088;
const NI_RTR_PORT_DATA: u64 = 0x30;

/// The failure line of the data error tests.
#[inline(always)]
unsafe fn data_test_failed(name: u64, code: u64) -> u64 {
    let msg = names::error_code_text(code);
    names::report_diag_failure(name, code, msg);
    code
}

/// The same for a failed register access.
#[inline(always)]
unsafe fn data_test_access_failed(name: u64, err: u64) -> u64 {
    data_test_failed(name, names::diag_code_for_access_error(err))
}

/// 0x2d51c: the Hub logic self test's check: scan chain 1's 62-bit signature must match the Hub revision's and its status be 2.
/// Gives the scan error, 0 (also for a bad status, as SGI's does) or the code it printed.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d51c")]
#[unsafe(link_section = ".text.fn_2d51c")]
pub unsafe extern "C" fn run_hub_lbist(node: u64, mode: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 4]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let err = names::read_scan_chain(got_x!(-32448), node, 1, b, 195);
        if err < 0 {
            return err;
        }
        let sig = names::extract_scan_bits(b, 192, 62);
        let status = names::extract_scan_bits(b, 254, 2) as i32 as i64 as u64;
        let text = got_x!(-32440);
        if mode == 3 {
            names::console_printf(text + 18080, sig);
            names::console_printf(text + 18096, status);
        }
        let rev = (rd64(got_x!(-30624)) >> 4) & 0xf;
        let name = text + 18112;
        if status != 2 {
            let t = names::slot_nibble();
            let cpu = names::cpu_number();
            names::print_hub_diag_failure(name, (t as u64), cpu);
            names::report_diag_failure(name, 0, text + 18200);
            return 0;
        }
        let good = match rev {
            2 => sig == 0x62d3_fe5c || sig == got_x!(-30352),
            3 => sig == got_x!(-30344),
            _ => {
                if mode == 3 {
                    names::console_printf(text + 18152, rev);
                }
                return 0;
            }
        };
        if good {
            let code = names::make_diag_code(0, 0);
            names::print_name_tag(name, mode);
            return code as i64;
        }
        let code = names::make_diag_code(0, 153);
        let t = names::slot_nibble();
        let cpu = names::cpu_number();
        names::print_hub_diag_failure(name, (t as u64), cpu);
        names::report_diag_failure(name, code, text + 18128);
        code as i64
    }
}

/// 0x2dae8: the router send-data error test: toggles an error bit on the chip the local link reaches (a Hub or a router, by
/// the network status's low nibble), then fails (152) when both error counters read zero. Mode 2 does nothing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2dae8")]
#[unsafe(link_section = ".text.fn_2dae8")]
pub unsafe extern "C" fn router_send_data_error_test(mode: u64) -> u64 {
    unsafe {
        if mode == MODE_SKIP {
            return 0;
        }
        let text = got_x!(-32424);
        if names::link_is_up() == 0 {
            names::console_printf(text + 19272);
            return 0;
        }
        let mut out = 0u64;
        let o = addr_of_mut!(out) as u64;
        wr64(o, rd64(got_x!(-30336)));
        (names::hub_block_read_local(0, 0, NI_STATUS_REV, o) as u64);
        let name = text + 19472;
        match rd64(o) & 0xf {
            0 => {
                if mode == MODE_ALL {
                    names::console_printf(text + 19304);
                }
                let e = (names::hub_block_read_local(0, 0, NI_ERR_INJECT, o) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let e = (names::hub_block_write_local(0, 0, NI_ERR_INJECT, rd64(o) ^ 1) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let e = (names::hub_block_read_local(0, 0, NI_ERR_INJECT, o) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
            }
            1 => {
                if mode == MODE_ALL {
                    names::console_printf(text + 19408);
                }
                let name = text + 19504;
                let e = (names::hub_block_read_local(0, 0, 0, o) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let port = (rd64(o) >> 46) & 7;
                let e = (names::hub_block_read_local(0, 0, NI_RTR_PORT_DATA, o) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let bit = 1u64 << ((port as u32).wrapping_sub(1) & 63);
                let e = (names::hub_block_write_local(0, 0, NI_RTR_PORT_DATA, rd64(o) ^ bit) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let e = (names::hub_block_read_local(0, 0, NI_RTR_PORT_DATA, o) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
            }
            _ => {}
        }
        let word = rd64(got_x!(-30632));
        let (lo, hi) = (word & 0xff, (word >> 8) & 0xff);
        if mode == MODE_ALL {
            names::console_printf(text + 19440, hi, lo);
        }
        let name = text + 19504;
        if hi | lo == 0 {
            return data_test_failed(name, names::make_diag_code(0, 152));
        }
        let code = names::make_diag_code(0, 0);
        names::print_name_tag(text + 19528, mode);
        code
    }
}

/// 0x2de80: 0x2dae8 with mode 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2de80")]
#[unsafe(link_section = ".text.fn_2de80")]
pub unsafe extern "C" fn router_send_data_error_test_quiet() -> u64 {
    unsafe {
        let r = names::router_send_data_error_test(1);
        asm!("");
        r
    }
}

/// 0x2de9c: the diagnostic code for a failed register access's error (0 to -9), 151 for any other. SGI's is a jump table;
/// Rust's table is 36 bytes over its 68, so this is an overflow function.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2de9c")]
#[unsafe(link_section = ".text.ovf.fn_2de9c")]
pub unsafe extern "C" fn diag_code_for_access_error(err: u64) -> u64 {
    unsafe {
        let idx = (err as u32).wrapping_add(9) as i32 as i64 as u64;
        let code = if idx < 10 { [200u8, 204, 200, 203, 150, 150, 201, 201, 202, 0][idx as usize] as u64 } else { 151 };
        names::make_diag_code(0, code)
    }
}

/// 0x2dee0: the seven entries of SGI's jump table behind 0x2de9c, each handing it one error of its case. The Rust
/// 0x2de9c never reads the table; the entries are kept so a stale jump still lands.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2dee0")]
#[unsafe(link_section = ".text.fn_2dee0")]
pub unsafe extern "C" fn access_error_code_cases() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "j fn_2de9c",
        "move $4, $0",
        ".global rb_fn_2dee0_at_8",
        "rb_fn_2dee0_at_8:",
        "j fn_2de9c",
        "li $4, -1",
        ".global rb_fn_2dee0_at_10",
        "rb_fn_2dee0_at_10:",
        "j fn_2de9c",
        "li $4, -2",
        ".global rb_fn_2dee0_at_18",
        "rb_fn_2dee0_at_18:",
        "j fn_2de9c",
        "li $4, -4",
        ".global rb_fn_2dee0_at_20",
        "rb_fn_2dee0_at_20:",
        "j fn_2de9c",
        "li $4, -6",
        ".global rb_fn_2dee0_at_28",
        "rb_fn_2dee0_at_28:",
        "j fn_2de9c",
        "li $4, -8",
        ".global rb_fn_2dee0_at_30",
        "rb_fn_2dee0_at_30:",
        "j fn_2de9c",
        "li $4, -9",
        ".set pop",
    )
}

/// 0x2df2c: the Hub send-data error test, like 0x2dae8 but reading the counters at 0x608088 (a router's port register for a
/// router) and failing with 152 (205). A chip type other than 0 or 1 gives a stack word nobody wrote, as SGI's does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2df2c")]
#[unsafe(link_section = ".text.fn_2df2c")]
pub unsafe extern "C" fn hub_send_data_error_test(mode: u64) -> u64 {
    unsafe {
        let stale: u64;
        asm!("lw {v}, 8($sp)", v = out(reg) stale, options(nostack, readonly, preserves_flags));
        if mode == MODE_SKIP {
            return 0;
        }
        let text = got_x!(-32424);
        if names::link_is_up() == 0 {
            names::console_printf(text + 19272);
            return 0;
        }
        let _ = rd64(got_x!(-30336));
        let inject = rd64(got_x!(-30328));
        let mut kind = 0u64;
        let k = addr_of_mut!(kind) as u64;
        (names::hub_block_read_local(0, 0, NI_STATUS_REV, k) as u64);
        let mut word = 0u64;
        let w = addr_of_mut!(word) as u64;
        let name = text + 19328;
        let (counts_text, fail, counts) = match rd64(k) & 0xf {
            0 => {
                if mode == MODE_ALL {
                    names::console_printf(text + 19304);
                }
                let e = (names::hub_block_read_local(0, 0, NI_ERR_COUNTS, w) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                wr64(got_x!(-30328), inject ^ 1);
                let e = (names::hub_block_write_local(0, 0, NI_ERR_CLEAR, !0) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let e = (names::hub_block_read_local(0, 0, NI_ERR_COUNTS, w) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                (19352, 152, rd64(w))
            }
            1 => {
                if mode == MODE_ALL {
                    names::console_printf(text + 19408);
                }
                let e = (names::hub_block_read_local(0, 0, 0, w) as u64);
                if e != 0 {
                    return names::diag_code_for_access_error((e as u64));
                }
                let port = (rd64(w) >> 46) & 7;
                let reg = ((port as u32) << 16) as i32 as i64 as u64;
                let e = (names::hub_block_write_local(0, 0, reg | 0x88, 0) as u64);
                if e != 0 {
                    return names::diag_code_for_access_error((e as u64));
                }
                wr64(got_x!(-30328), inject ^ 1);
                (names::hub_block_read_local(0, 0, NI_RTR_PORT_DATA, w) as u64);
                let e = (names::hub_block_write_local(0, 0, NI_RTR_PORT_DATA, rd64(w)) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                let e = (names::hub_block_read_local(0, 0, reg | 8, w) as u64);
                if e != 0 {
                    return data_test_access_failed(name, (e as u64));
                }
                (19440, 205, rd64(w))
            }
            _ => return stale as u32 as i32 as i64 as u64,
        };
        let (lo, hi) = (counts & 0xff, (counts >> 8) & 0xff);
        if mode == MODE_ALL {
            names::console_printf(text + counts_text, hi, lo);
        }
        if hi | lo == 0 {
            return data_test_failed(name, names::make_diag_code(0, fail));
        }
        let code = names::make_diag_code(0, 0);
        names::print_name_tag(text + 19376, mode);
        code
    }
}

/// 0x2e350: 0x2df2c with mode 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2e350")]
#[unsafe(link_section = ".text.fn_2e350")]
pub unsafe extern "C" fn hub_send_data_error_test_quiet() -> u64 {
    unsafe {
        let r = names::hub_send_data_error_test(1);
        asm!("");
        r
    }
}

/// 0x443d0: where a widget sits, for a diagnostic line: stores its node's module number (the variable named at pool +376 when
/// the word at 0x10000090 is set, else +392; default "0") at `module_out` and its slot's low nibble at `slot_out`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_443d0")]
#[unsafe(link_section = ".text.fn_443d0")]
pub unsafe extern "C" fn widget_module_and_slot(win: u64, module_out: u64, slot_out: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 1]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        let name = if rd32(0x9000_0000_1000_0090) != 0 { 376 } else { 392 };
        let node = (win >> 32) & 0xff;
        names::env_lookup(node, POOL_C + name, buf, POOL_C + 1320, 0);
        wr16(module_out, (names::parse_decimal(buf) as u64) as u16);
        let slot = names::crossbow_widget_to_slot(names::crossbow_number_of_node(node), (win >> 24) & 0xff);
        wr32(slot_out, (slot & 0xf) as u32);
        slot
    }
}

/// 0x53744: the Hub diagnostic's first failure line (name, slot, processor as 32-bit numbers), only for a name that starts
/// with "hub". Gives the name check's difference, or the printer's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_53744")]
#[unsafe(link_section = ".text.fn_53744")]
pub unsafe extern "C" fn print_hub_diag_failure(name: u64, slot: u64, cpu: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        names::copy_string_by_words(buf, name, 14);
        wr8(buf + 14, 0);
        let diff = names::strncmp_words(buf, got_x!(-31088) + 28000, 3);
        if diff != 0 {
            return diff as u64;
        }
        names::console_printf(got_x!(-31088) + 28008, buf, slot as i32 as i64 as u64, cpu as i32 as i64 as u64) as u64
    }
}

/// 0x588e0: clears this processor's bit (23, or 22 for the other) of the Hub register at gp-30920, shows `code` if bit 21 then
/// reads clear, and blinks the LEDs every 250 ms, xoring `code` in, until the link check says 3 (never with flag 4).
/// Flag 1 reports to 0x5340, flag 2 returns, else the processor is disabled. Gives the last callee's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_588e0")]
#[unsafe(link_section = ".text.fn_588e0")]
pub unsafe extern "C" fn show_failure_leds(code: u64, flags: u64) -> u64 {
    unsafe {
        let mut deadline = names::usec_now();
        let cpu = names::cpu_number();
        let reg = got_x!(-30920);
        wr64(reg, rd64(reg) & if cpu == 0 { !(1u64 << 23) } else { !(1u64 << 22) });
        if rd64(reg) & (1 << 21) == 0 {
            wr64(reg, rd64(reg) | (1 << 21));
            names::display_hex_byte(names::slot_nibble(), code);
        }
        let mut led = 0u64;
        while flags & 4 != 0 || names::call_link_check_entry() == 0 || names::call_f3_handler() != 3 {
            names::set_led(led);
            deadline += 250_000;
            while names::usec_now() < deadline {}
            led = (led ^ code) as u32 as i32 as i64 as u64;
        }
        let mut last = 3;
        if flags & 1 != 0 {
            last = names::fatal_reset_entry(0, 253, got_x!(-31024) + 12360);
        }
        if flags & 2 == 0 {
            last = names::disable_cpu_permanently();
        }
        last
    }
}

/// 0x58a40: a diagnostic's failure line (name, text), then its result line with the name cut to 14 bytes, `code` and the
/// text cut to 26. Rust holds two more saved registers than SGI's 132 bytes allow, so this is an overflow function.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58a40")]
#[unsafe(link_section = ".text.ovf.fn_58a40")]
pub unsafe extern "C" fn report_diag_failure(name: u64, code: u64, text: u64) -> u64 {
    unsafe {
        let mut bufs = MaybeUninit::<[[u64; 2]; 3]>::uninit();
        let a = bufs.as_mut_ptr() as u64;
        let b = a + 16;
        names::copy_string_by_words(a, name, 14);
        wr8(a + 14, 0);
        names::copy_string_by_words(b, text, 26);
        wr8(b + 26, 0);
        names::console_printf(got_x!(-31000) + 27928, name, text);
        names::console_printf(got_x!(-31000) + 27944, a, code, b) as u64
    }
}





/// 0x38148: 1 when `code` is the first byte of one of the table's 24 entries (24 bytes each), else formats it into a scratch buffer and returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38148")]
#[unsafe(link_section = ".text.fn_38148")]
pub unsafe extern "C" fn diagnostic_code_known(code: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 24]>::uninit();
        let base = got_x!(-31176);
        let mut p = base + 0x55860;
        loop {
            asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags)); // keeps the shift out of the induction
            let first = (rd32(p & !3) << ((p & 3) * 8)) >> 24;
            if code == first as u64 {
                return 1;
            }
            p += 24;
            if p == base + 0x55aa0 {
                break;
            }
        }
        names::format_code_label(code, buf.as_mut_ptr() as *mut u8);
        0
    }
}



/// 0x3ecfc: prints the exception program counter, bad virtual address and cause register, one console line each.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ecfc")]
#[unsafe(link_section = ".text.fn_3ecfc")]
pub unsafe extern "C" fn print_exception_registers() {
    unsafe {
        names::console_printf(pool_a(0x71ff8), names::read_epc());
        names::console_printf(pool_a(0x72010), names::read_bad_vaddr());
        names::console_printf(pool_a(0x72028), names::read_cause_5ae28());
    }
}

/// 0x43878: `(flags, xbow)`: the crossbow register diagnostic, under the fault catcher and the register lock: ID word, scratch
/// patterns, access-violation bit, status word, a forced interrupt at the Hub. Gives 0, 80 (fault) or 50 (failed check or lock).
#[inline(never)]
#[unsafe(export_name = "rb_fn_43878")]
#[unsafe(link_section = ".text.fn_43878")]
pub unsafe extern "C" fn xbow_register_diag(flags: u64, xbow: u64) -> u64 {
    unsafe {
        let mut nf = MaybeUninit::<Nofault>::uninit();
        let nf = nf.as_mut_ptr();
        let text = pool_a(0x6dfe8);
        let name = pool_a(0x745a8);
        if arm(nf) != 0 {
            return exception_exit(nf, text, name, 80);
        }
        let mode = flags & 0xf;
        if mode == MODE_SKIP {
            disarm(nf);
            return 0;
        }
        if flags & F_PRINT != 0 {
            names::console_printf(pool_a(0x745b8), name, xbow);
        }
        let verbose = flags & F_VERBOSE != 0;
        let show = verbose || mode == MODE_ALL;
        if names::lock_acquire(xbow, show as u64, name) == 0 {
            disarm(nf);
            names::report_diag_failure(name, 50, text + T_BLANK);
            return 50;
        }
        names::hub_node_id();
        let id = lw(xbow + 4);
        let mut errors = 0u64;
        if id & 1 == 0 {
            names::console_printf(pool_a(0x745e8), name, id);
            errors = 1;
        }
        let part = (id as u32 >> 12) & 0xffff;
        let mut xbow_part = false;
        if part != 0 {
            if part == 0xd000 || part == 0xd100 {
                xbow_part = true;
            } else {
                errors += 1;
                names::console_printf(pool_a(0x74610), name, 0u64, 0xd000u64, 0xd100u64, part as u64);
            }
        }
        wr32(xbow + 0x3c, 0x5a5a_5a5a);
        wr32(xbow + 0x34, 0xa5a5_a5a5);
        let back = lw(xbow + 0x3c);
        if back != 0x5a5a_5a5a {
            errors += 1;
            names::console_printf(pool_a(0x74640), name, 0x5a5a_5a5a, back);
        }
        let masked = lw(xbow + 0x34) & 0xffff_ffff_ff0f_ffff;
        if masked != 0xffff_ffff_a50d_a5a5 {
            errors += 1;
            names::console_printf(pool_a(0x74640), name, 0xffff_ffff_a50d_a5a5_u64, masked);
        }
        wr32(xbow + 0x3c, 0);
        wr32(xbow + 0x34, 0);
        wr32(xbow + 0x1c, 0xdead_beef);
        if rd32(xbow + 0x54) & 0x20 == 0 {
            errors += 1;
            names::console_printf(pool_a(0x74678), name);
        }
        let status = lw(xbow + 0xc);
        let node = (xbow >> 32) & 0xff;
        if rd32(xbow + 4) >> 28 < 5 && !xbow_part {
            if status != 0 {
                errors += 1;
                names::console_printf(pool_a(0x746a8), name);
            }
        } else if names::interface_nibble(((node << 48) as i64 >> 48) as u64) != (status as u32 >> 6) as u64 {
            errors += 1;
            names::console_printf(pool_a(0x746a8), name);
        }
        let hub = node << 32;
        let nibble = rd64(0x9200_0000_01c0_0020 + hub) & 0xf;
        wr32(xbow + 0x34, (((node << 6) | 0x8000) & 0xffff | nibble << 16 | 0x1000_0000) as u32);
        wr32(xbow + 0x3c, (PI_BASE + PI_INT_PEND_MOD as u32));
        wr32(xbow + 0x24, 0x20);
        wr32(xbow + 0x14, 0);
        let _ = rd32(xbow + 0xc);
        if rd32(xbow + 0xc) & 0x20 == 0 {
            errors += 1;
            names::console_printf(pool_a(0x74678), name);
        }
        let pend = rd64(0x9200_0000_0180_0098 + hub);
        if pend & 0x10000 != 0x10000 {
            errors += 1;
            names::console_printf(pool_a(0x746e0), name, 0x10000u64, pend);
        }
        let word = lw(xbow + 0x54);
        wr32(xbow + 0x34, 0);
        wr32(xbow + 0x3c, 0);
        wr32(xbow + 0x24, 0);
        names::lock_release(xbow, word);
        disarm(nf);
        if errors != 0 {
            names::report_diag_failure(name, 50, text + T_BLANK);
            return 50;
        }
        if verbose || mode == MODE_ALL {
            names::print_name_tag(name, flags);
        }
        0
    }
}
