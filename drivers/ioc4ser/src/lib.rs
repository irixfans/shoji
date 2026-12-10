//! `ioc4ser.sys`: the serial port core over the IOC4's UART 1, which becomes COM1. UART 0 stays the HAL's console. The
//! IO9's IOC4 is configuration device 1 of head 0, which NT numbers as bus 0.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::panic::PanicInfo;
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use ioc4::uart;
use ntglue::{say, say_hex, HalGetBusData, HalTranslateBusAddress, MmMapIoSpace, NtStatus, NO_SUCH_DEVICE, UNSUCCESSFUL};
use serialport::{Chip, Mapped};

const NAME: &str = "ioc4ser";
/// UART 1 and the miscellaneous control word are in the first page of BAR0.
const MAP_LEN: u32 = 0x1000;
const PORT: u64 = ioc4::uart(1);

/// In `.data` (a non-zero start), as the image check refuses `.bss`; set by `map` from the chip's clock bit.
static mut CLOCK_HZ: u32 = uart::CLOCK_66;

/// The first IOC4 in bus order, as its PCI bus and memory BAR0 as a bus address.
unsafe fn find_bar() -> Option<(u32, u32)> {
    let mut cfg = [0u32; 64];
    for bus in 0..2 {
        for slot in 0..8 {
            let n = HalGetBusData(4, bus, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[0] as u16 == ioc4::VENDOR && (cfg[0] >> 16) as u16 == ioc4::DEVICE_ID {
                return Some((bus, cfg[4] & !0xf));
            }
        }
    }
    None
}

struct Ioc4;

impl Chip for Ioc4 {
    const NAME: &'static str = NAME;
    const DEVICE_BASE: &'static str = "Serial";
    const BANNER: &'static str = "COM1 is the IOC4's UART 1";
    const SCREEN: bool = true;

    unsafe fn locate() -> Result<serialport::PortNode, NtStatus> {
        let Some((bus, bar)) = find_bar() else {
            say(NAME, "no IOC4");
            return Err(NO_SUCH_DEVICE);
        };
        Ok(serialport::PortNode { interface: serialport::PCI_BUS, bus, start: u64::from(bar) + PORT, len: uart::PORT_LEN, memory: true })
    }
    unsafe fn map() -> Result<*mut u8, NtStatus> {
        let Some((bus, bar)) = find_bar() else {
            say(NAME, "no IOC4");
            return Err(NO_SUCH_DEVICE);
        };
        let mut space = 0u32;
        let mut pa = 0i64;
        if HalTranslateBusAddress(5, bus, bar as i64, &mut space, &mut pa) == 0 {
            say(NAME, "cannot translate the IOC4 BAR");
            return Err(UNSUCCESSFUL);
        }
        // address space 1: the HAL's pointer is already mapped
        let p = if space != 0 { pa as u32 as *mut u8 } else { MmMapIoSpace(pa, MAP_LEN, 0).cast::<u8>() };
        if p.is_null() {
            say(NAME, "cannot map the IOC4");
            return Err(UNSUCCESSFUL);
        }
        say_hex(NAME, "IOC4 at bus address ", Some(bar));
        // 32-bit words at their plain offsets (the byte lane is the UART's). The clock bit and the pin word are chip-wide IOC4
        // state outside the UART's node, so the claim leaves them out.
        let hz = uart::clock_hz(read_volatile(p.add(uart::MISC_CONTROL as usize).cast::<u32>()));
        *addr_of_mut!(CLOCK_HZ) = hz;
        say_hex(NAME, "UART clock Hz ", Some(hz));
        // RS-232, as the PROM leaves it and IRIX sets it
        write_volatile(p.add(uart::transceiver_pin(1) as usize).cast::<u32>(), 0);
        Ok(p)
    }
    fn divisor(baud: u32) -> Option<u16> {
        uart::divisor(unsafe { *addr_of!(CLOCK_HZ) }, baud)
    }
    fn line_control(stop: u8, parity: u8, word: u8) -> Option<u8> {
        uart::line_control(stop, parity, word)
    }
    fn set_baud(io: &mut Mapped, divisor: u16, lcr: u8) {
        uart::set_baud(io, PORT, divisor, lcr)
    }
    fn reset(io: &mut Mapped, mcr: u8) {
        uart::reset(io, PORT, mcr)
    }
    fn set_modem_control(io: &mut Mapped, mcr: u8) {
        uart::set_modem_control(io, PORT, mcr)
    }
    fn modem_status(io: &mut Mapped) -> u8 {
        uart::modem_status(io, PORT)
    }
    fn line_status(io: &mut Mapped) -> u8 {
        uart::line_status(io, PORT)
    }
    fn put(io: &mut Mapped, c: u8) {
        uart::put(io, PORT, c)
    }
    fn get(io: &mut Mapped) -> u8 {
        uart::get(io, PORT)
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, _registry: *mut c_void) -> NtStatus {
    serialport::driver_entry::<Ioc4>(driver)
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
