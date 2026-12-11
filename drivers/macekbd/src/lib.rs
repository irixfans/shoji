//! `macekbd.sys`: the port driver core over the O2's MACE PS/2 ports, which take doubleword accesses.
#![no_std]
#![no_builtins]
#![cfg_attr(target_arch = "mips", feature(asm_experimental_arch))]

#[cfg(target_arch = "mips")]
use core::arch::asm;
use core::ffi::c_void;
#[cfg(not(test))]
use core::panic::PanicInfo;
use mmio::Io;
use ps2port::{say, Chip, NtStatus, KeStallExecutionProcessor, SUCCESS, UNSUCCESSFUL};

const NAME: &str = "macekbd";

/// The mapped ports, `ps2port::regs()`: a physical address given to the chip code is an offset into it.
struct Mapped;

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if bytes != 8 {
            return 0;
        }
        let (hi, lo): (u32, u32);
        // the doubleword access is MIPS-only; a host test never reaches the registers
        #[cfg(not(target_arch = "mips"))]
        {
            let _ = pa;
            (hi, lo) = (0, 0);
        }
        #[cfg(target_arch = "mips")]
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "ld {t}, 0({a})",
                "dsra32 {hi}, {t}, 0",
                "sll {lo}, {t}, 0",
                ".set pop",
                a = in(reg) ps2port::regs().add(pa as usize), t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
                options(nostack),
            );
        }
        (u64::from(hi) << 32) | u64::from(lo)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if bytes != 8 {
            return;
        }
        let (hi, lo) = ((v >> 32) as u32, v as u32);
        #[cfg(not(target_arch = "mips"))]
        let _ = (pa, hi, lo);
        #[cfg(target_arch = "mips")]
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "dsll32 {t}, {hi}, 0",
                "dsll32 {u}, {lo}, 0",
                "dsrl32 {u}, {u}, 0",
                "or {t}, {t}, {u}",
                "sd {t}, 0({a})",
                ".set pop",
                a = in(reg) ps2port::regs().add(pa as usize), hi = in(reg) hi, lo = in(reg) lo, t = out(reg) _, u = out(reg) _,
                options(nostack),
            );
        }
    }
    fn sync(&mut self) {}
}

/// Reads the CRIME ID through a short-lived mapping to choose the byte-order rule this image follows.
unsafe fn detect_byte_order() -> bool {
    let crime = ps2port::MmMapIoSpace(crime::BASE as i64, 0x1000, 0);
    if crime.is_null() {
        say(NAME, "cannot map CRIME");
        return false;
    }
    ps2port::set_regs(crime.cast());
    let rule = crime::rule::init_at(&mut Mapped, 0);
    ps2port::set_regs(core::ptr::null_mut());
    ps2port::MmUnmapIoSpace(crime, 0x1000);
    if let Err(id) = rule {
        ps2port::say_hex(NAME, "CRIME ID matches no byte-order rule, high word ", Some((id >> 32) as u32));
        ps2port::say_hex(NAME, "CRIME ID matches no byte-order rule, low word ", Some(id as u32));
    }
    rule.is_ok()
}

struct Mace;

impl Chip for Mace {
    const NAME: &'static str = NAME;
    const SERVICE: &'static str = NAME;
    // the MACE send routine is IRIX's, and the port reads the acknowledge in its poll
    const HOST_COMMANDS: bool = true;

    unsafe fn map() -> NtStatus {
        if !detect_byte_order() {
            return UNSUCCESSFUL;
        }
        ps2port::set_regs(ps2port::MmMapIoSpace(mace::ps2::BASE as i64, 0x1000, 0).cast());
        if ps2port::regs().is_null() {
            say(NAME, "cannot map the MACE PS/2 ports");
            return UNSUCCESSFUL;
        }
        mace::ps2::init(&mut Mapped, 0);
        SUCCESS
    }

    unsafe fn send(port: usize, byte: u8) {
        mace::ps2::send(&mut Mapped, 0, port, byte, |us| unsafe { KeStallExecutionProcessor(us) });
    }

    unsafe fn recv(port: usize) -> ([u8; 8], usize) {
        mace::ps2::recv(&mut Mapped, 0, port)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    ps2port::driver_entry::<Mace>(driver)
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[cfg(test)]
mod tests {
    extern crate std;
    use std::vec::Vec;

    #[test]
    fn the_device_map_names_the_service() {
        let want: Vec<u16> = "\\Registry\\Machine\\System\\CurrentControlSet\\Services\\macekbd".encode_utf16().collect();
        assert_eq!(ps2port::device_map_data::<super::Mace>().units(), want);
    }
}
