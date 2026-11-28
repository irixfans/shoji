//! Layouts and masks of the 32-bit ELF loader: the file header and the tables it reads, the
//! relocation table and the address masks.

// The file header, from the start of the 52 bytes the loader keeps.
pub const EH_TYPE: u32 = 0x10;
pub const EH_ENTRY: u32 = 0x18;
pub const EH_PHOFF: u32 = 0x1c;
pub const EH_SHOFF: u32 = 0x20;
pub const EH_PHENTSIZE: u32 = 0x2a;
pub const EH_PHNUM: u32 = 0x2c;
pub const EH_SHENTSIZE: u32 = 0x2e;
pub const EH_SHNUM: u32 = 0x30;
/// The bytes `loadbin` reads before choosing a loader, and the bytes still to read.
pub const EH_IDENT_READ: u32 = 5;
pub const EH_REST: u32 = 0x2f;
pub const EH_SIZE: u32 = 0x34;

pub const ET_REL: u32 = 1;
pub const ET_EXEC: u32 = 2;

// A program header, 32 bytes.
pub const PH_SIZE: u32 = 0x20;
pub const PH_TYPE: u32 = 0x00;
pub const PH_OFFSET: u32 = 0x04;
pub const PH_VADDR: u32 = 0x08;
pub const PH_FILESZ: u32 = 0x10;
pub const PH_MEMSZ: u32 = 0x14;
pub const PH_FLAGS: u32 = 0x18;
pub const PH_ALIGN: u32 = 0x1c;
pub const PT_LOAD: u32 = 1;

// A section header, 40 bytes.
pub const SH_SIZE: u32 = 0x28;
pub const SH_TYPE: u32 = 0x04;
pub const SH_FLAGS: u32 = 0x08;
pub const SH_OFFSET: u32 = 0x10;
pub const SH_BYTES: u32 = 0x14;
pub const SH_LINK: u32 = 0x18;
pub const SH_INFO: u32 = 0x1c;
pub const SH_ALIGN: u32 = 0x20;
pub const SH_ENTSIZE: u32 = 0x24;
pub const SHT_PROGBITS: u32 = 1;
pub const SHT_RELA: u32 = 4;
pub const SHT_NOBITS: u32 = 8;
pub const SHT_REL: u32 = 9;
pub const SHF_ALLOC: u32 = 2;
pub const SHF_EXEC: u32 = 4;
/// A section flag bit that makes every symbol of the section unusable in a relocation.
pub const SHF_UNSUPPORTED: u32 = 0x2000_0000;

// A symbol, 16 bytes.
pub const SYM_SIZE: u32 = 0x10;
pub const SYM_NAME: u32 = 0x00;
pub const SYM_VALUE: u32 = 0x04;
pub const SYM_INFO: u32 = 0x0c;
pub const SYM_SHNDX: u32 = 0x0e;
pub const STT_OBJECT: u32 = 1;
pub const STT_FUNC: u32 = 2;
/// Section indexes of symbols that stand for common storage.
pub const SHN_COMMON: u32 = 0xfff2;
pub const SHN_MIPS_SCOMMON: u32 = 0xff03;

// A relocation, 8 bytes with an addend 12.
pub const REL_SIZE: u32 = 8;
pub const RELA_SIZE: u32 = 12;
pub const R_OFFSET: u32 = 0;
pub const R_INFO: u32 = 4;
pub const R_ADDEND: u32 = 8;
/// MIPS relocation type that pairs with the high half, and how many types the table has.
pub const R_MIPS_LO16: u32 = 6;
pub const RELOC_TYPES: u32 = 0x26;

/// The loader's own table of where each section went: 16 bytes a section, the address's high
/// word at +8 and low word at +12.
pub const LT_SIZE: u32 = 0x10;
pub const LT_HIGH: u32 = 0x08;
pub const LT_LOW: u32 = 0x0c;

/// Where a memory descriptor keeps its first page and its page count.
pub const MD_BASE_PAGE: u32 = 4;
pub const MD_PAGE_COUNT: u32 = 8;
pub const PAGE_SHIFT: u32 = 12;

// ARCS error codes the loader returns.
pub const EBADF: u32 = 4;
pub const EIO: u32 = 8;
pub const ENOEXEC: u32 = 15;
pub const ENOMEM: u32 = 16;
/// The two codes a failed relocation abandons the section with.
pub const ABORT_UNSUPPORTED: u32 = 7;
pub const ABORT_COMMON: u32 = 8;

// Masks and addresses.
pub const KSEG0: u32 = 0x8000_0000;
pub const PHYS_MASK: u32 = 0x1fff_ffff;
pub const JUMP_REGION: u32 = 0xf000_0000;
pub const OPCODE_MASK: u32 = 0xfc00_0000;
pub const JUMP_TARGET: u32 = 0x03ff_ffff;
pub const HALF_HIGH: u32 = 0xffff_0000;
pub const HALF_ROUND: u32 = 0x8000;
/// What the 64-bit high-half relocations add before taking the carry out.
pub const HIGH_ADJUST: u32 = 0x8000_8000;
/// One row of the relocation table, by type: the bytes the instruction occupies (0, 2, 4 or 8),
/// three bytes nothing reads, then the symbol-value choice and the addend choice.
pub type RelocRow = [u8; 6];
/// The stock table, 0x8105150c.
pub const RELOC_TABLE: [RelocRow; RELOC_TYPES as usize] = [
    [0, 0, 1, 1, 0, 0],
    [2, 0, 0, 0, 0, 1],
    [4, 1, 0, 0, 0, 2],
    [4, 0, 0, 0, 0, 0],
    [4, 0, 0, 0, 0, 3],
    [4, 0, 0, 0, 0, 4],
    [4, 0, 0, 0, 1, 6],
    [4, 0, 1, 0, 0, 7],
    [4, 0, 1, 0, 4, 7],
    [4, 0, 1, 0, 2, 5],
    [4, 0, 0, 0, 0, 9],
    [4, 0, 1, 1, 2, 0],
    [4, 0, 1, 0, 0, 0x0a],
    [0, 0, 0, 0, 0, 9],
    [0, 0, 0, 0, 0, 9],
    [0, 0, 0, 0, 0, 9],
    [4, 0, 0, 0, 0, 9],
    [4, 0, 0, 0, 0, 9],
    [8, 1, 0, 0, 0, 8],
    [4, 0, 1, 0, 5, 0x0b],
    [4, 0, 0, 0, 3, 0x0b],
    [4, 0, 0, 0, 0, 0x0b],
    [4, 0, 1, 1, 5, 0x0b],
    [4, 0, 1, 1, 5, 6],
    [8, 0, 0, 0, 0, 8],
    [4, 0, 0, 0, 0, 9],
    [4, 0, 0, 0, 0, 9],
    [4, 0, 0, 0, 0, 9],
    [4, 0, 0, 0, 0, 0x0b],
    [4, 0, 0, 0, 0, 0x0b],
    [4, 0, 1, 1, 5, 0x0b],
    [4, 0, 1, 1, 5, 6],
    [4, 0, 1, 0, 6, 2],
    [0, 0, 0, 0, 0, 9],
    [0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0],
];

// Host tests: where the model puts what the loader is given, the drivers its files have and a
// marker for a word the loader must write.
pub const SIM_PATH: u32 = 0x81a5_0000;
pub const SIM_HEADER: u32 = 0x81a5_1000;
pub const SIM_ENTRY_OUT: u32 = 0x81a5_1100;
pub const SIM_DESCRIPTOR: u32 = 0x81a5_2000;
pub const SIM_TFTP_DRIVER: u32 = 0x8102_9cd8;
pub const SIM_OTHER_DRIVER: u32 = 0x8102_0000;
pub const SIM_MARKER: u32 = 0xdead_beef;
