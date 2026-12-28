// top level, where the crate generator looks for what to bind
extern "C" {
    fn write_back_dcache(address: u32, length: i32);
}

/// Puts jumps to the runtime's exception entry at the four RAM vectors and names it in the two handler words, as SGI's
/// copies of its own stubs would: its code is not in this image.
///
/// # Safety
/// Start-up on an Indy with memory up: it replaces the exception vectors.
#[no_mangle]
pub unsafe extern "C" fn init_trap_vectors() {
    use core::ptr::write_volatile;

    let word = |address: u32| address as *mut u32;
    // SGI's words for its exception records
    for address in [0xa874_0e7c, 0xa874_0e80, 0xa874_0e94] {
        write_volatile(word(address), 0);
    }
    let entry = recomp_rt::exception_entry_address() as u32;
    // the cache error vector runs the handler uncached
    for (vector, target) in [(0x000, entry), (0x080, entry), (0x100, entry | 0x2000_0000), (0x180, entry)] {
        // lui k0; addiu k0; jr k0; nop
        let stub = [0x3c1a_0000 | (target.wrapping_add(0x8000) >> 16), 0x275a_0000 | (target & 0xffff), 0x0340_0008, 0];
        for (n, &instruction) in stub.iter().enumerate() {
            write_volatile(word(0x8000_0000 + vector + 4 * n as u32), instruction);
        }
    }
    write_volatile(word(0x8000_1014), entry);
    write_volatile(word(0x8000_1018), entry);
    // out of the data cache, and no stale instructions
    for line in (0x8000_0000..0x8000_0200).step_by(16) {
        recomp_rt::cache::<0x15>(line);
        recomp_rt::cache::<0x10>(line);
    }
    // or the dirty line is written back later, over the SPB the PROM stores uncached beside these words
    write_back_dcache(0x8000_1014, 0x60);
}
