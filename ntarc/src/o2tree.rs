//! The O2's configuration tree, as both O2 front-ends build it: `o2` (the stage as the whole flash image) and
//! `o2prom` (the layer inside the PROM image).
use ntarc::tree::*;

/// MACE UART A: registers 256 bytes apart.
pub const UART: u32 = 0xbf39_0000;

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

const CACHE_KEY: u32 = cache_key(32 << 10, 32);
const IO: u32 = INPUT | OUTPUT;

/// The configuration tree. Without a `PCI` node NT's scsiport never asks a PCI miniport for its
/// adapter, and the display is found only under an internal bus adapter, as on the Jazz trace.
pub fn build(st: &mut ntarc::stage::Stage, found: &[Found], prid: u32, display: &[u32; 8]) {
    let t = &mut st.tree;
    let (cpu_name, fpu_name) = cpu_names(prid);
    let sys = t.add(None, SYSTEM, ARC_SYSTEM, 0, 0, "SGI-IP32", &[]).expect("tree");
    let cpu = t.add(Some(sys), PROCESSOR, CPU, 0, 0, cpu_name, &[]).expect("tree");
    t.add(Some(cpu), CACHE, PRIMARY_ICACHE, 0, CACHE_KEY, "", &[]).expect("tree");
    t.add(Some(cpu), CACHE, PRIMARY_DCACHE, 0, CACHE_KEY, "", &[]).expect("tree");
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
    // display data: version, size, depth, tile list, entry view, shadow
    let bus = t.add(Some(sys), ADAPTER, MULTI_ADAPTER, 0, 0, "IP32-Internal Bus", &[]).expect("tree");
    let mut disp = [0u8; 56];
    let d = resource_list(&mut disp, &[], display);
    // Setup knows no GBE: it takes the first display controller and picks a driver by [Map.Display], and the frame-buffer
    // entry "G364" is the one that names only a miniport and leaves the display driver to framebuf.dll. The miniport takes
    // the first node's data too, so it carries the same words; the HAL finds the GBE node by its name.
    t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, OUTPUT, 0, "G364", &disp[..d]).expect("tree");
    t.add(Some(bus), CONTROLLER, DISPLAY_CONTROLLER, CONSOLE_OUT | OUTPUT, 1, "SGI-CRM, Rev B/C", &disp[..d]).expect("tree");
    // the MACE PS/2 ports, named as [Map.Keyboard] and [Map.Mouse] name them: Setup stops at a NULL string without them
    let kb = t.add(Some(bus), CONTROLLER, KEYBOARD_CONTROLLER, INPUT, 0, "MACE-PS2", &[]).expect("tree");
    t.add(Some(kb), PERIPHERAL, KEYBOARD_PERIPHERAL, INPUT, 0, "PCAT_ENHANCED", &[]).expect("tree");
    let mouse = t.add(Some(bus), CONTROLLER, POINTER_CONTROLLER, INPUT, 0, "MACE-PS2", &[]).expect("tree");
    t.add(Some(mouse), PERIPHERAL, POINTER_PERIPHERAL, INPUT, 0, "PS2 MOUSE", &[]).expect("tree");
}
