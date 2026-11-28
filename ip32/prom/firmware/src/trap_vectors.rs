//! Per-CPU exception state. The vector stubs and their copy to low memory are
//! in `traps`; this is the table of what an exception handler finds when it
//! runs. Only one CPU exists, so one record.

use crate::rt::Global;

pub use crate::traps::install as install_trap_vectors;

/// Words of a CPU's exception record, and bytes of its saved-register frame.
const RECORD_WORDS: usize = 128;
const FRAME_BYTES: usize = 0x2e8;

/// Marks a record as initialised; the handlers' first check.
const RECORD_MAGIC: u32 = 0xad_acab;
const RECORD_NO_OWNER: u32 = u32::MAX;

#[repr(C)]
pub struct ExceptionRecord {
    pub words: [u32; RECORD_WORDS],
    pub frame: [u8; FRAME_BYTES],
}

/// At SGI's address: the report prints it, and the vector code reaches the record through it.
#[unsafe(link_section = ".gpda")]
pub static EXCEPTION_RECORD: Global<ExceptionRecord> =
    Global::new(ExceptionRecord { words: [0; RECORD_WORDS], frame: [0; FRAME_BYTES] });

/// The CPU number the boot runs on; there is only one.
const BOOT_CPU: u32 = 0;

/// Set up the exception record of the CPU the firmware runs on: its number,
/// the ids it hands out, the default stack and frame, and the magic word.
pub fn init_exception_tables() {
    noop_exception_hook();
    crate::exception_report::init_tables();
    let r = EXCEPTION_RECORD.get();
    let frame = r.frame.as_ptr() as u32;
    let w = &mut r.words;
    let cpu = BOOT_CPU;
    let base = cpu << 16;
    w[0] = RECORD_MAGIC;
    w[0xb] = cpu;
    w[0xc] = cpu;
    w[9] = if cpu == BOOT_CPU { 0 } else { RECORD_NO_OWNER };
    let first = base.wrapping_add(0xf100);
    // Ids for the handler slots, consecutive from a base that depends on whether this is the boot CPU.
    let mut id = if cpu == BOOT_CPU { first } else { first.wrapping_add(2) };
    for slot in [1, 2, 3, 4, 5, 6, 7, 8, 10, 0x15, 0x14] {
        w[slot] = id;
        id = id.wrapping_add(1);
    }
    w[0x10] = 0;
    w[0x11] = crate::regs::HEAP_END;
    w[0x12] = frame;
    w[0xd] = 0;
    w[0xe] = base.wrapping_add(0xbeef);
    w[0x13] = 0;
}

/// Called first by `init_exception_tables`; empty in SGI's build.
pub fn noop_exception_hook() {}
