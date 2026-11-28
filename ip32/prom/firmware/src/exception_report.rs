//! Handler tables and the reports for exceptions no handler takes over, kept as stock does: fill-all
//! leaves fault entry 0 alone, and the register dump's first value is the record address (stock's `$5`).

mod sys;
mod tables;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim_tests;
#[cfg(all(test, not(target_arch = "mips")))]
mod fixture_tests;

use sys::{r32, w32, Arg};

// The stock message strings, the first copy's address in each comment.
// 0x8104c9b4, 0x8104c9e4
const MSG_BAD_HANDLER: &[u8] = b"Bad install handler address. Not word aligned\n\0";
const MSG_ADDRESS: &[u8] = b"Address %x\n\0";
// 0x8104c9f0, 0x8104ca18, 0x8104ca3c, 0x8104ca64
const MSG_INSTALL_FAULT: &[u8] = b"Bad install index into FaultTbl: %x\n\0";
const MSG_INSTALL_INT: &[u8] = b"Bad install index into IntTbl: %x\n\0";
const MSG_INSTALL_CACHE: &[u8] = b"Bad install index into CacheErrTbl: %x\n\0";
const MSG_INSTALL_TABLE: &[u8] = b"Bad install index into fault tables: %x\n\0";
// 0x8104ca90, 0x8104cab4, 0x8104cad8, 0x8104cb00
const MSG_REMOVE_FAULT: &[u8] = b"Bad remove index into FaultTbl: %x\n\0";
const MSG_REMOVE_INT: &[u8] = b"Bad remove index into IntTbl: %x\n\0";
const MSG_REMOVE_CACHE: &[u8] = b"Bad remove index into CacheErrTbl: %x\n\0";
const MSG_REMOVE_TABLE: &[u8] = b"Bad remove index into fault tables: %x\n\0";
// 0x8104cb28
const MSG_FILL_ALL: &[u8] = b"FillAll(addr= %x) Routine\n\0";
// 0x8104cb44
const MSG_UNEXPECTED: &[u8] = b"Unexpected exception\0";
// 0x8104cb5c, 0x8104cb74, 0x8104cb84, 0x8104cb90, 0x8104cbac
const MSG_NESTED: &[u8] = b"\r\nNESTED EXCEPTION #\0";
const MSG_AT_ERROR_EPC: &[u8] = b" at ErrorEPC: \0";
const MSG_AT_EPC: &[u8] = b" at EPC: \0";
const MSG_FIRST_PC: &[u8] = b"; first exception at PC: \0";
const MSG_CRLF: &[u8] = b"\r\n\0";
// 0x8104cbb0, 0x8104cbc0, 0x8104cbe8, 0x8104cbd8, 0x8104cbfc
const MSG_EXCEPTION: &[u8] = b"\nException: %r\n\0";
const MSG_STATUS: &[u8] = b"Status register: %R\n\0";
const MSG_CAUSE: &[u8] = b"Cause register: %R\n\0";
const MSG_ERROR_EPC: &[u8] = b"Error EPC: %#x\n\0";
const MSG_EXC_PC: &[u8] = b"Exception PC: 0x%x, Exception RA: 0x%x\n\0";
// 0x8104cc24 .. 0x8104cd1c: the cause-code texts, in the order the cases print them
const MSG_TLB_MODIFIED: &[u8] = b"TLB Modified\0";
const MSG_READ_TLB_MISS: &[u8] = b"Read TLB miss\0";
const MSG_WRITE_TLB_MISS: &[u8] = b"Write TLB miss\0";
const MSG_READ_ADDRESS_ERROR: &[u8] = b"Read address error\0";
const MSG_WRITE_ADDRESS_ERROR: &[u8] = b"Write address error\0";
const MSG_BUS_ERROR: &[u8] = b"%s Bus error\n\0";
const MSG_SYSTEM_CALL: &[u8] = b"System call\n\0";
const MSG_INTEGER_OVERFLOW: &[u8] = b"Integer overflow\n\0";
const MSG_COPROCESSOR: &[u8] = b"Coprocessor Unusable\n\0";
const MSG_INTERRUPT: &[u8] = b"Interrupt exception\n\0";
const MSG_INSTR_FETCH_COHERENCY: &[u8] = b"Instruction-Fetch Virtual Coherency\0";
const MSG_DATA_READ_COHERENCY: &[u8] = b"Data-Read Virtual Coherency\0";
const MSG_BREAKPOINT: &[u8] = b"Breakpoint exception at address 0x%x\n\0";
const MSG_RESERVED: &[u8] = b"Reserved Instruction exception, contents of PC = 0x%x\n\0";
const MSG_TRAP: &[u8] = b"Processor Trap exception at address 0x%x\n\0";
const MSG_WATCH: &[u8] = b"Watchpoint-Reference exception at address 0x%x\n\0";
const MSG_FPE: &[u8] = b"Floating-Point: 0x%x\n\0";
const MSG_BAD_ADDRESS: &[u8] = b" exception, bad address: 0x%x\n\0";
const MSG_BAD_CAUSE: &[u8] = b"  ??, showfault, bad `cause' case:  code %d (0x%x)\n\0";
// 0x8104ce5c .. 0x8104cf10: the register dump
const MSG_SAVED_REGS: &[u8] = b"  Saved user regs in hex (&gpda 0x%x, &_regs 0x%x):\n\0";
const MSG_ARG: &[u8] = b"  arg: %x %x %x %x\n\0";
const MSG_TMP: &[u8] = b"  tmp: %x %x %x %x %x %x %x %x\n\0";
const MSG_SVE: &[u8] = b"  sve: %x %x %x %x %x %x %x %x\n\0";
const MSG_T8: &[u8] = b"  t8 %x t9 %x at %x v0 %x v1 %x k1 %x\n\0";
const MSG_GP: &[u8] = b"  gp %x fp %x sp %x ra %x\n\0";
// 0x8104cf2c .. 0x8104d010: the cache error
const MSG_CACHE_ERR: &[u8] = b"CacheErr %R\n\0";
const MSG_ECC_BANNER: &[u8] = b"--> ECC/Parity ERROR \0";
const MSG_EXTERNAL: &[u8] = b"RESULTING FROM EXTERNAL RQST!\n\0";
const MSG_SYSAD: &[u8] = b"on the SysAD bus\n\0";
const MSG_DURING: &[u8] = b" during %s reference, %s cache\n\0";
const MSG_DATA_AND_TAG: &[u8] = b"        data- AND tag-field error\n\0";
const MSG_FIELD_ERROR: &[u8] = b"        %s-field error\n\0";

// The record words the handlers read and write, as byte offsets from the record base.
const EPC: u32 = 0x04;
const BAD_VADDR: u32 = 0x10;
const CAUSE: u32 = 0x14;
const STATUS: u32 = 0x1c;
const CODE: u32 = 0x20;
const WORD_9: u32 = 0x24;
const DEPTH: u32 = 0x34;
const FIRST_PC: u32 = 0x38;
const CACHE_ERR: u32 = 0x50;
const ERROR_EPC: u32 = 0x54;
const FRAME: u32 = 0x48;
const JMP_BUF: u32 = 0x4c;
/// The frame word that holds the return address.
const FRAME_RA: u32 = 0x7c;
/// Bytes of one CPU's record; the boot CPU is 0.
const RECORD_STRIDE: u32 = 0x200;

const KIND_FAULT: u32 = 0x100;
const KIND_INT: u32 = 0x200;
const KIND_FILL: u32 = 0x400;
const KIND_CACHE: u32 = 0x500;
const FAULT_ENTRIES: u32 = 32;
const INT_ENTRIES: u32 = 8;
const CACHE_ENTRIES: u32 = 3;

/// Cause bits 2 to 6 are the exception code, scaled by 4.
const EXC_MASK: u32 = 0x7c;

/// Digits per number: a 32-bit value in base 2 at most, plus the NUL.
type NumBuf = [u8; 36];

fn record(cpu: u32) -> u32 {
    sys::record_base() + cpu * RECORD_STRIDE
}

fn table_entry(base: u32, i: u32) -> u32 {
    base + 4 * i
}

/// The entry every table starts with, and the one remove restores.
fn default_handler() -> u32 {
    unexpected_exception as *const () as usize as u32
}

/// Set every table entry to the default handler and enable the register dump. Stock loads these
/// words with the image; the trap set-up calls this before any handler can run.
pub fn init_tables() {
    let d = default_handler();
    for i in 0..FAULT_ENTRIES {
        w32(table_entry(sys::fault_table(), i), d);
    }
    for i in 0..INT_ENTRIES {
        w32(table_entry(sys::int_table(), i), d);
    }
    for i in 0..CACHE_ENTRIES {
        w32(table_entry(sys::cache_table(), i), d);
    }
    sys::set_dump_saved_regs(1);
}

/// Stock 0x81018514: put `handler` in the table `index` names; 0 on success, 1 when refused.
pub fn install_exception_handler(index: u32, handler: u32) -> u32 {
    let index = index & 0xffff;
    if handler & 3 != 0 {
        sys::printf(MSG_BAD_HANDLER, &[]);
        sys::printf(MSG_ADDRESS, &[Arg::Num(handler)]);
        return 1;
    }
    match index & 0xff00 {
        KIND_FAULT if index != KIND_FAULT && (index & 0xff) < FAULT_ENTRIES => {
            w32(table_entry(sys::fault_table(), index & 0xff), handler);
        }
        KIND_FAULT => {
            sys::printf(MSG_INSTALL_FAULT, &[Arg::Num(index)]);
            return 1;
        }
        KIND_INT if (index & 0xff) < INT_ENTRIES => {
            w32(table_entry(sys::int_table(), index & 0xff), handler);
        }
        KIND_INT => {
            sys::printf(MSG_INSTALL_INT, &[Arg::Num(index)]);
            return 1;
        }
        KIND_FILL => fill_all_exception_handlers(handler),
        KIND_CACHE if (index & 0xff) < CACHE_ENTRIES => {
            w32(table_entry(sys::cache_table(), index & 0xff), handler);
        }
        KIND_CACHE => {
            sys::printf(MSG_INSTALL_CACHE, &[Arg::Num(index)]);
            return 1;
        }
        _ => {
            sys::printf(MSG_INSTALL_TABLE, &[Arg::Num(index)]);
            return 1;
        }
    }
    0
}

/// Stock 0x8101867c: put the default handler back in the table entry `index` names.
pub fn remove_exception_handler(index: u32) -> u32 {
    let d = default_handler();
    match index & 0xff00 {
        KIND_FAULT if index != KIND_FAULT && (index & 0xff) < FAULT_ENTRIES => {
            w32(table_entry(sys::fault_table(), index & 0xff), d);
        }
        KIND_FAULT => {
            sys::printf(MSG_REMOVE_FAULT, &[Arg::Num(index)]);
            return 1;
        }
        KIND_INT if (index & 0xff) < INT_ENTRIES => {
            w32(table_entry(sys::int_table(), index & 0xff), d);
        }
        KIND_INT => {
            sys::printf(MSG_REMOVE_INT, &[Arg::Num(index)]);
            return 1;
        }
        KIND_FILL => fill_all_exception_handlers(d),
        KIND_CACHE if (index & 0xff) < CACHE_ENTRIES => {
            w32(table_entry(sys::cache_table(), index & 0xff), d);
        }
        KIND_CACHE => {
            sys::printf(MSG_REMOVE_CACHE, &[Arg::Num(index)]);
            return 1;
        }
        _ => {
            sys::printf(MSG_REMOVE_TABLE, &[Arg::Num(index)]);
            return 1;
        }
    }
    0
}

/// Stock 0x810187b0: point the tables at `handler`. Fault entry 0 is skipped, as stock's loop
/// starts one word in.
pub fn fill_all_exception_handlers(handler: u32) {
    sys::printf(MSG_FILL_ALL, &[Arg::Num(handler)]);
    for i in 1..FAULT_ENTRIES {
        w32(table_entry(sys::fault_table(), i), handler);
    }
    for i in 0..INT_ENTRIES {
        w32(table_entry(sys::int_table(), i), handler);
    }
    for i in 0..CACHE_ENTRIES {
        w32(table_entry(sys::cache_table(), i), handler);
    }
}

/// Stock 0x8101883c: the handler every table entry starts with. Longjmps to the saved buffer and
/// clears it, or reports the exception, resets the exception state and panics.
pub fn unexpected_exception() {
    let cpu = sys::current_cpu();
    let rec = record(cpu);
    if r32(rec + FRAME) == 0 {
        w32(rec + FRAME, sys::default_frame());
    }
    let jmp = r32(rec + JMP_BUF);
    if jmp != 0 {
        w32(rec + JMP_BUF, 0);
        w32(rec + WORD_9, 0);
        sys::longjmp(jmp, 1);
    }
    report_exception(cpu);
    sys::reset_exception_state();
    sys::panic_text(MSG_UNEXPECTED);
}

/// Stock 0x8101839c: run the handler the exception's cause selects. A cause code other than 0 calls that
/// fault table entry; code 0 is an interrupt (except in a cache error) and calls the interrupt table's entry
/// for each pending line the Status mask lets through, highest first. The handlers' results are or-ed.
#[cfg(target_arch = "mips")]
pub extern "C" fn decode_exception_cause() -> u32 {
    let rec = record(sys::current_cpu());
    let cause = r32(rec + CAUSE);
    let code = (cause & EXC_MASK) >> 2;
    let call = |entry: u32| -> u32 {
        let handler: extern "C" fn() -> u32 = unsafe { core::mem::transmute(entry as usize) };
        handler()
    };
    if code != 0 {
        return call(r32(table_entry(sys::fault_table(), code)));
    }
    if r32(rec + CODE) == 5 {
        return 0;
    }
    let pending = (cause >> 8) & 0xff;
    let enabled = (r32(rec + STATUS) >> 8) & 0xff;
    let mut result = 0;
    for line in (0..INT_ENTRIES).rev() {
        if pending >> line & 1 != 0 && enabled >> line & 1 != 0 {
            result |= call(r32(table_entry(sys::int_table(), line)));
        }
    }
    result
}

/// Stock 0x81018d70: report the exception of the CPU the caller runs on.
pub fn report_current_exception() {
    report_exception(sys::current_cpu());
}

/// Stock 0x810188cc: report the exception in `cpu`'s record. A second exception while one is
/// being reported prints the nesting and stops.
pub fn report_exception(cpu: u32) {
    let rec = record(cpu);
    sys::clear_current();
    let frame = r32(rec + FRAME);
    let depth = r32(rec + DEPTH);
    w32(rec + DEPTH, depth.wrapping_add(1));
    if depth != 0 {
        report_nested(rec, depth);
    }
    let code = r32(rec + CODE);
    sys::printf(MSG_EXCEPTION, &[Arg::Num(code), Arg::Num(sys::table_exc())]);
    sys::printf(MSG_STATUS, &[Arg::Num(r32(rec + STATUS)), Arg::Num(sys::table_status())]);
    if code == 5 {
        let error_epc = r32(rec + ERROR_EPC);
        w32(rec + FIRST_PC, error_epc);
        sys::printf(MSG_ERROR_EPC, &[Arg::Num(error_epc)]);
        cache_error_decode(r32(rec + CACHE_ERR));
        sys::ecc_decode_hang();
    }
    let epc = r32(rec + EPC);
    let cause = r32(rec + CAUSE);
    w32(rec + FIRST_PC, epc);
    sys::printf(MSG_CAUSE, &[Arg::Num(cause), Arg::Num(sys::table_cause())]);
    sys::printf(MSG_EXC_PC, &[Arg::Num(epc), Arg::Num(r32(frame + FRAME_RA))]);
    if code == 2 {
        report_bad_address(rec);
    } else {
        report_cause(rec, cause & EXC_MASK, cause);
    }
    finish_report(cpu, rec);
}

/// The end of a report: the no-op hook, the second hook, the register dump when it is enabled,
/// and the depth cleared.
fn finish_report(cpu: u32, rec: u32) {
    report_hook(cpu);
    crate::crash_hooks::crash_hooks_fn_002ab0();
    if sys::dump_saved_regs() != 0 {
        report_saved_regs(cpu);
    }
    w32(rec + DEPTH, 0);
}

fn report_hook(_cpu: u32) {}

fn report_bad_address(rec: u32) {
    sys::printf(MSG_BAD_ADDRESS, &[Arg::Num(r32(rec + BAD_VADDR))]);
}

/// Name the exception from its code, scaled by 4 (`b`). Codes 0 to 15 have a case each; the
/// ranges above name the watch exception and the one data-read coherency case.
fn report_cause(rec: u32, b: u32, cause: u32) {
    if b < 61 {
        report_code(rec, b / 4);
        return;
    }
    if b < 93 {
        if b == 92 {
            sys::printf(MSG_WATCH, &[Arg::Num(r32(rec + BAD_VADDR))]);
        } else {
            report_unknown_cause(cause);
        }
    } else if b < 101 {
        if b != 100 {
            report_unknown_cause(cause);
        }
    } else if b == 124 {
        sys::printf(MSG_DATA_READ_COHERENCY, &[]);
        report_bad_address(rec);
    } else if b != 104 {
        report_unknown_cause(cause);
    }
}

fn report_unknown_cause(cause: u32) {
    sys::printf(MSG_BAD_CAUSE, &[Arg::Num((cause & EXC_MASK) >> 2), Arg::Num(cause)]);
}

/// The cases for exception codes 0 to 15, in stock's order. The bus-error case reads its label
/// from the code (`b`) and the code's cases fall into the bad-address print where stock does.
fn report_code(rec: u32, code: u32) {
    match code {
        0 => sys::printf(MSG_INTERRUPT, &[]),
        1 => {
            sys::printf(MSG_TLB_MODIFIED, &[]);
            report_bad_address(rec);
        }
        2 => {
            sys::printf(MSG_READ_TLB_MISS, &[]);
            report_bad_address(rec);
        }
        3 => {
            sys::printf(MSG_WRITE_TLB_MISS, &[]);
            report_bad_address(rec);
        }
        4 => {
            sys::printf(MSG_READ_ADDRESS_ERROR, &[]);
            report_bad_address(rec);
        }
        5 => {
            sys::printf(MSG_WRITE_ADDRESS_ERROR, &[]);
            report_bad_address(rec);
        }
        6 | 7 => {
            // Stock labels Data only when the code and the scaled code are both zero, which the
            // interrupt case takes first, so the bus error always reads Instruction.
            sys::printf(MSG_BUS_ERROR, &[Arg::Str(b"Instruction\0")]);
        }
        8 => sys::printf(MSG_SYSTEM_CALL, &[]),
        9 => sys::printf(MSG_BREAKPOINT, &[Arg::Num(r32(rec + BAD_VADDR))]),
        10 => sys::printf(MSG_RESERVED, &[Arg::Num(r32(r32(rec + EPC)))]),
        11 => sys::printf(MSG_COPROCESSOR, &[]),
        12 => sys::printf(MSG_INTEGER_OVERFLOW, &[]),
        13 => sys::printf(MSG_TRAP, &[Arg::Num(r32(rec + BAD_VADDR))]),
        14 => {
            sys::printf(MSG_INSTR_FETCH_COHERENCY, &[]);
            report_bad_address(rec);
        }
        _ => sys::printf(MSG_FPE, &[Arg::Num(sys::read_fcr31())]),
    }
}

/// Stock 0x81018d98: print the saved registers of `cpu`'s frame. An empty frame pointer points at
/// the frame area that follows the record.
pub fn report_saved_regs(cpu: u32) {
    let rec = record(cpu);
    let mut frame = r32(rec + FRAME);
    if frame == 0 {
        frame = sys::default_frame();
        w32(rec + FRAME, frame);
    }
    // The first value on each line below is the record address: stock's `$5` at that point.
    let f = |off: u32| r32(frame + off);
    sys::printf(MSG_SAVED_REGS, &[Arg::Num(rec), Arg::Num(frame)]);
    sys::printf(MSG_ARG, &[Arg::Num(rec), Arg::Num(f(0x20)), Arg::Num(f(0x24)), Arg::Num(f(0x28))]);
    sys::printf(
        MSG_TMP,
        &[
            Arg::Num(rec),
            Arg::Num(f(0x40)),
            Arg::Num(f(0x44)),
            Arg::Num(f(0x48)),
            Arg::Num(f(0x4c)),
            Arg::Num(f(0x50)),
            Arg::Num(f(0x54)),
            Arg::Num(f(0x58)),
        ],
    );
    sys::printf(
        MSG_SVE,
        &[
            Arg::Num(rec),
            Arg::Num(f(0x80)),
            Arg::Num(f(0x84)),
            Arg::Num(f(0x88)),
            Arg::Num(f(0x8c)),
            Arg::Num(f(0x90)),
            Arg::Num(f(0x94)),
            Arg::Num(f(0x98)),
        ],
    );
    sys::printf(
        MSG_T8,
        &[Arg::Num(rec), Arg::Num(f(0xc0)), Arg::Num(f(0xc4)), Arg::Num(f(0xc8)), Arg::Num(f(0xcc)), Arg::Num(f(0x08))],
    );
    sys::printf(MSG_GP, &[Arg::Num(rec), Arg::Num(f(0xe0)), Arg::Num(f(0xe4)), Arg::Num(f(0xf0))]);
}

/// Stock 0x81018fe0: decode a cache error register value.
pub fn cache_error_decode(value: u32) {
    sys::printf(MSG_CACHE_ERR, &[Arg::Num(value), Arg::Num(sys::table_cache())]);
    // Bit 29 with bit 28 gives the kind: 0 neither, 1 data, 2 tag, 3 both.
    let kind = match (value & 1 << 29 != 0, value & 1 << 28 != 0) {
        (false, false) => 0,
        (false, true) => 2,
        (true, false) => 1,
        (true, true) => 3,
    };
    sys::printf(MSG_ECC_BANNER, &[]);
    if value & 1 << 27 != 0 {
        sys::printf(MSG_EXTERNAL, &[]);
        return;
    }
    if value & 1 << 26 != 0 {
        sys::printf(MSG_SYSAD, &[]);
        return;
    }
    let cache: &'static [u8] = if value & 1 << 31 != 0 { b"data\0" } else { b"instr\0" };
    let level: &'static [u8] = if value & 1 << 30 != 0 { b"secondary\0" } else { b"primary\0" };
    sys::printf(MSG_DURING, &[Arg::Str(cache), Arg::Str(level)]);
    match kind {
        0 => {}
        3 => sys::printf(MSG_DATA_AND_TAG, &[]),
        _ => {
            let which: &'static [u8] = if kind == 1 { b"data\0" } else { b"tag\0" };
            sys::printf(MSG_FIELD_ERROR, &[Arg::Str(which)]);
        }
    }
}

/// Stock 0x810188cc's nested path: print where the second exception came in and stop.
fn report_nested(rec: u32, depth: u32) -> ! {
    let mut buf: NumBuf = [0; 36];
    sys::puts(MSG_NESTED);
    sys::number(&mut buf, depth, 10);
    sys::puts(&buf);
    if r32(rec + CODE) == 5 {
        sys::puts(MSG_AT_ERROR_EPC);
        sys::number(&mut buf, r32(rec + ERROR_EPC), 16);
    } else {
        sys::puts(MSG_AT_EPC);
        sys::number(&mut buf, r32(rec + EPC), 16);
    }
    sys::puts(&buf);
    sys::puts(MSG_FIRST_PC);
    sys::number(&mut buf, r32(rec + FIRST_PC), 16);
    sys::puts(&buf);
    sys::puts(MSG_CRLF);
    sys::spin()
}

