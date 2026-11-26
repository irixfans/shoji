//! The system parameter block (SPB) at the bottom of RAM and the 35-entry ARCS firmware vector
//! and 13-entry private vector it names. Loaded programs read them, so the layout is ARCS's:
//! +0 signature, +4 length, +8 version (16 bits), +10 revision (16 bits),
//! +12 restart block, +16 debug block, +20 general-exception handler, +24 TLB-miss
//! handler, +28 firmware vector length, +32 firmware vector, +36 private vector length,
//! +40 private vector, +44 adapter count.

#[cfg(target_arch = "mips")]
use crate::spb_vectors_regs::*;

pub const SIGNATURE: u32 = u32::from_be_bytes(*b"SCRA");
pub const LENGTH: u32 = 0x48;
pub const VERSION: u16 = 1;
pub const REVISION: u16 = 10;
pub const FIRMWARE_VECTOR_ENTRIES: usize = 35;
pub const PRIVATE_VECTOR_ENTRIES: usize = 13;

/// A vector of code addresses; a loaded program calls through it.
#[repr(transparent)]
pub struct Vector<const N: usize>(pub [*const (); N]);

unsafe impl<const N: usize> Sync for Vector<N> {}

#[cfg(target_arch = "mips")]
mod table {
    use super::*;
    use crate::{
        arcs_entry_stubs as stubs, arcs_io as io, arcs_loader as loader, arcs_path_resolve as path,
        config_tree_core as tree,
    };

    /// The private entry that belongs to a later part of the firmware stops the machine
    /// visibly if a program calls it.
    macro_rules! not_rebuilt {
        ($($name:ident),*) => {$(
            extern "C" fn $name() -> ! {
                crate::unreached(stringify!($name))
            }
        )*};
    }
    not_rebuilt!(private_vector_1);

    extern "C" fn flush_all_caches() {
        crate::cpu::flush_all();
    }

    const NONE: *const () = core::ptr::null();

    /// The ARCS firmware vector in ARCS order; entries 8 and 19 are unused.
    pub static FIRMWARE: Vector<FIRMWARE_VECTOR_ENTRIES> = Vector([
        loader::arcs_loader_fn_014858 as *const (),
        loader::arcs_loader_fn_01499c as *const (),
        loader::warning as *const (),
        stubs::arcs_halt_stub as *const (),
        stubs::arcs_powerdown_stub as *const (),
        stubs::arcs_restart_stub as *const (),
        stubs::arcs_reboot_stub as *const (),
        stubs::arcs_enter_interactive_stub as *const (),
        NONE,
        tree::GetPeer as *const (),
        tree::GetChild as *const (),
        tree::GetParent as *const (),
        tree::GetConfigurationData as *const (),
        tree::AddChild as *const (),
        tree::DeleteComponent as *const (),
        path::GetComponent as *const (),
        tree::SaveConfiguration as *const (),
        io::GetSystemId as *const (),
        crate::memory_descriptors::GetMemoryDescriptor as *const (),
        NONE,
        io::GetTime as *const (),
        crate::cpu_clock::GetRelativeTime as *const (),
        io::GetDirectoryEntry as *const (),
        io::Open as *const (),
        io::Close as *const (),
        io::Read as *const (),
        io::GetReadStatus as *const (),
        io::Write as *const (),
        io::Seek as *const (),
        io::Mount as *const (),
        io::GetEnvironmentVariable as *const (),
        io::SetEnvironmentVariable as *const (),
        io::GetFileInformation as *const (),
        io::SetFileInformation as *const (),
        flush_all_caches as *const (),
    ]);

    /// The private vector: device control, loader helpers, device-name registration, signal
    /// handlers, the adapter count, the CPU number, console and CPU-clock queries.
    pub static PRIVATE: Vector<PRIVATE_VECTOR_ENTRIES> = Vector([
        io::device_ioctl as *const (),
        private_vector_1 as *const (),
        loader::arcs_loader_fn_014928 as *const (),
        loader::arcs_loader_fn_014c48 as *const (),
        loader::arcs_loader_fn_014db8 as *const (),
        path::register_device_name as *const (),
        path::unregister_device_name as *const (),
        crate::signals::signal_set_handler as *const (),
        crate::gfx_terminal::private_vector_8 as *const (),
        adapter_count_stub as *const (),
        crate::panic_libsc_misc::current_cpu_number as *const (),
        crate::console_input_ring::private_vector_11_return as *const (),
        crate::cpu_clock::cpu_mhz_private_vector as *const (),
    ]);
}

/// The adapter-count entry of the private vector.
pub extern "C" fn adapter_count_stub() -> u32 {
    3
}

/// One 16-bit store to uncached memory.
#[cfg(target_arch = "mips")]
fn w16(a: u32, v: u16) {
    unsafe { core::ptr::write_volatile(a as *mut u16, crate::be::Be::be(v)) }
}

/// Copy `n` code addresses from `table` to `to`, ascending, one word each.
#[cfg(target_arch = "mips")]
fn copy_vector<const N: usize>(table: &Vector<N>, to: u32) {
    for (i, entry) in table.0.iter().enumerate() {
        crate::hw::w32(to + 4 * i as u32, *entry as u32);
    }
}

/// Fill the fixed words of the SPB: the signature, length, version, revision, no restart or
/// debug block and no adapters.
#[cfg(target_arch = "mips")]
pub fn build_spb() {
    use crate::hw::w32;
    w32(SPB_BASE, SIGNATURE);
    w32(SPB_BASE + 4, LENGTH);
    w16(SPB_BASE + 8, VERSION);
    w16(SPB_BASE + 10, REVISION);
    w32(SPB_BASE + 12, 0);
    w32(SPB_BASE + 16, 0);
    w32(SPB_BASE + 44, 0);
}

/// On a first start: copy both vectors into place, build the SPB and point it at the
/// exception handlers and the two vectors.
#[cfg(target_arch = "mips")]
pub fn copy_arcs_vector_tables() {
    use crate::hw::w32;
    if *crate::start::FIRST_START.get() == 0 {
        return;
    }
    copy_vector(&table::FIRMWARE, FIRMWARE_VECTOR_BASE);
    copy_vector(&table::PRIVATE, PRIVATE_VECTOR_BASE);
    build_spb();
    w32(SPB_BASE + 20, crate::traps::exception_general as *const () as usize as u32);
    w32(SPB_BASE + 24, crate::traps::exception_utlb as *const () as usize as u32);
    w32(SPB_BASE + 28, (4 * FIRMWARE_VECTOR_ENTRIES) as u32);
    w32(SPB_BASE + 32, FIRMWARE_VECTOR_BASE);
    w32(SPB_BASE + 36, (4 * PRIVATE_VECTOR_ENTRIES) as u32);
    w32(SPB_BASE + 40, PRIVATE_VECTOR_BASE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_lengths_are_the_sizes_the_block_advertises() {
        assert_eq!(4 * FIRMWARE_VECTOR_ENTRIES, 0x8c);
        assert_eq!(4 * PRIVATE_VECTOR_ENTRIES, 0x34);
    }

    #[test]
    fn signature_is_the_arcs_one_and_the_adapter_stub_says_three() {
        assert_eq!(SIGNATURE.to_be_bytes(), *b"SCRA");
        assert_eq!(adapter_count_stub(), 3);
    }
}
