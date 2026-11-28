//! Fixed addresses and numbers the command monitor uses.

/// The first stage's entry: `init` calls it with reason 7 and 0.
pub const FIRST_STAGE_ENTRY: u32 = 0xbfc0_0100 + crate::regs::FLASH_SHIFT;
pub const FIRST_STAGE_REASON_INIT: u32 = 7;

/// Console ioctl the prompt loop sends before every prompt (arcs_io's 0x740b flag).
pub const IOCTL_PROMPT_FLAG: u32 = 0x740b;

/// ARCS Open mode for a directory, and the error codes `ls` tells apart.
pub const OPEN_DIRECTORY: u32 = 7;
pub const ERR_NOT_DIRECTORY: u32 = 0x12;
pub const ERR_NO_MEDIA: u32 = 0x14;
/// The only load error the prompt loop spells out: no such file.
pub const ERR_NO_SUCH_FILE: u32 = 0xe;

/// Kernel segments the memory check accepts (cached and uncached windows) and the mask to
/// physical addresses.
pub const KSEG0_BASE: u32 = 0x8000_0000;
pub const KSEG1_BASE: u32 = 0xa000_0000;
pub const KSEG2_BASE: u32 = 0xc000_0000;
pub const PHYSICAL_MASK: u32 = 0x1fff_ffff;
/// Memory descriptor: type word at 0, first page at 4, page count at 8; a page is 4096 bytes,
/// and type 3 is the descriptor type the check reports as 0.
pub const DESC_TYPE: u32 = 0;
pub const DESC_BASE_PAGE: u32 = 4;
pub const DESC_PAGE_COUNT: u32 = 8;
pub const PAGE_SHIFT: u32 = 12;
pub const DESC_TYPE_REPORTED_ZERO: u32 = 3;

/// A directory entry as `GetDirectoryEntry` fills it: name length, attribute byte, name text.
pub const DIRENT_SIZE: usize = 0x28;
pub const DIRENT_NAME: usize = 5;
pub const DIRENT_LAST: usize = 0x24;
pub const DIRENT_BATCH: u32 = 4;
/// Names longer than this stop the listing; `ls` wraps a line before it passes the width.
pub const NAME_MAX: u32 = 0x20;
pub const LINE_WIDTH: u32 = 0x4e;
