/// Waits out posted writes: doubleword reads of the memory controller and the ISA bridge, values unused.
///
/// # Safety
/// Runs only on an O2: it reads the memory controller and the ISA bridge at fixed addresses.
#[no_mangle]
pub unsafe extern "C" fn drain_write_buffers() {
    use recomp_rt::Window;
    let memory = Window::new(0xb400_0000);
    memory.read64(0x8);
    memory.read64(0x200);
    Window::new(0xbf31_0000).read64(0x8);
}
