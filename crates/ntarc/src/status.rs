//! ARC_STATUS codes (ARC specification 1.2, table 4-3).
pub const ESUCCESS: u32 = 0;
pub const E2BIG: u32 = 1;
pub const EAGAIN: u32 = 3;
pub const EBADF: u32 = 4;
pub const EFAULT: u32 = 6;
pub const EINVAL: u32 = 7;
pub const EIO: u32 = 8;
pub const EISDIR: u32 = 9;
pub const EMFILE: u32 = 10;
pub const ENODEV: u32 = 13;
pub const ENOENT: u32 = 14;
pub const ENOEXEC: u32 = 15;
pub const ENOMEM: u32 = 16;
pub const ENOTDIR: u32 = 18;
pub const EROFS: u32 = 21;
