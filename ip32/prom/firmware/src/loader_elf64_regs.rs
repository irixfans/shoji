//! Field offsets of the 64-bit ELF structures the loader reads, the address bits it rewrites,
//! and the relocation table.

// ELF header.
pub const EH_TYPE: u32 = 0x10;
pub const EH_ENTRY: u32 = 0x18;
pub const EH_PHOFF: u32 = 0x20;
pub const EH_SHOFF: u32 = 0x28;
pub const EH_PHENTSIZE: u32 = 0x36;
pub const EH_PHNUM: u32 = 0x38;
pub const EH_SHENTSIZE: u32 = 0x3a;
pub const EH_SHNUM: u32 = 0x3c;
/// The header's length; the caller has read its first five bytes.
pub const EHDR_SIZE: u32 = 0x40;
pub const EHDR_READ_AFTER_IDENT: u32 = 5;
pub const ET_REL: u32 = 1;
pub const ET_EXEC: u32 = 2;

// Program header.
pub const PH_TYPE: u32 = 0x00;
pub const PH_OFFSET: u32 = 0x08;
pub const PH_VADDR: u32 = 0x10;
pub const PH_FILESZ: u32 = 0x20;
pub const PH_MEMSZ: u32 = 0x28;
pub const PH_ALIGN: u32 = 0x30;
pub const PH_FLAGS: u32 = 0x04;
pub const PHDR_SIZE: u32 = 0x38;
pub const PT_LOAD: u32 = 1;

// Section header.
pub const SH_TYPE: u32 = 0x04;
pub const SH_FLAGS: u32 = 0x08;
pub const SH_OFFSET: u32 = 0x18;
pub const SH_SIZE: u32 = 0x20;
pub const SH_LINK: u32 = 0x28;
pub const SH_INFO: u32 = 0x2c;
pub const SH_ALIGN: u32 = 0x30;
pub const SH_ENTSIZE: u32 = 0x38;
pub const SHDR_SIZE: u32 = 0x40;
pub const SHT_PROGBITS: u32 = 1;
pub const SHT_RELA: u32 = 4;
pub const SHT_NOBITS: u32 = 8;
pub const SHT_REL: u32 = 9;
/// The section occupies memory when the program runs.
pub const SHF_ALLOC: u32 = 2;
pub const SHF_EXECINSTR: u32 = 4;
/// Section flag the symbol routine treats as a request for an unsupported relocation mode.
pub const SHF_UNSUPPORTED_MODE: u32 = 0x2000_0000;

// Symbol.
pub const SYM_NAME: u32 = 0x00;
pub const SYM_INFO: u32 = 0x04;
pub const SYM_SHNDX: u32 = 0x06;
pub const SYM_VALUE: u32 = 0x08;
pub const SYM_SIZE: u32 = 0x18;
pub const STT_OBJECT: u32 = 1;
pub const STT_FUNC: u32 = 2;
/// Section indices of common symbols: the loader cannot place them.
pub const SHN_MIPS_SCOMMON: u32 = 0xff03;
pub const SHN_COMMON: u32 = 0xfff2;

// Relocation entry: REL is 16 bytes, RELA adds the addend.
pub const R_OFFSET: u32 = 0x00;
pub const R_SYM: u32 = 0x08;
pub const R_SSYM: u32 = 0x0c;
pub const R_TYPE3: u32 = 0x0d;
pub const R_TYPE2: u32 = 0x0e;
pub const R_TYPE: u32 = 0x0f;
pub const R_ADDEND: u32 = 0x10;
pub const REL_SIZE: u32 = 0x10;
pub const RELA_SIZE: u32 = 0x18;
pub const R_MIPS_LO16: u32 = 6;

/// A section's load record: the raw address as a pair of words, at +8, in 16 bytes.
pub const KS_SIZE: u32 = 16;
pub const KS_RAW: u32 = 8;

// Addresses and the bits kept when an address is moved between windows.
pub const PHYS_MASK: u32 = 0x1fff_ffff;
pub const KSEG0: u32 = 0x8000_0000;
pub const KSEG1: u32 = 0xa000_0000;
/// A 64-bit entry address whose top bits are all set in these positions is uncached.
pub const ENTRY_UNCACHED_BITS: u32 = 0x9000_0000;
/// The high word of the address the first relocatable section is placed at: the start of the
/// image's address range.
pub const IMAGE_BASE_HIGH: u32 = 0xa800_0000;
/// How far the window the loader copies the first bytes of a segment from extends.
pub const FIRST_COPY_LIMIT: u32 = 0x40;
/// The jump field of a MIPS instruction word, and the high-address mask of the region check.
pub const JUMP_FIELD: u32 = 0x03ff_ffff;
pub const REGION_MASK: u32 = 0xf000_0000;
pub const LOW_HALF_ROUND: u32 = 0x8000;
pub const LOW_HALF_ROUND_32: u32 = 0x8000_8000;

/// What the loader passes for an argument stock leaves in a register it never set, so the
/// value stock prints is garbage; the host model shows it as `*`.
pub const STALE: u32 = 0x5a5a_5a5a;

// Result codes.
pub const OK: u32 = 0;
pub const EBADF: u32 = 4;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const ENOMEM: u32 = 16;
/// The loader's own code for a file it cannot make sense of.
pub const BAD_IMAGE: u32 = 15;

// `apply_reloc_op` results.
pub const OP_OK: u32 = 0;
pub const OP_UNSUPPORTED: u32 = 1;
pub const OP_OVERFLOW: u32 = 2;
pub const OP_REGION: u32 = 4;

// Memory descriptor fields.
pub const MD_BASE_PAGE: u32 = 4;
pub const MD_PAGE_COUNT: u32 = 8;
pub const PAGE_SHIFT: u32 = 12;

/// One row of the relocation table: the operand size in bytes, three bytes the loader does not
/// read, the symbol mode and the accumulate code.
#[derive(Clone, Copy)]
pub struct RelocRow {
    pub size: u8,
    pub mode: u8,
    pub code: u8,
}

pub const RELOC_TYPES: usize = 0x26;

// 0x81052180: (size, unused x3, mode, code) per relocation type.
const fn row(size: u8, mode: u8, code: u8) -> RelocRow {
    RelocRow { size, mode, code }
}

pub const RELOC_ROWS: [RelocRow; RELOC_TYPES] = [
    row(0, 0, 0),
    row(2, 0, 1),
    row(4, 0, 2),
    row(4, 0, 0),
    row(4, 0, 3),
    row(4, 0, 4),
    row(4, 1, 6),
    row(4, 0, 7),
    row(4, 4, 7),
    row(4, 2, 5),
    row(4, 0, 9),
    row(4, 2, 0),
    row(4, 0, 10),
    row(0, 0, 9),
    row(0, 0, 9),
    row(0, 0, 9),
    row(4, 0, 9),
    row(4, 0, 9),
    row(8, 0, 8),
    row(4, 5, 11),
    row(4, 3, 11),
    row(4, 0, 11),
    row(4, 5, 11),
    row(4, 5, 6),
    row(8, 0, 8),
    row(4, 0, 9),
    row(4, 0, 9),
    row(4, 0, 9),
    row(4, 0, 11),
    row(4, 0, 11),
    row(4, 5, 11),
    row(4, 5, 6),
    row(4, 6, 2),
    row(0, 0, 9),
    row(0, 0, 0),
    row(0, 0, 0),
    row(0, 0, 0),
    row(0, 0, 0),
];
