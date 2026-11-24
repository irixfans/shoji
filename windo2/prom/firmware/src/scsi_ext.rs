//! What the SCSI modules ask of the rest of the firmware: the library, the Adaptec driver, the
//! volume header check and the two completion routines. Memory is addressed by 32-bit address so
//! the routines run on the target and over the ARCS tests' RAM model in host tests.

pub use crate::config_tree_core::ext::{
    free, free_dma, malloc, malloc_aligned_dma, memmove, memset_zero, printf0, printf1, printf4, r16, r32, r8,
    sprintf3, static_addr, w16, w32, w8,
};

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(all(test, not(target_arch = "mips")))]
pub use sim::*;

#[cfg(target_arch = "mips")]
mod target {
    /// Whether the `DEBUG` variable asks for the transfer trace.
    pub fn debug_enabled() -> bool {
        *crate::env_core::ENV_DEBUG.get() != 0
    }

    pub fn state_addr() -> u32 {
        crate::disk_dksc::STATE.as_ptr() as usize as u32
    }
    pub fn arp_cache_addr() -> u32 {
        crate::disk_dksc::ARP_CACHE.as_ptr() as usize as u32
    }
    pub fn scratch() -> u32 {
        #[unsafe(link_section = ".bss.late")]
        static SCRATCH: crate::rt::Global<[u32; crate::scsi_command_layer_regs::SCRATCH_SIZE as usize / 4]> =
            crate::rt::Global::new([0; crate::scsi_command_layer_regs::SCRATCH_SIZE as usize / 4]);
        SCRATCH.as_ptr() as usize as u32
    }

    /// `count * size` zeroed bytes.
    pub fn calloc(count: u32, size: u32) -> u32 {
        crate::malloc_heap::calloc(count, size) as u32
    }

    pub fn delay_ms(ms: u32) {
        crate::hw_primitives::delay_ms(ms)
    }

    /// `sprintf(dst, fmt, a, b, c, d)`.
    pub fn sprintf4(dst: u32, fmt: &'static [u8], a: u32, b: u32, c: u32, d: u32) {
        unsafe { crate::libc_stdio::sprintf(dst as *mut u8, fmt.as_ptr(), a, b, c, d) };
    }

    /// Print the format at `fmt` with up to two arguments through the buffered console printf; stock
    /// reaches it through a logging wrapper whose level 6 does nothing else.
    pub fn print_buffered(fmt: u32, a: u32, b: u32) {
        let args = [a, b];
        crate::libc_stdio::printf_console_buffered(fmt as *const u8, args.as_ptr());
    }

    // The Adaptec driver. Stock passes the sub-channel (and a leftover second argument).
    pub fn doscsi(sub: u32) {
        crate::scsi_adaptec::doscsi(sub, 0, 0, 0);
    }
    pub fn alloc_subchannel(controller: u32, target: u32, lun: u32) -> u32 {
        crate::scsi_adaptec::allocsubchannel(controller, target, lun, 0)
    }
    pub fn free_subchannel(sub: u32) {
        crate::scsi_adaptec::freesubchannel(sub, sub, 0, 0);
    }
    pub fn adaptec_019914(sub: u32, flag: u32) {
        crate::scsi_adaptec::scsi_adaptec_fn_019914(sub, flag, 0, 0);
    }

    pub fn volume_header_valid(buffer: u32) -> u32 {
        crate::fs_dvh::volume_header_valid(buffer)
    }

    /// The words the Adaptec driver calls when a command finishes.
    pub fn completion_addr() -> u32 {
        crate::scsi_command_layer::scsi_command_layer_fn_028774 as *const () as usize as u32
    }
    pub fn request_sense_addr() -> u32 {
        crate::scsi_command_layer::reqsense as *const () as usize as u32
    }
}

#[cfg(all(test, not(target_arch = "mips")))]
mod sim {
    use super::*;
    use crate::config_tree_core::ext::{get_cstr, put_cstr, with};
    use crate::scsi_command_layer_regs::*;
    use std::cell::Cell;

    type Lower = fn(&str, &[u32]) -> u32;
    thread_local!(static LOWER: Cell<Option<Lower>> = const { Cell::new(None) });
    // The environment's DEBUG word is shared by every test of the crate, so this model has its own.
    thread_local!(static DEBUG: Cell<bool> = const { Cell::new(false) });

    pub fn set_debug(on: bool) {
        DEBUG.with(|d| d.set(on));
    }
    pub fn debug_enabled() -> bool {
        DEBUG.with(|d| d.get())
    }

    /// Answer the Adaptec driver's entries and the volume header check with `f`.
    pub fn set_lower(f: Lower) {
        LOWER.with(|l| l.set(Some(f)));
    }

    fn lower(name: &str, args: &[u32]) -> u32 {
        LOWER.with(|l| l.get()).expect("no lower interface")(name, args)
    }

    fn log(line: String) {
        with(|w| w.log.push(line));
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// `%s`, `%d` and `%x`, the conversions the SCSI messages use.
    fn format_text(fmt: &[u8], args: &[u32]) -> Vec<u8> {
        let (mut out, mut args, mut i) = (Vec::new(), args.iter(), 0);
        while fmt[i] != 0 {
            if fmt[i] == b'%' {
                let v = *args.next().unwrap();
                match fmt[i + 1] {
                    b'd' => out.extend((v as i32).to_string().bytes()),
                    b'x' => out.extend(format!("{v:x}").bytes()),
                    _ => out.extend(get_cstr(v)),
                }
                i += 2;
            } else {
                out.push(fmt[i]);
                i += 1;
            }
        }
        out
    }

    pub fn state_addr() -> u32 {
        SIM_DISK_STATE
    }
    pub fn arp_cache_addr() -> u32 {
        SIM_ARP_CACHE
    }
    pub fn scratch() -> u32 {
        SIM_SCRATCH
    }

    pub fn calloc(count: u32, size: u32) -> u32 {
        let n = count.wrapping_mul(size);
        let a = malloc(n);
        if a != 0 {
            memset_zero(a, n);
        }
        a
    }

    pub fn delay_ms(ms: u32) {
        log(format!("delay_ms {ms:#x}"));
    }

    pub fn sprintf4(dst: u32, fmt: &'static [u8], a: u32, b: u32, c: u32, d: u32) {
        let n = fmt.iter().filter(|c| **c == b'%').count();
        let out = format_text(fmt, &[a, b, c, d][..n]);
        put_cstr(Some(dst), &out);
        log(format!("sprintf {}", hex(&out)));
    }

    pub fn print_buffered(fmt: u32, a: u32, b: u32) {
        let text = get_cstr(fmt);
        let mut text0 = text.clone();
        text0.push(0);
        let n = text.iter().filter(|c| **c == b'%').count();
        log(format!("printf {}", hex(&format_text(&text0, &[a, b][..n]))));
    }

    pub fn doscsi(sub: u32) {
        lower("doscsi", &[sub]);
    }
    pub fn alloc_subchannel(controller: u32, target: u32, lun: u32) -> u32 {
        lower("alloc_subchannel", &[controller, target, lun])
    }
    pub fn free_subchannel(sub: u32) {
        lower("free_subchannel", &[sub]);
    }
    pub fn adaptec_019914(sub: u32, flag: u32) {
        lower("adaptec_019914", &[sub, flag]);
    }
    pub fn volume_header_valid(buffer: u32) -> u32 {
        lower("volume_header_valid", &[buffer])
    }

    /// The model gives the two completion routines the addresses stock has, so words stored in a
    /// sub-channel compare with the recording.
    pub fn completion_addr() -> u32 {
        SIM_COMPLETION
    }
    pub fn request_sense_addr() -> u32 {
        SIM_REQUEST_SENSE_DONE
    }

    /// What the Adaptec driver does when a command finishes: call the sub-channel's routine.
    pub fn call_completion(routine: u32, sub: u32) {
        match routine {
            SIM_COMPLETION => {
                crate::scsi_command_layer::scsi_command_layer_fn_028774(sub);
            }
            SIM_REQUEST_SENSE_DONE => {
                crate::scsi_command_layer::reqsense(sub);
            }
            _ => panic!("completion routine {routine:#x} is not one of the SCSI layer's"),
        }
    }
}
