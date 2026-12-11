//! The O2's configuration tree, as both O2 front-ends build it: `o2` (the stage as the whole flash image) and
//! `o2prom` (the layer inside the PROM image).
use arcfw::tree::*;

/// MACE UART A: registers 256 bytes apart.
pub const UART: u32 = 0xbf39_0000;

/// The DS1685 in the MACE ISA window: register n at 256 * n, and the byte lane inside the doubleword is the
/// HAL's (software expectation; the model decodes the register from the offset alone).
const RTC: u32 = 0xbf3a_0000;

pub struct Clock;

impl arcfw::ds1685::Regs for Clock {
    fn read(&mut self, n: u8) -> u8 {
        unsafe { core::ptr::read_volatile((RTC + 0x100 * u32::from(n) + 7) as *const u8) }
    }
    fn write(&mut self, n: u8, v: u8) {
        unsafe { core::ptr::write_volatile((RTC + 0x100 * u32::from(n) + 7) as *mut u8, v) }
    }
}

/// The UARTs' physical addresses (mace::dev::UART1, UART2), eight registers 256 bytes apart, and the clock the HAL's debug
/// port divides (1.8432 MHz; the chip's own base is 114583 baud, 0.5 percent from 115200).
const UART_PHYS: [u32; 2] = [0x1f39_0000, 0x1f39_8000];
/// The HAL's interrupt level for each UART: 32 plus its MACE ISA status bit (20 and 26), which the HAL takes as a bus level.
const UART_LEVEL: [u32; 2] = [32 + 20, 32 + 26];
const UART_LEN: u32 = 0x800;
const UART_CLOCK: u32 = 1_843_200;

/// The identifiers `ip32/setup/manifest.toml` maps; the display's is also the HAL's (gbe::display::IDENTIFIER).
const DISPLAY_ID: &str = "SGI-CRIME";
const KEYBOARD_ID: &str = "SGI-MACE-KEYB";
const POINTER_ID: &str = "SGI-MACEM";

/// A disk or CD-ROM found on an AIC-7880: (controller, target, SCSI type, INQUIRY text, last block, block size).
pub type Found = (usize, u32, u8, [u8; 28], u32, u32);

pub fn trim(id: &[u8]) -> &str {
    let s = core::str::from_utf8(id).unwrap_or("");
    s.trim_end_matches(|c: char| c == ' ' || c == '\0')
}

pub fn cpu_names(prid: u32) -> (&'static str, &'static str) {
    match prid >> 8 & 0xff {
        0x0e => ("MIPS-R12000", "MIPS-R12000FPC"),
        0x09 => ("MIPS-R10000", "MIPS-R10000FPC"),
        _ => ("MIPS-R5000", "MIPS-R5000FPC"),
    }
}

/// The primary caches' keys, instruction then data: 32 KiB each, with 32-byte lines on the R5000 and a 64-byte instruction line
/// on the R10000 and R12000 (chips r10000 pages; Linux sets 64 and 32). The kernel copies these into the PCR, where the HAL
/// takes its sweep strides from.
pub fn cache_keys(prid: u32) -> (u32, u32) {
    let i_line = if matches!(prid >> 8 & 0xff, 0x09 | 0x0e) { 64 } else { 32 };
    (cache_key(32 << 10, i_line), cache_key(32 << 10, 32))
}

const IO: u32 = INPUT | OUTPUT;

/// The configuration tree. Without a `PCI` node NT's scsiport never asks a PCI miniport for its
/// adapter, and the display is found only under an internal bus adapter, as on the Jazz trace. `mac` is the board's station
/// address when the front-end has it (the PROM's `eaddr`); with none the network node carries no address and macenet refuses to start.
pub fn build(st: &mut arcfw::stage::Stage, found: &[Found], prid: u32, display: &[u32; 8], mac: Option<[u8; 6]>) {
    let t = &mut st.tree;
    let (cpu_name, fpu_name) = cpu_names(prid);
    let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP32", &[]).expect("tree");
    let cpu = t.add(Some(sys), PROCESSOR, CPU, 0, 0, cpu_name, &[]).expect("tree");
    let (icache, dcache) = cache_keys(prid);
    t.add(Some(cpu), CACHE, PRIMARY_ICACHE, 0, icache, "", &[]).expect("tree");
    t.add(Some(cpu), CACHE, PRIMARY_DCACHE, 0, dcache, "", &[]).expect("tree");
    t.add(Some(cpu), PROCESSOR, FPU, 0, 0, fpu_name, &[]).expect("tree");
    let pci = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "PCI", &[]).expect("tree");
    // No serial controller node: stock serial.sys, which Setup installs, takes a node's port as consecutive byte registers and a
    // MACE UART's are 256 bytes apart, so its first access ended in a data bus error (STOP 0x2E). The stage's console and
    // the HAL's debug port are the UART without it.
    let mut card_node = [usize::MAX; 2];
    for (i, f) in found.iter().enumerate() {
        let (card, target, typ, id, _, _) = *f;
        if card_node[card] == usize::MAX {
            card_node[card] = t.add(Some(sys), ADAPTER, SCSI_ADAPTER, 0, card as u32, "AIC78XX", &[]).expect("tree");
        }
        let parent = card_node[card];
        let node = if typ == 5 {
            let c = t.add(Some(parent), CONTROLLER, CDROM_CONTROLLER, 0, target, "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, FLOPPY_PERIPHERAL, READ_ONLY | REMOVABLE | INPUT, 0, trim(&id), &[]).expect("tree")
        } else {
            let c = t.add(Some(parent), CONTROLLER, DISK_CONTROLLER, 0, target, "", &[]).expect("tree");
            t.add(Some(c), PERIPHERAL, DISK_PERIPHERAL, IO, 0, trim(&id), &[]).expect("tree")
        };
        t.set_disk(node, i);
    }
    let bus = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IP32-Internal Bus", &[]).expect("tree");
    // The two 16550s, named as the stock PROM names them. The HAL reports both ranges and sets KdComPortInUse (ip32/hal
    // serial.rs), so stock serial.sys skips them; maceser takes the second port's interrupt from here.
    for (key, base) in UART_PHYS.iter().enumerate() {
        let mut res = [0u8; 64];
        let n = resource_list(&mut res, &[(1, [*base, 0, UART_LEN]), (2, [UART_LEVEL[key], UART_LEVEL[key], 0])], &[0x0002_0001, UART_CLOCK]);
        t.add(Some(bus), CONTROLLER, SERIAL_CONTROLLER, INPUT | OUTPUT, key as u32, "MACE-16550", &res[..n]).expect("tree");
    }
    // The MACE Ethernet, named as the stock PROM names its network node; it carries the six-byte address as that node does, and macenet
    // reads it after the registry override (software expectation: whether NT hands this list to an adapter it finds by bus scan is unobserved).
    let mut net = [0u8; 32];
    let k = mac.map_or(0, |m| device_block(&mut net, &m));
    t.add(Some(bus), CONTROLLER, NETWORK_CONTROLLER, IO, 0, "MACE-EC", &net[..k]).expect("tree");
    // display data: version, size, depth, tile list, entry view, shadow
    let mut disp = [0u8; 56];
    let d = resource_list(&mut disp, &[], display);
    // The one real display node, named for the driver table's [Map.Display] line. The miniport and the HAL read its data.
    t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 0, DISPLAY_ID, &disp[..d]).expect("tree");
    // the MACE PS/2 ports, named as the driver table's [Map.Keyboard] and [Map.Mouse] lines name them
    let kb = t.add(Some(bus), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "MACE-PS2", &[]).expect("tree");
    t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, KEYBOARD_ID, &[]).expect("tree");
    let mouse = t.add(Some(bus), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "MACE-PS2", &[]).expect("tree");
    t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, POINTER_ID, &[]).expect("tree");
}
