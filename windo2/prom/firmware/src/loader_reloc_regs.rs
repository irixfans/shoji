//! Layouts and masks of the relocatable-object loader: the file header and section headers the boot
//! loader passes in, the relocation record, the symbol record and the section-type bits.

// The header block the caller built: file header, then a.out header at 0x14, then a pointer to the
// section headers.
pub const H_NSECTIONS: u32 = 0x02;
pub const H_SYMBOL_POINTER: u32 = 0x08;
pub const H_SYMBOLS: u32 = 0x0c;
pub const H_AOUT: u32 = 0x14;
pub const H_SECTIONS: u32 = 0x4c;
// Fields of the a.out header.
pub const A_ENTRY: u32 = 0x10;
pub const A_TEXT_START: u32 = 0x14;

// A section header, 40 bytes.
pub const S_SIZE_BYTES: u32 = 0x28;
pub const S_VADDR: u32 = 0x0c;
pub const S_SIZE: u32 = 0x10;
pub const S_FILE_POINTER: u32 = 0x14;
pub const S_RELOC_POINTER: u32 = 0x18;
pub const S_RELOCS: u32 = 0x20;
pub const S_FLAGS: u32 = 0x24;

// The symbolic header read from the file, 0x60 bytes, and the four words of it the loader uses.
pub const SYMBOLIC_BYTES: u32 = 0x60;
pub const SYMBOLIC_STRING_BYTES: u32 = 0x40;
pub const SYMBOLIC_STRING_OFFSET: u32 = 0x44;
pub const SYMBOLIC_SYMBOLS: u32 = 0x58;
pub const SYMBOLIC_SYMBOL_OFFSET: u32 = 0x5c;

/// A symbol is 16 bytes in the file; the loader sizes its buffer at 20.
pub const SYMBOL_BYTES: u32 = 0x10;
pub const SYMBOL_ALLOCATION: u32 = 0x14;
pub const SY_NAME: u32 = 0x04;
pub const SY_VALUE: u32 = 0x08;
pub const SY_CLASS_WORD: u32 = 0x0c;

/// A relocation record is two words: the address, then symbol index, type and the external bit.
pub const RELOC_BYTES: u32 = 8;

// Section types (`s_flags`). Bit 29 (relocation count overflow) is cleared before a section is
// classified.
pub const STYP_REG: u32 = 0x0000_0000;
pub const STYP_DSECT: u32 = 0x0000_0001;
pub const STYP_NOLOAD: u32 = 0x0000_0002;
pub const STYP_GROUP: u32 = 0x0000_0004;
pub const STYP_PAD: u32 = 0x0000_0008;
pub const STYP_COPY: u32 = 0x0000_0010;
pub const STYP_TEXT: u32 = 0x0000_0020;
pub const STYP_DATA: u32 = 0x0000_0040;
pub const STYP_BSS: u32 = 0x0000_0080;
pub const STYP_RDATA: u32 = 0x0000_0100;
pub const STYP_SDATA: u32 = 0x0000_0200;
pub const STYP_SBSS: u32 = 0x0000_0400;
pub const STYP_UCODE: u32 = 0x0000_0800;
pub const STYP_LIT8: u32 = 0x0800_0000;
pub const STYP_LIT4: u32 = 0x1000_0000;
pub const S_NRELOC_OVFL: u32 = 0x2000_0000;
pub const STYP_LIB: u32 = 0x4000_0000;
pub const STYP_INIT: u32 = 0x8000_0000;
pub const STYP_MASK: u32 = !S_NRELOC_OVFL;

// Relocation types.
pub const R_REFHALF: u32 = 1;
pub const R_REFWORD: u32 = 2;
pub const R_JMPADDR: u32 = 3;
pub const R_REFHI: u32 = 4;
pub const R_REFLO: u32 = 5;
pub const R_GPREL: u32 = 6;
pub const R_LITERAL: u32 = 7;

// Symbol storage classes the loader resolves.
pub const SC_NIL: u32 = 0;
pub const SC_TEXT: u32 = 1;
pub const SC_DATA: u32 = 2;
pub const SC_BSS: u32 = 3;
pub const SC_ABS: u32 = 5;
pub const SC_UNDEFINED: u32 = 6;
pub const SC_SDATA: u32 = 13;
pub const SC_SBSS: u32 = 14;
pub const SC_RDATA: u32 = 15;

// Error codes the loader reports; the text of each is in the table in the module.
pub const ERR_HI_LO_SPLIT: u32 = 1;
pub const ERR_NO_TEXT: u32 = 2;
pub const ERR_INIT_SECTION: u32 = 3;
pub const ERR_GP_SECTION: u32 = 4;
pub const ERR_SEEK: u32 = 6;
pub const ERR_SECTION: u32 = 8;
pub const ERR_MALLOC: u32 = 9;
pub const ERR_READ: u32 = 10;
pub const ERR_JUMP_OVERFLOW: u32 = 11;
pub const ERR_GP_RELOC: u32 = 15;
pub const ERR_CLASS: u32 = 17;
pub const ERR_UNDEFINED: u32 = 18;

/// A jump instruction's 26-bit target field, the 256 MiB region of an address, the 28-bit byte
/// target and the opcode bits.
pub const JUMP_FIELD: u32 = 0x03ff_ffff;
pub const REGION_MASK: u32 = 0xf000_0000;
pub const JUMP_TARGET_MASK: u32 = 0x0fff_ffff;
pub const OPCODE_MASK: u32 = 0xfc00_0000;

// Host tests: where the model puts the header block, the section headers and the error word, and
// where the sections are placed.
pub const SIM_HEADER: u32 = 0x81a5_1000;
pub const SIM_SECTIONS: u32 = 0x81a5_1100;
pub const SIM_ERROR_OUT: u32 = 0x81a5_1f00;
pub const SIM_TEXT: u32 = 0x81a6_0000;
pub const SIM_DATA: u32 = 0x81a7_0000;
pub const SIM_MARKER: u32 = 0xdead_beef;
