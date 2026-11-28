//! The loader for relocatable COFF objects: a program linked for no fixed address that carries
//! relocation records and (optionally) an external symbol table. The sections are placed one after
//! another from addresses the caller picks, every relocation record is applied, and the entry
//! address moved by the same amount is returned.
//!
//! Stock leaves a failed load by a long jump to a setjmp in the entry routine. Here every step
//! returns a `Result` and the entry routine does what the jump target did.

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::loader_reloc_regs::*;
use crate::rt::Global;
use sys::*;

// Messages, with the stock address of the first copy.
// 0x8104f150, 0x8104f188, 0x8104f190, 0x8104f184, 0x8104f194
const MSG_SIZE: &[u8] = b"%d+\0";
const MSG_SYMBOLIC: &[u8] = b"%+d+\0";
const MSG_COUNT: &[u8] = b"%d\0";
// 0x8104f160, 0x8104f178, 0x8104f17c
const MSG_UNEXPECTED_SECTION: &[u8] = b"\nUnexpected section \"\0";
const MSG_QUOTE_NL: &[u8] = b"\"\n\0";
const NAME_TEXT: &[u8] = b".text\0";
// 0x8104f198, 0x8104f1cc, 0x8104f1fc, 0x8104f220, 0x8104f23c
const MSG_STRIPPED: &[u8] = b"\nUndefined external symbol, binary is stripped.\n\0";
const MSG_SDATA_SBSS: &[u8] = b"\nUnexpected storage class scSData or scSBss\n\0";
const MSG_UNDEFINED: &[u8] = b"\nUndefined external symbol \"%s\"\n\0";
const MSG_STORAGE_CLASS: &[u8] = b"\nUnexpected storage class \0";
const MSG_SPACE_NL: &[u8] = b" \n\0";
// 0x8104f240, 0x8104f254
const MSG_ERROR_OPEN: &[u8] = b"Relocation error: \"\0";
const MSG_ERROR_CLOSE: &[u8] = b"\" \n\0";

// 0x8104f35c to 0x8104f578: the text of error codes 1 to 18 and then the text for any other.
const ERROR_TEXTS: [&[u8]; 18] = [
    b"2 REFLOS off same REFHI split over 64K boundary\0",
    b"no .text section present\0",
    b"unexpected .init section present\0",
    b"unexpected gp sections present\0",
    b"unexpected .lib section present\0",
    b"lseek failure\0",
    b"load error\0",
    b"unexpected section encountered\0",
    b"unsuccessful malloc\0",
    b"read failure\0",
    b"relocation of a JUMPADDR overflows\0",
    b"REFLO to sym with diff index than last REFHI\0",
    b"REFLO not preceded by REFHI\0",
    b"GPREL reloc of external doesn't work\0",
    b"unexpected gp-relative relocs\0",
    b"cache flush failed\0",
    b"unexpected section encountered\0",
    b"undefined symbol encountered\0",
];
const ERROR_UNKNOWN: &[u8] = b"unknown error message\0";

// 0x8104f258 to 0x8104f354: storage class names, classes 0 to 23.
const CLASS_NAMES: [&[u8]; 24] = [
    b"scNil\0",
    b"scText\0",
    b"scData\0",
    b"scBss\0",
    b"scRegister\0",
    b"scAbs\0",
    b"scUndefined\0",
    b"scCdbLocal\0",
    b"scBits\0",
    b"scCdbSystem\0",
    b"scRegImage\0",
    b"scInfo\0",
    b"scUserStruct\0",
    b"scSData\0",
    b"scSBss\0",
    b"scRData\0",
    b"scVar\0",
    b"scCommon\0",
    b"scSCommon\0",
    b"scVarRegister\0",
    b"scVariant\0",
    b"scSUndefined\0",
    b"scInit\0",
    b"scBasedVar\0",
];
const CLASS_UNKNOWN: &[u8] = b"Unknown\0";

// 0x8104f590 to 0x8104f66c
const SECTION_UNKNOWN: &[u8] = b"UNKNOWN SECTION TYPE\0";

/// Where each kind of section went, as indexes into the section table, 0x810623e0 in stock. They
/// outlive a load: a file with no section of a kind leaves the previous load's index in place.
const KIND_TEXT: usize = 0;
const KIND_RDATA: usize = 1;
const KIND_DATA: usize = 2;
const KIND_BSS: usize = 3;
static SECTION_INDEX: Global<[u16; 4]> = Global::new([0; 4]);

/// Whether the file being loaded is of the opposite byte order from the PROM's. Owned by the boot
/// loader's header reader (0x81060d20 in stock) and read here to swap the symbolic header.
pub static OPPOSITE_ENDIAN: Global<u32> = Global::new(0);

/// What a load holds: the caller's arguments, the tables it allocated and the symbolic-header
/// words it kept.
struct Load {
    fd: u32,
    error: u32,
    text: u32,
    data: u32,
    header: u32,
    sections: u32,
    bases: u32,
    relocs: u32,
    symbols: u32,
    strings: u32,
    string_bytes: u32,
    string_offset: u32,
    symbol_count: u32,
    symbol_offset: u32,
}

/// A failure already reported; the code is in the load.
struct Failed;
type Flow<T = ()> = Result<T, Failed>;

/// Report an error: the text of its code, then the code kept for the caller.
#[inline(never)]
fn fail<T>(load: &mut Load, code: u32) -> Flow<T> {
    printf(MSG_ERROR_OPEN, &[]);
    print_error_text(code);
    printf(MSG_ERROR_CLOSE, &[]);
    load.error = code;
    Err(Failed)
}

/// Print the text of an error code.
fn print_error_text(code: u32) {
    let text = code.checked_sub(1).and_then(|i| ERROR_TEXTS.get(i as usize)).copied().unwrap_or(ERROR_UNKNOWN);
    printf(text, &[]);
}

/// Print the name of a symbol storage class.
fn print_storage_class(class: u32) {
    printf(CLASS_NAMES.get(class as usize).copied().unwrap_or(CLASS_UNKNOWN), &[]);
}

/// Print the name of a section type: one `STYP_` value, any combination is unknown.
fn print_section_type(flags: u32) {
    let name: &[u8] = match flags {
        STYP_REG => b"STYP_REG\0",
        STYP_DSECT => b"STYP_DSECT\0",
        STYP_NOLOAD => b"STYP_NOLOAD\0",
        STYP_GROUP => b"STYP_GROUP\0",
        STYP_PAD => b"STYP_PAD\0",
        STYP_COPY => b"STYP_COPY\0",
        STYP_TEXT => b"STYP_TEXT\0",
        STYP_DATA => b"STYP_DATA\0",
        STYP_BSS => b"STYP_BSS\0",
        STYP_RDATA => b"STYP_RDATA\0",
        STYP_SDATA => b"STYP_SDATA\0",
        STYP_SBSS => b"STYP_SBSS\0",
        STYP_UCODE => b"STYP_UCODE\0",
        STYP_LIT8 => b"STYP_LIT8\0",
        STYP_LIT4 => b"STYP_LIT4\0",
        S_NRELOC_OVFL => b"S_NRELOC_OVFL\0",
        STYP_LIB => b"STYP_LIB\0",
        STYP_INIT => b"STYP_INIT\0",
        _ => SECTION_UNKNOWN,
    };
    printf(name, &[]);
}

/// Give back every table the load allocated. (The symbolic-header buffer is not one: stock never
/// frees it.)
fn release(load: &Load) {
    for block in [load.relocs, load.symbols, load.bases, load.strings] {
        if block != 0 {
            free_dma(block);
        }
    }
}

/// Allocate for the load, failing it when there is no memory.
fn alloc(load: &mut Load, bytes: u32) -> Flow<u32> {
    match malloc_aligned_dma(bytes) {
        0 => fail(load, ERR_MALLOC),
        block => Ok(block),
    }
}

/// Read `bytes` at the file's current position into `buffer`; anything short fails the load.
fn read_exact(load: &mut Load, buffer: u32, bytes: u32) -> Flow {
    let mut got = 0;
    if read(load.fd, buffer, bytes, &mut got) != 0 || bytes != got {
        return fail(load, ERR_READ);
    }
    Ok(())
}

/// Read `bytes` from file offset `offset` into `buffer`; the buffer. The offset is taken as signed
/// when the seek position is widened.
fn read_at(load: &mut Load, offset: u32, buffer: u32, bytes: u32) -> Flow<u32> {
    let high = if (offset as i32) < 0 { u32::MAX } else { 0 };
    if seek(load.fd, high, offset) != 0 {
        return fail(load, ERR_SEEK);
    }
    read_exact(load, buffer, bytes)?;
    Ok(buffer)
}

/// The index in the section table of the last section of a kind, as stock's halfword table gives it.
fn section_index(kind: usize) -> u32 {
    SECTION_INDEX.get()[kind] as i16 as i32 as u32
}

/// How far a section moved: where it was placed less where it was linked.
fn section_move(load: &Load, kind: usize) -> u32 {
    let index = section_index(kind);
    let placed = r32(load.bases.wrapping_add(index << 2));
    let linked = r32(load.sections.wrapping_add(index.wrapping_mul(S_SIZE_BYTES)) + S_VADDR);
    placed.wrapping_sub(linked)
}

/// Place each section: text from the caller's text address, the data kinds one after another from
/// the caller's data address, bss cleared. `bases` gets where each went.
fn place_sections(load: &mut Load) -> Flow {
    let count = r16(load.header + H_NSECTIONS);
    let mut text = load.text;
    let mut data = load.data;
    load.bases = alloc(load, count << 2)?;
    for i in 0..count {
        let section = load.sections.wrapping_add(i * S_SIZE_BYTES);
        let file_at = r32(section + S_FILE_POINTER);
        let size = r32(section + S_SIZE);
        let flags = r32(section + S_FLAGS) & STYP_MASK;
        if matches!(flags, STYP_TEXT | STYP_DATA | STYP_BSS | STYP_RDATA) && verbose() {
            printf(MSG_SIZE, &[size]);
        }
        let at = match flags {
            STYP_TEXT => {
                SECTION_INDEX.get()[KIND_TEXT] = i as u16;
                let at = read_at(load, file_at, text, size)?;
                text = at.wrapping_add(size);
                at
            }
            STYP_RDATA | STYP_DATA => {
                SECTION_INDEX.get()[if flags == STYP_RDATA { KIND_RDATA } else { KIND_DATA }] = i as u16;
                let at = read_at(load, file_at, data, size)?;
                data = at.wrapping_add(size);
                at
            }
            STYP_BSS => {
                SECTION_INDEX.get()[KIND_BSS] = i as u16;
                memset_zero(data, size);
                let at = data;
                data = data.wrapping_add(size);
                at
            }
            _ => {
                printf(MSG_UNEXPECTED_SECTION, &[]);
                print_section_type(flags);
                printf(MSG_QUOTE_NL, &[]);
                return fail(load, ERR_SECTION);
            }
        };
        w32(load.bases + (i << 2), at);
    }
    Ok(())
}

/// Check for a text section first, place the sections, then read the relocation records and, when
/// the file has a symbol table, the external symbols and their names.
fn read_tables(load: &mut Load) -> Flow {
    if strcmp(load.sections, static_addr(NAME_TEXT)) != 0 || r32(load.sections + S_SIZE) == 0 {
        return fail(load, ERR_NO_TEXT);
    }
    place_sections(load)?;
    let header = load.header;
    let mut records = 0u32;
    for i in 0..r16(header + H_NSECTIONS) {
        records = records.wrapping_add(r16(load.sections + i * S_SIZE_BYTES + S_RELOCS));
    }
    if records != 0 {
        let bytes = records << 3;
        load.relocs = alloc(load, bytes)?;
        if verbose() {
            printf(MSG_COUNT, &[bytes]);
        }
        read_at(load, r32(load.sections + S_RELOC_POINTER), load.relocs, bytes)?;
    }
    if r32(header + H_SYMBOL_POINTER) == 0 || r32(header + H_SYMBOLS) == 0 {
        return Ok(());
    }
    let symbolic = alloc(load, SYMBOLIC_BYTES)?;
    if verbose() {
        printf(MSG_SYMBOLIC, &[SYMBOLIC_BYTES]);
    }
    read_at(load, r32(header + H_SYMBOL_POINTER), symbolic, SYMBOLIC_BYTES)?;
    let swap = *OPPOSITE_ENDIAN.get() != 0;
    let word = |at: u32| if swap { r32(symbolic + at).swap_bytes() } else { r32(symbolic + at) };
    load.symbol_count = word(SYMBOLIC_SYMBOLS);
    load.string_bytes = word(SYMBOLIC_STRING_BYTES);
    load.string_offset = word(SYMBOLIC_STRING_OFFSET);
    load.symbol_offset = word(SYMBOLIC_SYMBOL_OFFSET);
    if load.symbol_count == 0 {
        return Ok(());
    }
    load.symbols = alloc(load, load.symbol_count.wrapping_mul(SYMBOL_ALLOCATION))?;
    load.strings = alloc(load, load.string_bytes)?;
    if verbose() {
        printf(MSG_SIZE, &[load.string_bytes]);
    }
    read_at(load, load.string_offset, load.strings, load.string_bytes)?;
    if verbose() {
        printf(MSG_COUNT, &[load.symbol_count << 4]);
    }
    read_at(load, load.symbol_offset, load.symbols, load.symbol_count << 4)?;
    Ok(())
}

/// How far the thing a record's symbol names moved, for a record with the external bit set.
fn external_move(load: &mut Load, word: u32) -> Flow<u32> {
    if load.symbols == 0 {
        printf(MSG_STRIPPED, &[]);
        return fail(load, ERR_UNDEFINED);
    }
    let symbol = load.symbols.wrapping_add((word >> 8) << 4);
    let value = r32(symbol + SY_VALUE);
    let class = r32(symbol + SY_CLASS_WORD) << 6 >> 27;
    let moved = |kind| value.wrapping_add(section_move(load, kind));
    match class {
        SC_NIL => Ok(0),
        SC_TEXT => Ok(moved(KIND_TEXT)),
        SC_DATA => Ok(moved(KIND_DATA)),
        SC_BSS => Ok(moved(KIND_BSS)),
        SC_RDATA => Ok(moved(KIND_RDATA)),
        SC_ABS => Ok(value),
        SC_UNDEFINED => {
            printf(MSG_UNDEFINED, &[r32(symbol + SY_NAME).wrapping_add(load.strings)]);
            fail(load, ERR_UNDEFINED)
        }
        SC_SDATA | SC_SBSS => {
            printf(MSG_SDATA_SBSS, &[]);
            fail(load, ERR_CLASS)
        }
        _ => {
            printf(MSG_STORAGE_CLASS, &[]);
            print_storage_class(class);
            printf(MSG_SPACE_NL, &[]);
            fail(load, ERR_CLASS)
        }
    }
}

/// How far the section a record names moved, for a record with the external bit clear.
fn internal_move(load: &mut Load, word: u32) -> Flow<u32> {
    match word >> 8 {
        1 => Ok(section_move(load, KIND_TEXT)),
        2 => Ok(section_move(load, KIND_RDATA)),
        3 => Ok(section_move(load, KIND_DATA)),
        6 => Ok(section_move(load, KIND_BSS)),
        7 => fail(load, ERR_INIT_SECTION),
        4 | 5 | 8 | 9 => fail(load, ERR_GP_SECTION),
        _ => Ok(0),
    }
}

/// Apply one relocation record to the field at `address`. `end` is where this section's records stop;
/// a high-half record reads the record after it.
fn apply_record(load: &mut Load, address: u32, record: u32, end: u32) -> Flow {
    let word = r32(record + 4);
    let adjust = if word & 1 != 0 { external_move(load, word)? } else { internal_move(load, word)? };
    if adjust == 0 {
        return Ok(());
    }
    match word << 26 >> 27 {
        R_REFHALF => w16(address, r16(address).wrapping_add(adjust)),
        R_REFWORD => w32(address, r32(address).wrapping_add(adjust)),
        R_JMPADDR => {
            let instruction = r32(address);
            let mut target = (instruction & JUMP_FIELD) << 2;
            if word & 1 == 0 {
                target |= r32(record).wrapping_sub(adjust) & REGION_MASK;
            }
            target = target.wrapping_add(adjust);
            if r32(record).wrapping_add(4) & REGION_MASK != target & REGION_MASK || target & 3 != 0 {
                return fail(load, ERR_JUMP_OVERFLOW);
            }
            w32(address, ((target & JUMP_TARGET_MASK) >> 2) | (instruction & OPCODE_MASK));
        }
        R_REFHI => {
            if record >= end || r32(record + 0xc) << 26 >> 27 != R_REFLO {
                return fail(load, ERR_HI_LO_SPLIT);
            }
            let high = r32(record);
            let low = r16(r32(record + 8) + 2) as u16 as i16 as i32;
            let sum = (r16(high + 2) << 16).wrapping_add(low as u32).wrapping_add(adjust);
            let upper = (sum as i32 >> 16).wrapping_add(i32::from(sum & 0x8000 != 0));
            w16(high + 2, upper as u32);
        }
        R_REFLO => {
            let at = r32(record);
            w16(at + 2, r16(at + 2).wrapping_add(adjust));
        }
        R_GPREL | R_LITERAL => return fail(load, ERR_GP_RELOC),
        _ => {}
    }
    Ok(())
}

/// Make each record's address the address it now has, then apply every record, then flush the
/// instruction cache.
fn relocate_all(load: &mut Load) -> Flow {
    let count = r16(load.header + H_NSECTIONS);
    let mut cursor = load.relocs;
    let mut section = load.sections;
    for i in 0..count {
        let start = cursor;
        let moved = r32(section + S_VADDR).wrapping_sub(r32(load.bases + (i << 2)));
        if moved != 0 {
            while cursor < (r16(section + S_RELOCS) << 3).wrapping_add(start) {
                w32(cursor, r32(cursor).wrapping_sub(moved));
                cursor += RELOC_BYTES;
            }
        }
        cursor = start;
        while cursor < (r16(section + S_RELOCS) << 3).wrapping_add(start) {
            let end = (r16(section + S_RELOCS) << 3).wrapping_add(start);
            apply_record(load, r32(cursor), cursor, end)?;
            cursor += RELOC_BYTES;
        }
        section += S_SIZE_BYTES;
    }
    flush_all();
    Ok(())
}

/// Load the relocatable object open as `fd`, whose header block the caller built: text goes at
/// `text`, the data kinds from `data`. The relocated entry address, or 0 with the code in `*error`.
pub fn load_relocatable(fd: u32, text: u32, data: u32, header: u32, error: u32) -> u32 {
    let mut load = Load {
        fd,
        error: 0,
        text,
        data,
        header,
        sections: r32(header + H_SECTIONS),
        bases: 0,
        relocs: 0,
        symbols: 0,
        strings: 0,
        string_bytes: 0,
        string_offset: 0,
        symbol_count: 0,
        symbol_offset: 0,
    };
    let done = read_tables(&mut load).and_then(|()| relocate_all(&mut load));
    if done.is_err() {
        w32(error, load.error);
        release(&load);
        return 0;
    }
    release(&load);
    w32(error, 0);
    let aout = header + H_AOUT;
    text.wrapping_add(r32(aout + A_ENTRY)).wrapping_sub(r32(aout + A_TEXT_START))
}

/// Host tests: forget what earlier loads left.
#[cfg(test)]
pub fn reset_for_test() {
    *SECTION_INDEX.get() = [0; 4];
    *OPPOSITE_ENDIAN.get() = 0;
}
