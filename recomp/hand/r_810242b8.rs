/// # Safety
/// Start-up on an O2 only, interrupts off: it replaces the exception vectors.
#[no_mangle]
pub unsafe extern "C" fn init_trap_vectors() {
    use core::ptr::write_volatile;

    let word = |address: u32| address as *mut u32;
    // the exception record's jump buffer and report words
    for offset in [0x34, 0x38, 0x4c] {
        write_volatile(word(0x8106_1838 + offset), 0);
    }
    let entry = recomp_rt::exception_entry_address() as u32;
    let uncached = entry | 0x2000_0000;
    // SGI's copies of its own stubs cannot be used: its code is not in this image
    for (vector, target) in [(0x000, entry), (0x080, entry), (0x100, uncached), (0x180, entry)] {
        // lui k0; addiu k0; jr k0; nop
        let stub = [0x3c1a_0000 | (target.wrapping_add(0x8000) >> 16), 0x275a_0000 | (target & 0xffff), 0x0340_0008, 0];
        for (n, &instruction) in stub.iter().enumerate() {
            write_volatile(word(0x8000_0000 + vector + 4 * n as u32), instruction);
        }
    }
    for line in (0x8000_0000..0x8000_0200).step_by(32) {
        recomp_rt::cache::<0x15>(line);
        recomp_rt::cache::<0x10>(line);
    }
    // the addresses SGI's data areas give other programs
    write_volatile(word(0x8000_1014), entry);
    write_volatile(word(0x8000_1018), entry);
    write_volatile(word(0x8106_25b0), uncached);
}
