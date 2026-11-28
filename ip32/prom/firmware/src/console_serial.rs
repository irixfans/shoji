//! The MACE 16550 serial console driver (SGI's mace_16c550.c): port set-up from the dbaud and rbaud
//! variables, polled transmit, receive into the console input ring, and the driver entry the
//! config tree's serial peripherals are started through.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::console_input_ring::InputRing;
#[cfg(target_arch = "mips")]
use crate::console_input_ring::{RING_OUTPUT_HELD, RING_PASS_CONTROL, RING_RAW};
use crate::rt::Global;

pub const NPORTS: u32 = 2;

// UART registers by index.
const REG_DATA: u32 = 0; // receive and transmit data; divisor low with DLAB
const REG_IER: u32 = 1; // interrupt enable; divisor high with DLAB
const REG_FCR: u32 = 2;
const REG_LCR: u32 = 3;
const REG_MCR: u32 = 4;
const REG_LSR: u32 = 5;
const REG_SCRATCH: u32 = 7;

// Line-status bits.
const LSR_DATA_READY: u8 = 0x01;
const LSR_OVERRUN: u8 = 0x02;
const LSR_PARITY: u8 = 0x04;
const LSR_FRAMING: u8 = 0x08;
const LSR_BREAK: u8 = 0x10;
const LSR_TX_EMPTY: u8 = 0x20;
const LSR_ERRORS: u8 = LSR_OVERRUN | LSR_PARITY | LSR_FRAMING;

/// The divisor latch is open while LCR has this bit.
const LCR_DLAB: u8 = 0x80;
/// 8 data bits, no parity, one stop bit.
const LCR_8N1: u8 = 0x03;
/// Written to the scratch register before the divisor; SGI's value.
const SCRATCH_INIT: u8 = 0x18;
/// DTR and RTS.
const MCR_DTR_RTS: u8 = 0x03;
/// FIFO enable with both FIFOs cleared.
const FCR_ENABLE_CLEAR: u8 = 0x07;
/// The receive-data bit added to a byte `serial_rx_byte` returns, so a received NUL is not "none".
const RX_VALID: u32 = 0x100;

/// The 1.8432 MHz UART clock: divisor = clock / (16 * baud).
const BAUD_CLOCK: i32 = 0x1c2000;
pub const BAUD_TABLE: [i32; 9] = [110, 300, 1200, 2400, 4800, 9600, 19200, 38400, 115200];
const DEFAULT_BAUD: [i32; NPORTS as usize] = [9600, 1200];

// Status codes the driver returns in the request.
const STATUS_OK: u32 = 0;
const STATUS_NO_DATA: u32 = 3;
const STATUS_BUSY: u32 = 7;
const STATUS_BAD_UNIT: u32 = 20;

// `IoRequest::flags` bits.
const FLAG_NONBLOCKING: u32 = 0x4;
/// The descriptor is open: `idle_poll` calls the driver's receive poll.
const FLAG_OPEN: u32 = 0x8;
const FLAG_WRITE_PROTECT: u32 = 0x1000;

// Driver operations, in the request's first word.
const OP_INIT: u32 = 0;
const OP_OPEN: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_READ: u32 = 3;
const OP_WRITE: u32 = 4;
const OP_READ_STATUS: u32 = 6;
const OP_POLL: u32 = 7;
const OP_IOCTL: u32 = 0x10;

// Ioctl codes the driver handles.
const IOCTL_PASS_CONTROL: u32 = 0x7401;
const IOCTL_FLUSH_INPUT: u32 = 0x7402;
const IOCTL_APPLY_SPEED: u32 = 0x7404;
const IOCTL_RAW_INPUT: u32 = 0x7405;
const IOCTL_WAIT_OUTPUT: u32 = 0x740d;

// 0x8104a4c0 .. 0x8104a5f4: variable names, assertion texts and messages
const CONSOLE_VAR: &[u8] = b"console\0";
const SWAPPED_CONSOLE: &[u8] = b"d2\0";
const DBAUD: &[u8] = b"dbaud\0";
const RBAUD: &[u8] = b"rbaud\0";
const DEFAULT_RBAUD: &[u8] = b"19200\0";
const ILLEGAL_BAUD: &[u8] = b"\nIllegal %s value: %s\n\0";
const BAUD_CHANGED: &[u8] = b"\n\n<%d-8N>\n\0";
const FRAMING_ERROR: &[u8] = b"\nn16c550 framing error\n\0";
const PARITY_ERROR: &[u8] = b"\nn16c550 parity error\n\0";
const OVERRUN_ERROR: &[u8] = b"\nn16c550 overrun error\n\0";
const UNIT_RANGE: &[u8] = b"unit>=0 && unit<NPORTS\0";
const UNIMPLEMENTED: &[u8] = b"UNIMPLEMENTED\0";
const SOURCE_FILE: &[u8] = b"mace_16c550.c\0";
const CONTROLLER_ASSERT: &[u8] = b"n16c550Ctlr\0";
const PERIPHERAL_ASSERT: &[u8] = b"n16c550Per\0";
const CONTROLLER_ID: &[u8] = b"MACE-16550\0";

/// The driver request SGI's device layer builds: the fields this driver reads and writes.
#[repr(C)]
pub struct IoRequest {
    pub op: u32,
    _reserved0: [u32; 2],
    /// The caller's buffer address, or the ioctl code.
    pub buffer: u32,
    /// The byte count, or the ioctl argument.
    pub count: i32,
    _reserved1: [u32; 3],
    pub status: u32,
    pub unit: i32,
    _reserved2: u32,
    pub flags: u32,
}

impl IoRequest {
    /// The request at `at` as this CPU holds it: the device layer keeps the request in big-endian words.
    /// Identity on a big-endian CPU.
    pub unsafe fn load(at: *const IoRequest) -> IoRequest {
        let mut r = unsafe { core::ptr::read(at) };
        if crate::be::LE_MIPS {
            r.op = r.op.swap_bytes();
            r.buffer = r.buffer.swap_bytes();
            r.count = r.count.swap_bytes();
            r.status = r.status.swap_bytes();
            r.unit = r.unit.swap_bytes();
            r.flags = r.flags.swap_bytes();
        }
        r
    }

    /// Put the six fields back in the device layer's order.
    pub unsafe fn store(&self, at: *mut IoRequest) {
        if crate::be::LE_MIPS {
            for (field, v) in [(0x00u32, self.op), (0x0c, self.buffer), (0x10, self.count as u32), (0x20, self.status),
                (0x24, self.unit as u32), (0x2c, self.flags)] {
                unsafe { ((at as usize + field as usize) as *mut u32).write(v.swap_bytes()) };
            }
        } else {
            unsafe { core::ptr::write(at, core::ptr::read(self)) };
        }
    }
}

/// Run `f` on the request at `req`, in this CPU's order, and put it back afterwards.
pub fn with_request<R>(req: *mut IoRequest, f: impl FnOnce(*mut IoRequest) -> R) -> R {
    if !crate::be::LE_MIPS {
        return f(req);
    }
    let mut local = unsafe { IoRequest::load(req) };
    let result = f(&mut local);
    unsafe { local.store(req) };
    result
}

/// The two ports' input rings.
pub static RINGS: Global<[InputRing; NPORTS as usize]> = Global::new([InputRing::new(), InputRing::new()]);
/// Ports in use: 0 until `serial_driver_init` first runs, then 2.
static PORT_COUNT: Global<u32> = Global::new(0);
/// Each port's baud rate.
static BAUD: Global<[i32; NPORTS as usize]> = Global::new([0; NPORTS as usize]);
/// The argument of the last driver init call; a repeat with the same one does nothing.
static LAST_INIT_ARG: Global<i32> = Global::new(0);

/// The 16550 divisor for `baud`. Traps (as SGI's divide does) when `baud * 16` is 0.
pub fn baud_divisor(baud: i32) -> i32 {
    match BAUD_CLOCK.checked_div(baud.wrapping_shl(4)) {
        Some(d) => d,
        None => divide_by_zero(),
    }
}

fn divide_by_zero() -> ! {
    #[cfg(target_arch = "mips")]
    unsafe {
        core::arch::asm!("break 7, 0", options(noreturn))
    }
    #[cfg(not(target_arch = "mips"))]
    panic!("divide by zero");
}

/// The first table entry above `baud`, wrapping to the lowest. The lowest entry is never compared.
pub fn baud_next_higher(baud: i32) -> i32 {
    for &entry in &BAUD_TABLE[1..] {
        if baud < entry {
            return entry;
        }
    }
    BAUD_TABLE[0]
}

pub fn baud_in_table(baud: i32) -> bool {
    BAUD_TABLE.contains(&baud)
}

/// `s` itself when it names a table baud rate, else null.
#[cfg(target_arch = "mips")]
pub fn baud_validate(s: *const u8) -> *const u8 {
    if s.is_null() {
        return s;
    }
    let value = crate::libc_strtol::atoi_hex_or_dec(s) as i32;
    if baud_in_table(value) { s } else { core::ptr::null() }
}

#[cfg(target_arch = "mips")]
fn uart_reg(unit: u32, index: u32) -> u32 {
    crate::console_serial_regs::UART_BASE[unit as usize] + index * crate::console_serial_regs::UART_REG_STRIDE
}

#[cfg(target_arch = "mips")]
fn uart_read(unit: u32, index: u32) -> u8 {
    crate::hw::r8(uart_reg(unit, index))
}

#[cfg(target_arch = "mips")]
fn uart_write(unit: u32, index: u32, v: u8) {
    crate::hw::w8(uart_reg(unit, index), v)
}

#[cfg(target_arch = "mips")]
fn assert_unit(unit: u32, line: u32) {
    if unit >= NPORTS {
        crate::assert_panic::assert_fail(UNIT_RANGE.as_ptr(), SOURCE_FILE.as_ptr(), line);
    }
}

#[cfg(target_arch = "mips")]
fn ring(unit: u32) -> &'static mut InputRing {
    &mut RINGS.get()[unit as usize]
}

/// Pick the baud variable for `unit` (dbaud for port 0 and rbaud for port 1, swapped when console
/// is d2), check it, and store the rate; falls back to 9600 or 1200 and complains when it is bad.
#[cfg(target_arch = "mips")]
pub fn serial_configure_port(unit: u32) {
    use crate::env_core::getenv;
    let console = getenv(CONSOLE_VAR.as_ptr());
    assert_unit(unit, 364);
    if unit >= NPORTS {
        return;
    }
    let swapped = !console.is_null() && crate::libc_string_mem::strcmp(console, SWAPPED_CONSOLE.as_ptr()) == 0;
    let setting = if (unit == 0) != swapped {
        getenv(DBAUD.as_ptr())
    } else {
        let s = getenv(RBAUD.as_ptr());
        if s.is_null() { DEFAULT_RBAUD.as_ptr() } else { s }
    };
    let valid = baud_validate(setting);
    let baud = &mut BAUD.get()[unit as usize];
    if !valid.is_null() {
        let end = crate::libc_strtol::strtoul_base(valid, baud as *mut i32 as *mut u32);
        let mut cell = *baud as u32;
        crate::be::be_cell(&mut cell);
        *baud = cell as i32;
        if unsafe { *end } == 0 && baud_divisor(*baud) > 0 {
            return;
        }
    }
    *baud = DEFAULT_BAUD[unit as usize];
    if !(*crate::env_core::ENV_TABLE_PTR.get()).is_null() {
        let name = if unit == 0 { DBAUD } else { RBAUD };
        unsafe { crate::libc_stdio::printf_console(ILLEGAL_BAUD.as_ptr(), name.as_ptr(), valid) };
    }
}

/// Program the 16550 of `unit` for its baud rate, 8N1, FIFOs on and interrupts off, and empty its ring.
#[cfg(target_arch = "mips")]
pub fn serial_hw_init(unit: u32) {
    assert_unit(unit, 412);
    if unit >= NPORTS {
        return;
    }
    // Two word stores clear the ISA ring's first doubleword.
    crate::hw::w32(crate::regs::MACE_ISA_RING_BASE + 4, 0);
    crate::hw::w32(crate::regs::MACE_ISA_RING_BASE, 0);
    let baud = BAUD.get()[unit as usize];
    uart_write(unit, REG_LCR, LCR_DLAB);
    uart_write(unit, REG_SCRATCH, SCRATCH_INIT);
    uart_write(unit, REG_DATA, baud_divisor(baud) as u8);
    uart_write(unit, REG_IER, (baud_divisor(baud) >> 8) as u8);
    uart_write(unit, REG_LCR, LCR_8N1);
    uart_write(unit, REG_IER, 0);
    uart_write(unit, REG_MCR, MCR_DTR_RTS);
    uart_write(unit, REG_FCR, FCR_ENABLE_CLEAR);
    ring(unit).reset();
}

/// The next received byte as `0x100 | byte`, or 0 for none or an error. A break steps the baud
/// rate up and says so; framing, parity and overrun errors are reported under VERBOSE.
#[cfg(target_arch = "mips")]
pub fn serial_rx_byte(unit: u32) -> u32 {
    let lsr = uart_read(unit, REG_LSR);
    if lsr & LSR_BREAK != 0 {
        let baud = &mut BAUD.get()[unit as usize];
        *baud = baud_next_higher(*baud);
        let rate = *baud;
        serial_hw_init(unit);
        let mut line = [0u8; 24];
        unsafe { crate::libc_stdio::sprintf(line.as_mut_ptr(), BAUD_CHANGED.as_ptr(), rate) };
        crate::console_raw_output::puts_raw_console(line.as_ptr());
    }
    if lsr & LSR_ERRORS == 0 {
        if lsr & LSR_DATA_READY == 0 {
            return 0;
        }
        return u32::from(uart_read(unit, REG_DATA)) | RX_VALID;
    }
    if *crate::env_core::ENV_VERBOSE.get() != 0 {
        if lsr & LSR_FRAMING != 0 {
            crate::console_raw_output::puts_raw_console(FRAMING_ERROR.as_ptr());
        }
        if lsr & LSR_PARITY != 0 {
            crate::console_raw_output::puts_raw_console(PARITY_ERROR.as_ptr());
        }
        if lsr & LSR_OVERRUN != 0 {
            crate::console_raw_output::puts_raw_console(OVERRUN_ERROR.as_ptr());
        }
    }
    0
}

/// Send `byte`: wait out an XOFF and for the transmitter, idling the poll hooks while waiting.
#[cfg(target_arch = "mips")]
pub fn serial_tx_byte(byte: u8, unit: u32) {
    let ring = ring(unit);
    while ring.flags & RING_OUTPUT_HELD != 0 {
        crate::arcs_io::idle_poll();
    }
    while uart_read(unit, REG_LSR) & LSR_TX_EMPTY == 0 {
        crate::arcs_io::idle_poll();
    }
    uart_write(unit, REG_DATA, byte);
}

/// Send `byte` on port 0 without the poll hook; initialises the ports first if they never were.
#[cfg(target_arch = "mips")]
pub fn serial_tx_raw(byte: u8) {
    if *PORT_COUNT.get() == 0 {
        serial_driver_init(core::ptr::null_mut());
    }
    while uart_read(0, REG_LSR) & LSR_TX_EMPTY == 0 {}
    uart_write(0, REG_DATA, byte);
}

/// Open: mark the descriptor open and set up the port.
#[cfg(target_arch = "mips")]
pub fn serial_open(req: &mut IoRequest) -> u32 {
    let unit = req.unit;
    if unit < 0 || unit as u32 >= *PORT_COUNT.get() {
        req.status = STATUS_BAD_UNIT;
        return STATUS_BAD_UNIT;
    }
    if req.flags & FLAG_WRITE_PROTECT != 0 {
        req.status = STATUS_BUSY;
        return STATUS_BUSY;
    }
    req.flags |= FLAG_OPEN;
    serial_configure_port(unit as u32);
    serial_hw_init(unit as u32);
    STATUS_OK
}

/// Move everything the UART has into the ring.
#[cfg(target_arch = "mips")]
pub fn serial_poll_receive(req: &mut IoRequest) {
    let unit = req.unit as u32;
    let ring = ring(unit);
    let mut got = serial_rx_byte(unit);
    while got & 0xff != 0 {
        crate::console_input_ring::console_rx_handler(ring, got as u8);
        got = serial_rx_byte(req.unit as u32);
    }
    req.status = STATUS_OK;
}

/// The ioctls the console uses to flag, flush and re-speed the port.
#[cfg(target_arch = "mips")]
pub fn serial_ioctl(req: &mut IoRequest) -> u32 {
    let ring = ring(req.unit as u32);
    let mut result = STATUS_OK;
    let set = |on: bool, bit: u32, ring: &mut InputRing| {
        if on {
            ring.flags |= bit;
        } else {
            ring.flags &= !bit;
        }
    };
    match req.buffer {
        IOCTL_PASS_CONTROL => set(req.count != 0, RING_PASS_CONTROL, ring),
        IOCTL_FLUSH_INPUT => ring.reset(),
        IOCTL_APPLY_SPEED => result = serial_open(req),
        IOCTL_RAW_INPUT => set(req.count != 0, RING_RAW, ring),
        IOCTL_WAIT_OUTPUT => {
            while ring.flags & RING_OUTPUT_HELD != 0 {
                crate::arcs_io::idle_poll();
            }
        }
        _ => crate::assert_panic::assert_fail(UNIMPLEMENTED.as_ptr(), SOURCE_FILE.as_ptr(), 199),
    }
    result
}

/// Read (`mode` 1) or write (`mode` 2) `req.count` bytes at `req.buffer`.
#[cfg(target_arch = "mips")]
pub fn serial_read(req: &mut IoRequest, mode: u32) -> u32 {
    let wanted = req.count;
    let mut buf = req.buffer as usize as *mut u8;
    let unit = req.unit as u32;
    if mode == 1 {
        let ring = ring(unit);
        while req.count > 0 {
            let mut got = serial_rx_byte(unit);
            while got != 0 {
                crate::console_input_ring::console_rx_handler(ring, got as u8);
                got = serial_rx_byte(req.unit as u32);
            }
            if req.flags & FLAG_NONBLOCKING == 0 {
                while ring.is_empty() {
                    crate::arcs_io::idle_poll();
                }
            }
            if ring.is_empty() {
                req.count = wanted - req.count;
                return STATUS_OK;
            }
            unsafe { *buf = crate::console_input_ring::console_ring_get(ring) };
            buf = unsafe { buf.add(1) };
            req.count -= 1;
        }
    } else if mode == 2 {
        req.count = wanted - 1;
        let mut left = wanted;
        while left > 0 {
            let byte = unsafe { *buf };
            buf = unsafe { buf.add(1) };
            serial_tx_byte(byte, req.unit as u32);
            left = req.count;
            req.count -= 1;
        }
    } else {
        req.status = STATUS_BUSY;
        return STATUS_BUSY;
    }
    req.count = wanted;
    STATUS_OK
}

/// GetReadStatus: the number of bytes waiting; status 3 when there are none.
#[cfg(target_arch = "mips")]
pub fn serial_read_status(req: &mut IoRequest) -> u32 {
    let n = crate::console_input_ring::console_ring_count(ring(req.unit as u32));
    req.count = n as i32;
    if n == 0 {
        req.status = STATUS_NO_DATA;
        return STATUS_NO_DATA;
    }
    STATUS_OK
}

/// First-use set-up of the port table (the first call sets two ports), repeated when the init
/// argument changes: clear both rings and set both ports up from their variables.
#[cfg(target_arch = "mips")]
pub fn serial_driver_init(req: *mut IoRequest) -> u32 {
    if req.is_null() {
        if *PORT_COUNT.get() == 0 {
            *PORT_COUNT.get() = NPORTS;
        }
    } else {
        let arg = unsafe { (*req).count };
        if *LAST_INIT_ARG.get() == arg {
            return STATUS_OK;
        }
        *LAST_INIT_ARG.get() = arg;
    }
    crate::libc_string_mem::memset_zero(RINGS.as_ptr().cast(), (NPORTS as usize * core::mem::size_of::<InputRing>()) as i32);
    for unit in 0..*PORT_COUNT.get() {
        serial_configure_port(unit);
        serial_hw_init(unit);
    }
    STATUS_OK
}

/// The driver entry the serial peripherals are registered with: dispatch on the request's operation.
#[cfg(target_arch = "mips")]
pub extern "C" fn serial_driver_dispatch(_component: u32, req: *mut IoRequest) -> u32 {
    with_request(req, serial_dispatch)
}

#[cfg(target_arch = "mips")]
fn serial_dispatch(req: *mut IoRequest) -> u32 {
    let r = unsafe { &mut *req };
    match r.op {
        OP_INIT => serial_driver_init(req),
        OP_OPEN => serial_open(r),
        OP_CLOSE => STATUS_OK,
        OP_READ => serial_read(r, 1),
        OP_WRITE => serial_read(r, 2),
        OP_READ_STATUS => serial_read_status(r),
        OP_POLL => {
            serial_poll_receive(r);
            STATUS_OK
        }
        OP_IOCTL => serial_ioctl(r),
        _ => {
            r.status = STATUS_BUSY;
            STATUS_BUSY
        }
    }
}

/// The controller and peripheral records the two serial ports are added to the tree with.
#[repr(C)]
pub struct ComponentTemplate {
    class: u32,
    kind: u32,
    flags: u32,
    version: u16,
    revision: u16,
    key: u32,
    affinity: u32,
    config_size: u32,
    id_length: u32,
    identifier: *const u8,
}

unsafe impl Sync for ComponentTemplate {}

// 0x8105529c, 0x810552c0: controller class 5, type 0x13; peripheral class 6, type 0x24 with the
// console in/out and input/output flags.
static CONTROLLER_TEMPLATE: ComponentTemplate = ComponentTemplate {
    class: 5,
    kind: 0x13,
    flags: 0,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: 0,
    id_length: 10,
    identifier: CONTROLLER_ID.as_ptr(),
};

static PERIPHERAL_TEMPLATE: ComponentTemplate = ComponentTemplate {
    class: 6,
    kind: 0x24,
    flags: 0x78,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: 0,
    id_length: 0,
    identifier: core::ptr::null(),
};

/// The component's key word, which carries the port number.
const COMPONENT_KEY_OFFSET: u32 = 0x10;

/// Tree installer: two serial controllers under `parent`, each with one peripheral that the driver
/// entry serves.
#[cfg(target_arch = "mips")]
pub fn build_serial_nodes(parent: u32) -> u32 {
    use crate::config_tree_core::set_component_key;
    serial_driver_init(core::ptr::null_mut());
    for unit in 0..NPORTS {
        let controller = crate::config_tree_core::add_struct_child(parent, &CONTROLLER_TEMPLATE as *const _ as *const u32, 0);
        if controller == 0 {
            crate::assert_panic::assert_fail(CONTROLLER_ASSERT.as_ptr(), SOURCE_FILE.as_ptr(), 621);
            return STATUS_OK;
        }
        crate::hw::w32(controller + COMPONENT_KEY_OFFSET, unit);
        let peripheral = crate::config_tree_core::add_struct_child(controller, &PERIPHERAL_TEMPLATE as *const _ as *const u32, 0);
        if peripheral == 0 {
            crate::assert_panic::assert_fail(PERIPHERAL_ASSERT.as_ptr(), SOURCE_FILE.as_ptr(), 625);
            return STATUS_OK;
        }
        set_component_key(peripheral, serial_driver_dispatch as *const () as usize as u32);
    }
    STATUS_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divisors_match_the_stock_run() {
        assert_eq!(baud_divisor(9600), 12);
        assert_eq!(baud_divisor(19200), 6);
        assert_eq!(baud_divisor(115200), 1);
        assert_eq!(baud_divisor(110), 1047);
        assert_eq!(baud_divisor(1200), 96);
        // 300 gives 384: the high byte is 1.
        assert_eq!(baud_divisor(300) >> 8, 1);
        assert_eq!(baud_divisor(300) as u8, 0x80);
    }

    #[test]
    fn next_higher_steps_up_the_table_and_wraps_to_the_lowest() {
        assert_eq!(baud_next_higher(9600), 19200);
        assert_eq!(baud_next_higher(19200), 38400);
        assert_eq!(baud_next_higher(38400), 115200);
        assert_eq!(baud_next_higher(115200), 110);
        assert_eq!(baud_next_higher(1_000_000), 110);
        // The first entry is never compared: anything below 300 gives 300.
        assert_eq!(baud_next_higher(50), 300);
        assert_eq!(baud_next_higher(110), 300);
        // An odd rate goes to the next entry above it.
        assert_eq!(baud_next_higher(5000), 9600);
    }

    #[test]
    fn table_membership() {
        for b in BAUD_TABLE {
            assert!(baud_in_table(b));
        }
        assert!(!baud_in_table(0));
        assert!(!baud_in_table(9601));
        assert!(!baud_in_table(57600));
    }

    #[test]
    fn request_layout_is_the_device_layers() {
        assert_eq!(core::mem::offset_of!(IoRequest, buffer), 0xc);
        assert_eq!(core::mem::offset_of!(IoRequest, count), 0x10);
        assert_eq!(core::mem::offset_of!(IoRequest, status), 0x20);
        assert_eq!(core::mem::offset_of!(IoRequest, unit), 0x24);
        assert_eq!(core::mem::offset_of!(IoRequest, flags), 0x2c);
    }
}
