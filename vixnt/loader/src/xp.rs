//! Windows XP SP3's loader block: the extension is 0x40 bytes where Windows 2000's is 0x28 (the kernel tests the size against 0x40).
use crate::boot::Layout;
use crate::heap::put32;

pub const LAYOUT: Layout = Layout { ext_size: 0x40, fill };

/// `LoaderPagesSpanned`, which the kernel rounds up to 4 MB as the size of the boot image mapping. The headless, SMBIOS, driver
/// database and network words stay zero.
fn fill(ext: u32, pages_spanned: u32) {
    put32(ext + 0x28, pages_spanned);
}
