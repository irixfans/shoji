//! The MACE Ethernet driver (SGI's mace_ec.c): install-time PHY probe and tree nodes, controller bring-up,
//! the transmit and receive rings, and the output and ioctl entries the network stack calls.

use crate::mace_ec_regs::*;
use crate::rt::Global;

// 0x81049f80, 0x81049fa8, 0x81049fb8, 0x81049fc0, 0x81049fdc, 0x8104a004, 0x8104a028, 0x8104a038, 0x8104a054
const MSG_PROBE_IDS: &[u8] = b"ec0: ec_mdio_probe p2=0x%04x p3=0x%04x\n\0";
const MSG_PHY: &[u8] = b"ec0: phy=%x\n\0";
const ENV_MODE: &[u8] = b"ec0mode\0";
const MSG_WRITE_REG0: &[u8] = b"ec0: write phy reg0 0x%04x\n\0";
const MSG_FORCE_100: &[u8] = b"ec0: MACE1.0 forcing 100Mb operation\n\0";
const MSG_AUTONEG: &[u8] = b"ec0: initiating autonegotiation\n\0";
const MSG_NO_P6: &[u8] = b"ec0: !p6 & 1\n\0";
const MSG_READ_REG5: &[u8] = b"ec0: read phy reg5 0x%04x\n\0";
const MSG_VAL: &[u8] = b"ec0: val %x\n\0";
// 0x8104a064, 0x8104a080, 0x8104a0a8, 0x8104a0d0, 0x8104a0f8
const MSG_PROBE_FAILED: &[u8] = b"ec0: ec_mdio_probe failed\n\0";
const MSG_NO_CARRIER: &[u8] = b"ec0: no carrier: check Ethernet cable\n\0";
const MSG_NO_TX_TILE: &[u8] = b"ec0: getTile returned NULL for txFifo\n\0";
const MSG_BAD_ADDRESS: &[u8] = b"ec0: invalid ethernet station address\n\0";
const MSG_NO_POOL_TILE: &[u8] = b"ec0: getTile returned NULL for bufferPool\n\0";
// 0x8104a124, 0x8104a140 and the flag names that follow it
const MSG_XMT_STATUS: &[u8] = b"ec0: xmt status 0x%016llx\n\0";
const MSG_TX_ERROR: &[u8] = b"ec0: tx error: length=%d flags=<\0";
const TX_FLAG_NAMES: [(u32, &[u8]); 5] = [
    (TX_GIANT, b"giant\0"),
    (TX_UNDERRUN, b"underrun\0"),
    (TX_EXCESS_COLLISIONS, b"excess collisions\0"),
    (TX_EXCESS_DEFERRAL, b"excess deferral\0"),
    (TX_LATE_COLLISION, b"late collision\0"),
];
// 0x8104a1c4, 0x8104a1d8, 0x8104a1e4, 0x8104a1fc, 0x8104a238
const ASSERT_TX_PENDING_NEGATIVE: &[u8] = b"ei->txPending>=0\0";
#[cfg_attr(test, allow(dead_code))]
const SOURCE_FILE: &[u8] = b"mace_ec.c\0";
const MSG_PUT_CMD: &[u8] = b"ec0: put cmd 0x%016llx\n\0";
const ASSERT_TX_PENDING_RANGE: &[u8] = b"ei->txPending > 0 && ei->txPending <= BUFCNT\0";
const ASSERT_HEADER_ROOM: &[u8] = b"m->m_off >= sizeof *eh\0";
// 0x8104a25c, 0x8104a280, 0x8104a29c and the flag names that follow it
const MSG_IOCTL: &[u8] = b"ec0: ec_ioctl(iob=0x%x) cmd=0x%x\n\0";
const MSG_RCV_STATUS: &[u8] = b"ec0: rcv status 0x%016llx\n\0";
const MSG_RX_ERROR: &[u8] = b"ec0: rx error: length=%d flags=<\0";
const RX_FLAG_NAMES: [(u32, &[u8]); 6] = [
    (RX_SYMBOL, b"symbol\0"),
    (RX_DRIBBLE, b"dribble\0"),
    (RX_CRC, b"crc\0"),
    (RX_PREAMBLE, b"preamble\0"),
    (RX_GIANT, b"giant\0"),
    (RX_CARRIER, b"carrier\0"),
];
// The separator and the closing text the flag lists share (0x8104a164 and the copies after it, 0x8104a1c0, 0x8104a308).
const FLAG_SEPARATOR: &[u8] = b",\0";
const FLAG_LIST_END: &[u8] = b">\n\0";
// 0x8104a30c, 0x8104a328, 0x8104a358, 0x8104a370
const MSG_OPEN: &[u8] = b"ec0: mace_ec_open(0x%08x)\n\0";
const ASSERT_STATION_ADDRESS: &[u8] = b"ei->ei_addr[0] == SGI_ETHER_ADDR\0";
const MSG_CLOSE: &[u8] = b"ec0: mace_ec_close()\n\0";
const MSG_INIT: &[u8] = b"ec0: mace_ec_init()\n\0";
// 0x8104a3a0 (the revision digit table the controller identifier takes is read one place in), 0x8104a3b4
const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
// 0x8104a414, 0x8104a418, 0x8104a420, 0x8104a428
const TREE_CLASS_TEXT: &[u8] = b"net\0";
const TREE_VENDOR: &[u8] = b"SGI-MH\0";
const TREE_PRODUCT: &[u8] = b"MACE-EC\0";
const TREE_MEDIA: &[u8] = b"Ethernet\0";
// 0x8104a434, 0x8104a450, 0x8104a460, 0x8104a474
const MSG_INSTALL: &[u8] = b"ec0: mace_ec_install(0x%x)\n\0";
const ASSERT_NET: &[u8] = b"net\0";
const ASSERT_PERIPH: &[u8] = b"periph\0";
const MSG_TEST: &[u8] = b"ec0: mace_ec_test()\n\0";

/// The controller node's identifier; the revision digit at its end is filled in at install.
// 0x8104a388
const CONTROLLER_IDENTIFIER: [u8; 22] = *b"110Base-TX revision 0\0";
/// PHY names the peripheral node carries, in the order of the ids below; the revision digit
/// at index 8 is written in place.
// 0x8104a3d4, 0x8104a3e0, 0x8104a3ec, 0x8104a3c8, 0x8104a3f8
const PHY_NAMES: [[u8; 10]; 5] =
    [*b"ICS1889-0\0", *b"ICS1890-0\0", *b"ICS1892-0\0", *b"QS6612X-0\0", *b"DP83840-0\0"];
const PHY_IDS: [u32; 5] = [PHY_ICS1889, PHY_ICS1890, PHY_ICS1892, PHY_QS6612X, PHY_DP83840];
/// An unknown PHY's name buffer: its 10-byte result overwrites the format string behind it, as in stock.
// 0x8104a404, 0x8104a40c
const UNKNOWN_PHY_BUFFER: [u8; 16] = *b"phy??~0\0%07x-0\0\0";
const NAME_REVISION_INDEX: usize = 8;

/// The interface structure the network stack drives (`ei`): 0xe8 bytes at a fixed place in RAM.
/// The words between the fields the driver uses belong to the stack.
#[repr(C)]
pub struct Ei {
    pub unit: i16,
    pub mtu: i16,
    pub flags: u16,
    reserved_06: [u8; 0x22],
    pub output: u32,
    pub ioctl: u32,
    pub poll: u32,
    reserved_34: [u8; 0x14],
    pub address: [u8; 6],
    reserved_4e: [u8; 2],
    pub open_count: u8,
    pub rx_next: u8,
    pub tx_reap: i16,
    pub tx_put: i16,
    pub tx_pending: i16,
    pub tx_buf: [u32; TX_BUFFERS as usize],
    pub tx_fifo: u32,
    pub rx_buf: [u32; RX_BUFFERS as usize],
    pub regs: u32,
    pub pool: u32,
    pub last_tx: u32,
}

impl Ei {
    const ZERO: Ei = Ei {
        unit: 0,
        mtu: 0,
        flags: 0,
        reserved_06: [0; 0x22],
        output: 0,
        ioctl: 0,
        poll: 0,
        reserved_34: [0; 0x14],
        address: [0; 6],
        reserved_4e: [0; 2],
        open_count: 0,
        rx_next: 0,
        tx_reap: 0,
        tx_put: 0,
        tx_pending: 0,
        tx_buf: [0; TX_BUFFERS as usize],
        tx_fifo: 0,
        rx_buf: [0; RX_BUFFERS as usize],
        regs: 0,
        pool: 0,
        last_tx: 0,
    };
}

/// A config-tree component as AddChild takes it.
#[repr(C)]
pub struct Component {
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

/// Past the fixed exception save area, which the low statics cannot reach around.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static EI: Global<Ei> = Global::new(Ei::ZERO);
/// The interface in use; set by `mace_ec_init`.
static EI_PTR: Global<*mut Ei> = Global::new(core::ptr::null_mut());
/// The PHY's address once the probe has found one (bits 4:0); `PHY_NONE` before and after a failure.
static PHY_ADDR: Global<u8> = Global::new(PHY_NONE);
/// Set while `mace_ec_poll` runs, so a call from inside it does nothing.
static IN_POLL: Global<u32> = Global::new(0);
static PHY_REVISION: Global<u8> = Global::new(0);
static MAC_REVISION: Global<u8> = Global::new(0);
static PHY_ID: Global<u32> = Global::new(0);
static NAMES: Global<[[u8; 10]; 5]> = Global::new(PHY_NAMES);
static IDENTIFIER: Global<[u8; 22]> = Global::new(CONTROLLER_IDENTIFIER);
static UNKNOWN_NAME: Global<[u8; 16]> = Global::new(UNKNOWN_PHY_BUFFER);
// 0x810551e8, 0x8105520c: class 5 type 0x14 (network controller) and class 6 type 0x25 (network
// peripheral, flags 0x60), version 1 revision 10.
static CONTROLLER: Global<Component> = Global::new(Component {
    class: 5,
    kind: 0x14,
    flags: 0,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: CONTROLLER_CONFIG_BYTES,
    id_length: 0x15,
    identifier: core::ptr::null(),
});
static PERIPHERAL: Global<Component> = Global::new(Component {
    class: 6,
    kind: 0x25,
    flags: 0x60,
    version: 1,
    revision: 10,
    key: 0,
    affinity: 1,
    config_size: 0,
    id_length: 0,
    identifier: core::ptr::null(),
});

fn ei() -> &'static mut Ei {
    unsafe { &mut **EI_PTR.get() }
}

fn debug() -> i32 {
    ext::debug_level()
}

fn verbose() -> bool {
    ext::verbose()
}

fn controller() -> &'static mut Component {
    let c = CONTROLLER.get();
    if c.identifier.is_null() {
        c.identifier = IDENTIFIER.get().as_ptr();
    }
    c
}

/// C's `x % n` for the small positive `n` the rings use.
fn rem(x: i16, n: i32) -> i32 {
    i32::from(x) % n
}

/// Reset the controller: the DMA engine off, then the MAC in reset.
pub fn ec_reset_interface() {
    let regs = ei().regs;
    ext::w32(regs + DMA_CONTROL, 0);
    let regs = ei().regs;
    ext::w32(regs + MAC_CONTROL, MAC_RESET);
}

/// The word a PHY register access puts in the address register: the PHY's address (sign-extended
/// from the byte stock keeps it in) above the register number.
fn phy_address_word(reg: u32) -> u32 {
    ((i32::from(*PHY_ADDR.get() as i8) << 5) as u32) | (reg & 0x1f)
}

/// Poll the PHY data register until the busy bit drops; the last value read.
fn mdio_wait(regs: u32) -> i32 {
    ext::delay_us(MDIO_POLL_US);
    let mut v = ext::r32(regs + PHY_DATA) as i32;
    while v as u32 & MDIO_BUSY != 0 {
        ext::delay_us(MDIO_POLL_US);
        v = ext::r32(regs + PHY_DATA) as i32;
    }
    v
}

/// Read PHY register `reg` through the MDIO registers.
pub fn ec_mdio_read(regs: u32, reg: u32) -> i32 {
    ext::w32(regs + PHY_ADDRESS, phy_address_word(reg));
    ext::w32(regs + PHY_GO, reg);
    mdio_wait(regs)
}

/// Write `value` to PHY register `reg`; returns the last data-register read like stock.
pub fn mdio_write(regs: u32, reg: u32, value: u32) -> i32 {
    ext::w32(regs + PHY_ADDRESS, phy_address_word(reg));
    ext::w32(regs + PHY_DATA, value);
    mdio_wait(regs)
}

/// Change the PHY register bits in `mask` to those of `value`.
pub fn mdio_update(regs: u32, reg: u32, mask: u32, value: u32) -> i32 {
    let old = ec_mdio_read(regs, reg) as u32;
    mdio_write(regs, reg, (!mask & old) | (value & mask))
}

/// Find the PHY: try each address for one whose identifier registers match a known part.
/// Answers the cached identifier once an address is set; -1 when none answers.
pub fn ec_mdio_probe(regs: u32) -> i32 {
    if u32::from(*PHY_ADDR.get()) < PHY_ADDRESS_COUNT {
        return *PHY_ID.get() as i32;
    }
    let mut addr = 0u32;
    loop {
        *PHY_ADDR.get() = addr as u8;
        let p2 = ec_mdio_read(regs, PHY_ID_HIGH);
        let p3 = ec_mdio_read(regs, PHY_ID_LOW);
        if debug() >= 3 {
            ext::print2(MSG_PROBE_IDS, p2 as u32, p3 as u32);
        }
        let id = ((p2 << 12) | (p3 >> 4)) as u32;
        addr += 1;
        if id == PHY_DP83840 {
            mdio_update(regs, DP83840_CONFIG, DP83840_CONFIG_BIT, DP83840_CONFIG_BIT);
        }
        if PHY_IDS.contains(&id) {
            *PHY_REVISION.get() = (p3 & 0xf) as u8;
            *PHY_ID.get() = id;
            ec_phy_name(id);
            return id as i32;
        }
        if addr == PHY_ADDRESS_COUNT {
            *PHY_ADDR.get() = PHY_NONE;
            return -1;
        }
    }
}

/// Set up the PHY from `ec0mode`, else by auto-negotiation (forced 100 Mb on the first MACE).
/// Returns the MAC control bits for the link: 8 for 100 Mb, 2 for full duplex.
pub fn phy_set_up(regs: u32) -> u32 {
    let mut mode = 0u32;
    let mut control = 0u32;
    if debug() != 0 {
        ext::print1(MSG_PHY, *PHY_ID.get());
    }
    let setting = ext::getenv(ENV_MODE);
    if setting != 0 {
        let c0 = u32::from(ext::r8(setting));
        if c0 == u32::from(b't') || c0 == u32::from(b'T') {
            mode = MODE_FULL_DUPLEX;
            control = CONTROL_LOOPBACK_FULL;
        } else if c0 == u32::from(b'f') || c0 == u32::from(b'F') {
            control = CONTROL_FULL_DUPLEX;
            mode = MODE_FULL_DUPLEX;
        }
        let c1 = u32::from(ext::r8(setting + 1));
        if (c1 == u32::from(b'1') && ext::r8(setting + 3) == b'0')
            || (c0 == u32::from(b'1') && ext::r8(setting + 2) == b'0')
        {
            control |= CONTROL_100MB;
            mode |= MODE_100MB;
        }
        mdio_write(regs, 0, control);
        if debug() != 0 {
            ext::print1(MSG_WRITE_REG0, control);
        }
    } else if *MAC_REVISION.get() == 0 {
        mode = MODE_100MB | MODE_FULL_DUPLEX;
        mdio_write(regs, 0, CONTROL_FORCE_100_FULL);
        if debug() != 0 {
            ext::print0(MSG_FORCE_100);
        }
    } else {
        if debug() != 0 {
            ext::print0(MSG_AUTONEG);
        }
        mdio_write(regs, 0, CONTROL_AUTONEG);
        ext::delay_us(PHY_SETTLE_US);
        let mut tries = 0;
        if ec_mdio_read(regs, PHY_STATUS) as u32 & STATUS_AUTONEG_DONE == 0 {
            loop {
                ext::delay_us(PHY_SETTLE_US);
                tries += 1;
                if tries >= AUTONEG_POLLS {
                    break;
                }
                if ec_mdio_read(regs, PHY_STATUS) as u32 & STATUS_AUTONEG_DONE != 0 {
                    break;
                }
            }
        }
        if ec_mdio_read(regs, PHY_AUTONEG_EXPANSION) as u32 & EXPANSION_PARTNER_ABLE == 0 {
            if debug() != 0 {
                ext::print0(MSG_NO_P6);
            }
            match *PHY_ID.get() {
                PHY_ICS1889 | PHY_ICS1890 | PHY_ICS1892 => {
                    let v = ec_mdio_read(regs, ICS_STATUS) as u32;
                    if v & ICS_100MB != 0 {
                        mode = MODE_100MB;
                    }
                    if v & ICS_FULL_DUPLEX != 0 {
                        mode |= MODE_FULL_DUPLEX;
                    }
                }
                PHY_QS6612X => {
                    let v = ec_mdio_read(regs, QS_STATUS) as u32;
                    if v & QS_100MB != 0 {
                        mode = MODE_100MB;
                    }
                    if v & QS_FULL_DUPLEX != 0 {
                        mode |= MODE_FULL_DUPLEX;
                    }
                }
                PHY_DP83840 => {
                    if ec_mdio_read(regs, DP_STATUS) as u32 & DP_10MB == 0 {
                        mode = MODE_100MB;
                    }
                }
                _ => mode = partner_mode(regs),
            }
        } else {
            mode = partner_mode(regs);
        }
    }
    ext::delay_us(PHY_SETTLE_US);
    ec_mdio_read(regs, PHY_STATUS);
    ext::delay_us(PHY_SETTLE_US);
    mode
}

/// The link mode both ends advertise, strongest first (100BASE-T4 counts as plain 100 Mb).
fn partner_mode(regs: u32) -> u32 {
    let ours = ec_mdio_read(regs, PHY_ADVERTISE) as u32;
    let theirs = ec_mdio_read(regs, PHY_PARTNER) as u32;
    let common = theirs & ours;
    if debug() != 0 {
        ext::print1(MSG_READ_REG5, common);
    }
    let mut mode = 0;
    if common & ABILITY_100_T4 != 0 {
        mode = MODE_100MB;
    } else if common & ABILITY_100_FULL != 0 {
        mode = MODE_100MB | MODE_FULL_DUPLEX;
    } else if common & ABILITY_100_HALF != 0 {
        mode = MODE_100MB;
    } else if common & ABILITY_10_FULL != 0 {
        mode = MODE_FULL_DUPLEX;
    }
    if debug() != 0 {
        ext::print1(MSG_VAL, mode);
    }
    mode
}

/// The identifier register bits, as a string the peripheral node carries. The PHY's revision is
/// written over the name's last character; an unknown part gets its id in hex.
pub fn ec_phy_name(id: u32) {
    let name: *mut u8 = match PHY_IDS.iter().position(|&known| known == id) {
        Some(i) => NAMES.get()[i].as_mut_ptr(),
        None => {
            let buffer = UNKNOWN_NAME.get().as_mut_ptr();
            ext::format_unknown_name(buffer, unsafe { buffer.add(8) }, *PHY_ID.get());
            buffer
        }
    };
    let periph = PERIPHERAL.get();
    periph.identifier = name;
    periph.id_length = ext::strlen(name) + 1;
    unsafe { *name.add(NAME_REVISION_INDEX) = HEX_DIGITS[usize::from(*PHY_REVISION.get())] };
}

/// Latch the MAC's revision (control bits 31:29) and write it as a digit at the end of the
/// controller's identifier. Stock indexes its digit table one past the revision.
pub fn latch_mac_revision() {
    let revision = (ext::r32(MACE_EC_BASE + MAC_CONTROL) >> MAC_REVISION_SHIFT) as u8;
    *MAC_REVISION.get() = revision;
    let c = controller();
    unsafe { *(c.identifier as *mut u8).add(c.id_length as usize - 1) = HEX_DIGITS[usize::from(revision) + 1] };
}

/// Probe the PHY with the MAC out of reset, then release it. The probe's answer comes back.
pub fn probe_phy() -> i32 {
    ext::w32(MACE_EC_BASE + MAC_CONTROL, 0);
    let id = ec_mdio_probe(MACE_EC_BASE);
    ext::w32(MACE_EC_BASE + MAC_CONTROL, 1);
    id
}

/// Fill in the peripheral's configuration data: the strings naming it, the MTU, the address
/// length and the station address from the ID chip.
pub fn ec_build_peripheral(data: u32) {
    ext::w16(data, 1);
    ext::w16(data + 2, 10);
    ext::w32(data + 4, ext::static_addr(TREE_CLASS_TEXT));
    ext::w32(data + 8, ext::static_addr(TREE_VENDOR));
    ext::w32(data + 0xc, ext::static_addr(TREE_PRODUCT));
    ext::w32(data + 0x10, 0);
    for (i, &b) in TREE_MEDIA.iter().enumerate() {
        ext::w8(data + 0x14 + i as u32, b);
    }
    ext::w32(data + 0x24, MTU_WORD);
    ext::w32(data + 0x28, ADDRESS_BYTES);
    ext::get_eaddr(data + 0x2c);
    ext::w32(data + 0x3c, 0);
    ext::w32(data + 0x40, 0);
    ext::w8(data + 0x44, 0);
}

/// Config-tree installer: the controller node with the station address and PHY probed, and
/// when a PHY answered, the peripheral under it that the network stack opens.
pub extern "C" fn mace_ec_install(parent: u32) {
    if debug() != 0 {
        ext::print1(MSG_INSTALL, parent);
    }
    let phy = probe_phy();
    latch_mac_revision();
    let mut data = ext::Scratch::<CONFIG_DATA_BYTES>::new();
    ec_build_peripheral(data.addr());
    let mut node = ext::add_child(parent, controller(), data.addr());
    if node == 0 {
        ext::assert_fail(ASSERT_NET, 0x437);
    }
    if phy > 0 {
        node = ext::add_child(node, PERIPHERAL.get(), 0);
        if node == 0 {
            ext::assert_fail(ASSERT_PERIPH, 0x43f);
        }
        ext::set_net_driver_key(node);
    }
}

/// Driver init: point at the interface, clear it, give it the register base and reset the chip.
pub fn mace_ec_init() -> u32 {
    if debug() != 0 {
        ext::print0(MSG_INIT);
    }
    *EI_PTR.get() = EI.as_ptr();
    ext::clear_interface(EI.as_ptr());
    ei().regs = MACE_EC_BASE;
    ec_reset_interface();
    0
}

/// Driver table entry beside init, open and close: 1 for unit 0, -1 for any other.
pub fn unit_status(unit: u32) -> i32 {
    if unit == 0 { 1 } else { -1 }
}

/// Reset the controller and bring up both rings. -1 when no PHY answers, the link is down, a
/// buffer tile cannot be had or the station address is not ours.
pub fn controller_up() -> i32 {
    let regs = ei().regs;
    ec_reset_interface();
    let mac = ext::r32(regs + MAC_CONTROL);
    ext::w32(regs + MAC_CONTROL, (mac & MAC_CLEAR_MASK) | MAC_SET_BASE | MAC_SET_CONFIG);
    if ec_mdio_probe(regs) == -1 {
        if debug() != 0 {
            ext::print0(MSG_PROBE_FAILED);
        }
        ec_reset_interface();
        return -1;
    }
    let mode = phy_set_up(regs);
    let mac = ext::r32(regs + MAC_CONTROL);
    ext::w32(regs + MAC_CONTROL, mac | mode);
    if ec_mdio_read(regs, PHY_STATUS) as u32 & STATUS_LINK == 0 {
        ext::print0(MSG_NO_CARRIER);
        ec_reset_interface();
        return -1;
    }
    if ei().tx_fifo == 0 {
        ei().tx_fifo = ext::get_tile();
        if ei().tx_fifo == 0 {
            if debug() != 0 {
                ext::print0(MSG_NO_TX_TILE);
            }
            return -1;
        }
    }
    ext::memset_zero(ei().tx_fifo, TILE_BYTES);
    ext::w64(regs + TX_FIFO_BASE, u64::from(ei().tx_fifo & TX_PHYS_MASK));
    let mut station = ext::Scratch::<8>::new();
    ext::get_eaddr(station.addr() + 2);
    ext::w64(regs + MAC_ADDRESS, ext::r64(station.addr()));
    ext::w64(regs + MCAST_FILTER, 0);
    ext::w64(regs + TX_RING_BASE, 0);
    if ext::r8(station.addr() + 2) & 1 != 0 {
        ext::print0(MSG_BAD_ADDRESS);
        ec_reset_interface();
        return -1;
    }
    if ei().pool == 0 {
        ei().pool = ext::get_tile();
        if ei().pool == 0 {
            if debug() != 0 {
                ext::print0(MSG_NO_POOL_TILE);
            }
            return -1;
        }
        ext::memset_zero(ei().pool, TILE_BYTES);
        let mut chunk = 0;
        for slot in 0..4 {
            let pool = ei().pool + chunk;
            for k in 0..4u32 {
                ei().rx_buf[4 * slot + k as usize] = pool + k * 0x1000;
                ei().tx_buf[4 * slot + k as usize] = pool + k * 0x1000 + BUFFER_BYTES;
            }
            chunk += BUFFER_CHUNK;
        }
    }
    for i in 0..RX_BUFFERS as usize {
        let buffer = ei().rx_buf[i];
        ext::w64(buffer, 0);
        ext::w32(regs + RX_FIFO, buffer & TX_PHYS_MASK);
    }
    ei().rx_next = 0;
    ei().tx_reap = 0;
    ei().tx_put = 0;
    ei().tx_pending = 0;
    let dma = ext::r32(regs + DMA_CONTROL);
    ext::w32(regs + DMA_CONTROL, dma | DMA_ENABLE);
    0
}

/// Print a "flags=<a,b>" list: each set bit's name, a separator before every name but the first,
/// then the closing text. All of it only under VERBOSE. The caller printed the opening.
fn print_flags(status: u32, names: &[(u32, &'static [u8])]) {
    let mut any = false;
    for &(bit, name) in names {
        if status & bit != 0 {
            if any && verbose() {
                ext::print0(FLAG_SEPARATOR);
            }
            if verbose() {
                ext::print0(name);
            }
            any = true;
        }
    }
    if verbose() {
        ext::print0(FLAG_LIST_END);
    }
}

/// Collect one finished transmit descriptor. 1 when it took one, 0 when none is pending or the
/// next is not done (a transmit that has hung for six seconds resets the controller first).
pub fn tx_reap() -> u32 {
    let e = ei();
    let reap = e.tx_reap;
    let entry = e.tx_fifo + ((rem(reap, TX_RING_ENTRIES) as u32) << TX_RING_ENTRY_SHIFT);
    if e.tx_put == reap {
        let regs = ei().regs;
        if ext::r16(regs + TX_WRITE_POINTER) != ext::r16(regs + TX_READ_POINTER) {
            controller_up();
        }
        return 0;
    }
    let status = ext::r64(entry);
    if status & STATUS_DONE == 0 {
        if ext::relative_time().wrapping_sub(ei().last_tx) >= TX_TIMEOUT_SECONDS {
            controller_up();
        }
        return 0;
    }
    if debug() >= 2 {
        ext::print64(MSG_XMT_STATUS, ext::r64(entry));
    }
    let low = status as u32;
    if low & TX_OK == 0 {
        if verbose() {
            ext::print1(MSG_TX_ERROR, low & STATUS_LENGTH_MASK);
        }
        print_flags(low, &TX_FLAG_NAMES);
    }
    ei().last_tx = ext::relative_time();
    ext::w64(entry, TX_SLOT_FREE);
    let e = ei();
    e.tx_reap = ((i32::from(e.tx_reap) + 1) & (TX_RING_ENTRIES - 1)) as i16;
    let e = ei();
    e.tx_pending = e.tx_pending.wrapping_sub(1);
    if ei().tx_pending < 0 {
        ext::assert_fail(ASSERT_TX_PENDING_NEGATIVE, 0x22e);
    }
    1
}

/// Queue the frame in mbuf `m` and free it: inline in the descriptor under 120 bytes, else header
/// inline and payload in a buffer. -1 when 16 frames are already queued.
pub fn tx_queue(m: u32) -> i32 {
    let e = ei();
    let put = e.tx_put;
    let buffer = e.tx_buf[rem(put, TX_BUFFERS) as usize];
    let entry = e.tx_fifo + ((put as u32) << TX_RING_ENTRY_SHIFT);
    if i32::from(e.tx_pending) >= TX_BUFFERS {
        ext::net_free(m);
        return -1;
    }
    let length = ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32;
    if length < TX_INLINE_LIMIT {
        let padded = length.max(TX_INLINE_MAX);
        let start = TX_ENTRY_BYTES - padded;
        ext::w64(entry, u64::from(start << 16 | (padded - 1)));
        let data = m + ext::r32(m + MBUF_OFFSET) + MBUF_DATA;
        ext::memmove(data, entry + start, ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32);
    } else {
        ext::w64(entry, u64::from((length - 1) | TX_COMMAND_WITH_POINTER));
        let data = m + ext::r32(m + MBUF_OFFSET) + MBUF_DATA;
        ext::memmove(data, entry + TX_HEADER_OFFSET, ETHER_HEADER);
        ext::w16(m + MBUF_LENGTH, (ext::r16(m + MBUF_LENGTH) as i16).wrapping_sub(ETHER_HEADER as i16) as u16);
        ext::w32(m + MBUF_OFFSET, ext::r32(m + MBUF_OFFSET).wrapping_add(ETHER_HEADER));
        let data = m + ext::r32(m + MBUF_OFFSET) + MBUF_DATA;
        ext::memmove(data, buffer, ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32);
        let rest = (ext::r16(m + MBUF_LENGTH) as i16 as i32 - 1) as u32;
        ext::w64(entry + 8, u64::from(rest) << 32 | u64::from(buffer & TX_PHYS_MASK));
    }
    if debug() >= 2 {
        ext::print64(MSG_PUT_CMD, ext::r64(entry));
    }
    ext::io_sync();
    ext::net_free(m);
    if ei().tx_pending == 0 {
        ei().last_tx = ext::relative_time();
    }
    let e = ei();
    e.tx_put = ((i32::from(e.tx_put) + 1) & (TX_RING_ENTRIES - 1)) as i16;
    let e = ei();
    e.tx_pending = e.tx_pending.wrapping_add(1);
    let pending = i32::from(ei().tx_pending);
    if pending <= 0 || pending > TX_BUFFERS {
        ext::assert_fail(ASSERT_TX_PENDING_RANGE, 0x26e);
    }
    let regs = ei().regs;
    ext::w16(regs + TX_WRITE_POINTER, ei().tx_put as u16);
    loop {
        let regs = ei().regs;
        let put = ei().tx_put as u16;
        if ext::r16(regs + TX_WRITE_POINTER) == put {
            break;
        }
        ext::w16(regs + TX_WRITE_POINTER, put);
    }
    0
}

/// The interface's output entry: put the Ethernet header on the packet (from a ready header or an
/// ARP lookup, by address family) and queue it. -1 for any other family.
pub extern "C" fn ec_output(_ifp: u32, m: u32, destination: u32) -> i32 {
    let mut dst = ext::Scratch::<6>::new();
    let ethertype;
    match u32::from(ext::r16(destination)) {
        AF_UNSPEC => {
            ext::memmove(destination + 2, dst.addr(), ADDRESS_BYTES);
            ethertype = ext::r16(destination + 2 + 0xc) as i16;
        }
        AF_INET => {
            let mut ip = ext::Scratch::<4>::new();
            ext::w32(ip.addr(), ext::r32(destination + 4));
            ext::net_arp_resolve(ifp(), ip.addr(), dst.addr());
            ethertype = ETHERTYPE_IP as i16;
        }
        _ => {
            ext::net_free(m);
            return -1;
        }
    }
    let mut offset = ext::r32(m + MBUF_OFFSET);
    if offset < ETHER_HEADER {
        ext::assert_fail(ASSERT_HEADER_ROOM, 0x296);
        offset = ext::r32(m + MBUF_OFFSET);
    }
    if offset < ETHER_HEADER {
        ext::net_free(m);
        return -1;
    }
    let length = ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32;
    let start = offset - ETHER_HEADER;
    ext::w32(m + MBUF_OFFSET, start);
    ext::w16(m + MBUF_LENGTH, length.wrapping_add(ETHER_HEADER) as u16);
    let header = m + start + MBUF_DATA;
    ext::w16(header + 0xc, ethertype as u16);
    ext::memmove(dst.addr(), header, ADDRESS_BYTES);
    ext::copy_station_address(header + ADDRESS_BYTES, &ei().address);
    tx_queue(m)
}

/// The interface's ioctl entry, given the request block: only the reset command is known.
pub extern "C" fn ec_control(iob: u32) -> u32 {
    if debug() != 0 {
        ext::print2(MSG_IOCTL, iob, ext::r32(iob + IOB_COMMAND));
    }
    if ext::r32(iob + IOB_COMMAND) == IOCTL_RESET {
        ec_reset_interface();
        0
    } else {
        ext::w32(iob + IOB_STATUS, IOB_STATUS_INVALID);
        IOB_STATUS_INVALID
    }
}

/// Hand a received frame to the network stack by its ethertype after cutting its header off:
/// IP and ARP to their input routines, anything else freed.
pub fn rx_deliver(m: u32) {
    let offset = ext::r32(m + MBUF_OFFSET);
    let length = ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32;
    ext::w32(m + MBUF_OFFSET, offset.wrapping_add(ETHER_HEADER));
    ext::w16(m + MBUF_LENGTH, length.wrapping_sub(ETHER_HEADER) as u16);
    let ethertype = u32::from(ext::r16(m + offset + MBUF_DATA + 0xc));
    match ethertype {
        ETHERTYPE_IP => ext::net_ip_input(ifp(), m),
        ETHERTYPE_ARP => ext::net_arp_input(ifp(), m),
        _ => ext::net_free(m),
    }
}

/// Take one finished receive buffer, passing a good frame up and describing a bad one under VERBOSE.
/// 1 when a buffer was taken (call again), 0 when the next is still the controller's.
pub fn rx_reap() -> u32 {
    let e = ei();
    let buffer = e.rx_buf[usize::from(e.rx_next) % RX_BUFFERS as usize];
    let status = ext::r64(buffer);
    if status & STATUS_DONE == 0 {
        return 0;
    }
    let mut length = (status as u32 & STATUS_LENGTH_MASK) as i32;
    if length > RX_LENGTH_MAX {
        length = RX_LENGTH_MAX;
    }
    if length < RX_LENGTH_MIN {
        length = RX_LENGTH_MIN;
    }
    length -= RX_CRC_BYTES;
    if debug() >= 2 {
        ext::print64(MSG_RCV_STATUS, ext::r64(buffer));
    }
    let mut m = 0;
    if status as u32 & RX_ERROR == 0 {
        m = ext::net_alloc(0, 0);
        if m != 0 {
            ext::w16(m + MBUF_LENGTH, length as u16);
            ext::w32(m + MBUF_OFFSET, MBUF_RX_OFFSET);
            ext::memmove(buffer + RX_DATA_OFFSET, m + MBUF_RX_COPY_OFFSET, ext::r16(m + MBUF_LENGTH) as i16 as i32 as u32);
        }
    } else {
        if verbose() {
            ext::print1(MSG_RX_ERROR, length as u32);
        }
        print_flags(status as u32, &RX_FLAG_NAMES);
    }
    ext::w64(buffer, 0);
    let regs = ei().regs;
    ext::w32(regs + RX_FIFO, buffer & TX_PHYS_MASK);
    let e = ei();
    e.rx_next = (e.rx_next.wrapping_add(1)) & 0x1f;
    if m != 0 {
        rx_deliver(m);
    }
    1
}

/// Drain finished transmits, then received frames, once at a time; a call from inside does nothing.
pub extern "C" fn ec_poll(_unused: u32) -> u32 {
    if *IN_POLL.get() == 0 {
        *IN_POLL.get() = 1;
        while tx_reap() != 0 {}
        while rx_reap() != 0 {}
        *IN_POLL.get() = 0;
    }
    0
}

/// Open the interface for the request block `iob`; the first open brings the controller up, later
/// ones only count. Status 8 in the block and as the result when it will not come up.
pub fn mace_ec_open(iob: u32) -> u32 {
    if debug() != 0 {
        ext::print1(MSG_OPEN, iob);
    }
    ext::w16(ext::r32(iob + IOB_PRIVATE) + PRIVATE_FLAGS, 0xffff);
    ext::w32(ext::r32(iob + IOB_PRIVATE) + PRIVATE_INTERFACE, ifp());
    if ei().flags & IFF_ANY_UP != 0 {
        ei().open_count = ei().open_count.wrapping_add(1);
        return 0;
    }
    ext::get_eaddr_into(&mut ei().address);
    if ei().address[0] != STATION_ADDRESS_FIRST_BYTE {
        ext::assert_fail(ASSERT_STATION_ADDRESS, 0x344);
    }
    if controller_up() < 0 {
        ext::w32(iob + IOB_STATUS, IOB_STATUS_NO_DEVICE);
        return IOB_STATUS_NO_DEVICE;
    }
    let e = ei();
    e.unit = 0;
    e.mtu = ETHER_MTU as i16;
    e.output = ext::code_addr(ec_output as *const ());
    e.ioctl = ext::code_addr(ec_control as *const ());
    e.poll = ext::code_addr(ec_poll as *const ());
    e.flags = IFF_UP_BROADCAST_RUNNING;
    e.open_count = e.open_count.wrapping_add(1);
    0
}

/// Close one open of the interface; the last stops the receiver, gives pending transmits six
/// seconds to drain by polling, and resets the chip.
pub fn mace_ec_close() {
    let start = ext::relative_time();
    ei().open_count = ei().open_count.wrapping_sub(1);
    if ei().open_count != 0 {
        return;
    }
    let regs = ei().regs;
    let dma = ext::r32(regs + DMA_CONTROL);
    ext::w32(regs + DMA_CONTROL, dma & !DMA_RX_ENABLE);
    let drained = |e: &Ei| ext::r16(e.regs + TX_WRITE_POINTER) == e.tx_reap as u16;
    if !drained(ei()) {
        loop {
            if ext::relative_time().wrapping_sub(start) >= CLOSE_DRAIN_SECONDS {
                break;
            }
            ec_poll(0);
            if drained(ei()) {
                break;
            }
        }
    }
    ec_reset_interface();
    ei().flags &= IFF_CLEAR_ON_CLOSE;
    if debug() != 0 {
        ext::print0(MSG_CLOSE);
    }
}

/// Always 0.
pub fn selftest_empty_first() -> i32 {
    0
}

/// The receive FIFO self-test: 16 words in, then read back four at a time against the level byte.
/// -1 on the first mismatch; stock reads back a different pattern than it wrote.
pub fn rx_fifo_selftest() -> i32 {
    const PATTERN: u32 = 0x55555;
    let fifo = MACE_EC_BASE + RX_FIFO;
    let word = |x: u32| (x ^ PATTERN) << 12;
    let mut count = 0;
    let mut step = 0;
    loop {
        ext::w32(fifo, word(step));
        count += 1;
        if count != u32::from(ext::r8(MACE_EC_BASE + RX_FIFO_COUNT)) {
            return -1;
        }
        let more = count < 0x10;
        step += 0x17;
        if !more {
            break;
        }
    }
    let level = MACE_EC_BASE + RX_FIFO_LEVEL;
    let mut n = 0;
    while n != 0x10 {
        if n != u32::from(ext::r8(level)) {
            return -1;
        }
        let base = n * 0x2f;
        for (k, add) in [(0u32, 0u32), (1, 0x2f), (2, 0x5e), (3, 0x8d)] {
            if k != 0 && n + k != u32::from(ext::r8(level)) {
                return -1;
            }
            if word(base + add) != ext::r32(fifo) {
                return -1;
            }
        }
        n += 4;
    }
    if ext::r8(level) == 0x10 { 0 } else { -1 }
}

/// Always 0.
pub fn selftest_empty_last() -> i32 {
    0
}

/// Self-test: bit 0..3 of the result for the failing step (the first and last are empty in stock).
pub fn mace_ec_test() -> u32 {
    let mut failed = 0;
    if debug() != 0 {
        ext::print0(MSG_TEST);
    }
    ext::w32(MACE_EC_BASE + MAC_CONTROL, 0);
    if selftest_empty_first() < 0 {
        failed = 1;
    }
    if rx_fifo_selftest() < 0 {
        failed |= 2;
    }
    if ec_mdio_probe(MACE_EC_BASE) < 0 {
        failed |= 4;
    }
    if selftest_empty_last() < 0 {
        failed |= 8;
    }
    ext::w32(MACE_EC_BASE + MAC_CONTROL, 1);
    failed
}

/// The interface's address as the network stack holds it.
pub fn ifp() -> u32 {
    ext::interface_address(*EI_PTR.get())
}

// The module map's names for routines that have a better one here.
pub use {
    ec_control as ec_ioctl_0087d0, ec_output as ec_ioctl, latch_mac_revision as ec_helper_a, mdio_update as mace_ec_fn_007650,
    mdio_write as mace_ec_fn_0075b4, phy_set_up as mace_ec_fn_007834, probe_phy as ec_helper_b,
    controller_up as mace_ec_fn_007c2c, rx_deliver as mace_ec_fn_008838, rx_fifo_selftest as mace_ec_fn_009330,
    rx_reap as mace_ec_fn_0088ec, selftest_empty_first as mace_ec_fn_009328, selftest_empty_last as mace_ec_fn_0094c0,
    tx_queue as mace_ec_fn_0083a8, tx_reap as mace_ec_fn_00803c, ec_poll as mace_ec_fn_008cd4,
    unit_status as mace_ec_fn_009010,
};

#[cfg(not(test))]
mod ext {
    use super::{Component, Ei, SOURCE_FILE};

    pub use crate::hw::{r8, r32, r64, w8, w32, w64};

    pub fn r16(a: u32) -> u16 {
        crate::be::Be::be(unsafe { core::ptr::read_volatile(a as *const u16) })
    }

    pub fn w16(a: u32, v: u16) {
        unsafe { core::ptr::write_volatile(a as *mut u16, crate::be::Be::be(v)) }
    }

    pub fn delay_us(us: u32) {
        crate::hw_primitives::delay_us_second_copy(us);
    }

    pub fn relative_time() -> u32 {
        crate::cpu_clock::GetRelativeTime()
    }

    pub fn debug_level() -> i32 {
        *crate::env_core::ENV_DEBUG.get() as i32
    }

    pub fn verbose() -> bool {
        *crate::env_core::ENV_VERBOSE.get() != 0
    }

    pub fn get_tile() -> u32 {
        crate::dma_tile_pool::dma_tile_pool_fn_002bac()
    }

    pub fn memmove(src: u32, dst: u32, n: u32) {
        crate::libc_string_mem::memmove(src as *const u8, dst as *mut u8, n);
    }

    pub fn memset_zero(dst: u32, n: u32) {
        crate::libc_string_mem::memset_zero(dst as *mut u8, n as i32);
    }

    pub fn clear_interface(ei: *mut Ei) {
        crate::libc_string_mem::memset_zero(ei as *mut u8, core::mem::size_of::<Ei>() as i32);
    }

    pub fn copy_station_address(dst: u32, src: &[u8; 6]) {
        memmove(src.as_ptr() as usize as u32, dst, 6);
    }

    pub fn strlen(s: *mut u8) -> u32 {
        crate::libc_string_mem::strlen_046cc4(s)
    }

    pub fn format_unknown_name(buffer: *mut u8, format: *mut u8, id: u32) {
        unsafe { crate::libc_stdio::sprintf(buffer, format, id) };
    }

    pub fn getenv(name: &'static [u8]) -> u32 {
        crate::env_core::getenv(name.as_ptr()) as usize as u32
    }

    pub fn static_addr(s: &'static [u8]) -> u32 {
        s.as_ptr() as usize as u32
    }

    pub fn code_addr(f: *const ()) -> u32 {
        f as usize as u32
    }

    pub fn print0(fmt: &'static [u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) };
    }

    pub fn print1(fmt: &'static [u8], a: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a) };
    }

    pub fn print2(fmt: &'static [u8], a: u32, b: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a, b) };
    }

    pub fn print64(fmt: &'static [u8], v: u64) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), v) };
    }

    pub fn assert_fail(expr: &'static [u8], line: u32) {
        crate::assert_panic::assert_fail(expr.as_ptr(), SOURCE_FILE.as_ptr(), line);
    }

    pub fn io_sync() {
        crate::hw_primitives::io_sync_stub();
    }

    pub fn get_eaddr(out: u32) {
        crate::ds2502_onewire::ds2502_get_eaddr_thunk(out as *mut u8);
    }

    pub fn get_eaddr_into(out: &mut [u8; 6]) {
        crate::ds2502_onewire::ds2502_get_eaddr_thunk(out.as_mut_ptr());
    }

    pub fn interface_address(ei: *mut Ei) -> u32 {
        ei as usize as u32
    }

    pub fn add_child(parent: u32, component: &Component, data: u32) -> u32 {
        crate::config_tree_core::add_struct_child(parent, component as *const Component as *const u32, data)
    }

    pub fn set_net_driver_key(node: u32) {
        crate::config_tree_core::set_component_key(node, crate::net_stack::net_driver_dispatch as *const () as usize as u32);
    }

    pub fn net_free(m: u32) {
        crate::net_stack::mbuf_free(m);
    }

    pub fn net_alloc(_a: u32, _b: u32) -> u32 {
        crate::net_stack::mbuf_alloc()
    }

    pub fn net_ip_input(ifp: u32, m: u32) {
        crate::net_stack::ip_input(ifp, m);
    }

    pub fn net_arp_input(ifp: u32, m: u32) {
        crate::net_stack::arp_input(ifp, m);
    }

    pub fn net_arp_resolve(ifp: u32, ip: u32, out: u32) {
        crate::net_stack::arp_resolve(ifp, ip, out);
    }

    /// A doubleword-aligned buffer on the stack, addressed as a number like the memory it stands for.
    #[repr(align(8))]
    pub struct Scratch<const N: usize>([u8; N]);

    impl<const N: usize> Scratch<N> {
        pub fn new() -> Self {
            Self([0; N])
        }

        pub fn addr(&mut self) -> u32 {
            self.0.as_mut_ptr() as usize as u32
        }
    }
}

#[cfg(test)]
mod ext {
    use super::{Component, Ei};
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};

    pub const INTERFACE: u32 = 0x8106_0100;
    const DEVICE: core::ops::Range<u32> = 0xbf28_0000..0xbf28_0200;
    const ENV_TEXT: u32 = 0x8060_0000;
    const STACK: u32 = 0x8078_0000;

    /// Simulated RAM, the chip's scripted register reads, the scripted library answers and the log of
    /// every request the driver makes of them.
    #[derive(Default)]
    pub struct World {
        pub mem: HashMap<u32, u8>,
        pub log: Vec<String>,
        pub regs: HashMap<u32, VecDeque<u64>>,
        pub time: VecDeque<u32>,
        pub tile: VecDeque<u32>,
        pub alloc: VecDeque<u32>,
        pub addchild: VecDeque<u32>,
        pub getenv: Option<Vec<u8>>,
        pub debug: i32,
        pub verbose: bool,
        pub eaddr: [u8; 6],
        pub arp: [u8; 6],
        stack: u32,
    }

    thread_local!(pub static W: RefCell<World> = RefCell::new(World::default()));

    pub fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
        W.with(|w| f(&mut w.borrow_mut()))
    }

    pub fn reset() {
        with(|w| *w = World { stack: STACK, ..World::default() });
    }

    /// The next scripted value; the last one repeats.
    fn pop<T: Copy + Default>(q: &mut VecDeque<T>) -> T {
        if q.len() > 1 { q.pop_front().unwrap() } else { q.front().copied().unwrap_or_default() }
    }

    fn scripted(name: &str, q: fn(&mut World) -> &mut VecDeque<u32>) -> u32 {
        with(|w| {
            let v = pop(q(w));
            w.log.push(format!("{name} 0x{v:x}"));
            v
        })
    }

    pub fn read_bytes(a: u32, n: u32) -> Vec<u8> {
        with(|w| (0..n).map(|i| w.mem.get(&(a + i)).copied().unwrap_or(0)).collect())
    }

    pub fn write_bytes(a: u32, b: &[u8]) {
        with(|w| b.iter().enumerate().for_each(|(i, &x)| {
            w.mem.insert(a + i as u32, x);
        }));
    }

    fn cstr(a: u32) -> String {
        let mut s = String::new();
        let mut a = a;
        loop {
            let c = read_bytes(a, 1)[0];
            if c == 0 {
                return s;
            }
            s.push(c as char);
            a += 1;
        }
    }

    fn read(a: u32, n: u32) -> u64 {
        if DEVICE.contains(&a) {
            return with(|w| {
                let v = pop(w.regs.entry(a).or_default()) & (u64::MAX >> (64 - 8 * n));
                w.log.push(format!("rd 0x{a:x} {n} 0x{v:x}"));
                v
            });
        }
        read_bytes(a, n).iter().fold(0, |v, &b| v << 8 | u64::from(b))
    }

    fn write(a: u32, n: u32, v: u64) {
        let v = v & (u64::MAX >> (64 - 8 * n));
        if DEVICE.contains(&a) {
            return with(|w| w.log.push(format!("wr 0x{a:x} {n} 0x{v:x}")));
        }
        write_bytes(a, &v.to_be_bytes()[8 - n as usize..]);
    }

    pub fn r8(a: u32) -> u8 {
        read(a, 1) as u8
    }
    pub fn r16(a: u32) -> u16 {
        read(a, 2) as u16
    }
    pub fn r32(a: u32) -> u32 {
        read(a, 4) as u32
    }
    pub fn r64(a: u32) -> u64 {
        read(a, 8)
    }
    pub fn w16(a: u32, v: u16) {
        write(a, 2, v.into());
    }
    pub fn w8(a: u32, v: u8) {
        write(a, 1, v.into());
    }
    pub fn w32(a: u32, v: u32) {
        write(a, 4, v.into());
    }
    pub fn w64(a: u32, v: u64) {
        write(a, 8, v);
    }

    fn log(s: String) {
        with(|w| w.log.push(s));
    }

    pub fn delay_us(us: u32) {
        log(format!("delay {us}"));
    }

    pub fn relative_time() -> u32 {
        scripted("time", |w| &mut w.time)
    }

    pub fn debug_level() -> i32 {
        with(|w| w.debug)
    }

    pub fn verbose() -> bool {
        with(|w| w.verbose)
    }

    pub fn get_tile() -> u32 {
        scripted("tile", |w| &mut w.tile)
    }

    pub fn memmove(src: u32, dst: u32, n: u32) {
        let b = read_bytes(src, n);
        write_bytes(dst, &b);
    }

    pub fn memset_zero(dst: u32, n: u32) {
        write_bytes(dst, &vec![0; n as usize]);
    }

    pub fn clear_interface(ei: *mut Ei) {
        unsafe { core::ptr::write_bytes(ei, 0, 1) };
    }

    pub fn copy_station_address(dst: u32, src: &[u8; 6]) {
        write_bytes(dst, src);
    }

    pub fn strlen(s: *mut u8) -> u32 {
        unsafe { core::ffi::CStr::from_ptr(s.cast()) }.to_bytes().len() as u32
    }

    /// What SGI's formatter leaves in the buffer for "%07x-0": ten bytes over the format's own first two.
    pub fn format_unknown_name(buffer: *mut u8, _format: *mut u8, id: u32) {
        let text = format!("{id:07x}-0\0");
        unsafe { core::ptr::copy_nonoverlapping(text.as_ptr(), buffer, text.len()) };
    }

    pub fn getenv(name: &'static [u8]) -> u32 {
        log(format!("getenv {}", String::from_utf8_lossy(&name[..name.len() - 1])));
        match with(|w| w.getenv.clone()) {
            None => 0,
            Some(mut v) => {
                v.extend([0; 5]);
                write_bytes(ENV_TEXT, &v);
                ENV_TEXT
            }
        }
    }

    /// Where the stock image keeps the strings the peripheral's configuration data names.
    pub fn static_addr(s: &'static [u8]) -> u32 {
        let a = match s {
            b"net\0" => 0x8104_a414,
            b"SGI-MH\0" => 0x8104_a418,
            b"MACE-EC\0" => 0x8104_a420,
            _ => panic!("no address for {s:?}"),
        };
        write_bytes(a, s);
        a
    }

    pub fn code_addr(f: *const ()) -> u32 {
        [
            (super::ec_output as *const (), 0x8100_8658),
            (super::ec_control as *const (), 0x8100_87d0),
            (super::ec_poll as *const (), 0x8100_8cd4),
        ]
        .iter()
        .find(|(p, _)| *p == f)
        .map_or(0, |&(_, a)| a)
    }

    fn escape(fmt: &[u8]) -> String {
        let s = String::from_utf8_lossy(&fmt[..fmt.len() - 1]).into_owned();
        s.replace('\\', "\\\\").replace('\n', "\\n").replace(' ', "\\x20")
    }

    fn print(fmt: &'static [u8], args: &[u64]) {
        let list: String = args.iter().map(|a| format!(" 0x{a:x}")).collect();
        log(format!("printf {}{}", escape(fmt), list).trim_end().to_string());
    }

    pub fn print0(fmt: &'static [u8]) {
        print(fmt, &[]);
    }
    pub fn print1(fmt: &'static [u8], a: u32) {
        print(fmt, &[a.into()]);
    }
    pub fn print2(fmt: &'static [u8], a: u32, b: u32) {
        print(fmt, &[a.into(), b.into()]);
    }
    pub fn print64(fmt: &'static [u8], v: u64) {
        print(fmt, &[v]);
    }

    pub fn assert_fail(expr: &'static [u8], line: u32) {
        log(format!("assert {} 0x{line:x}", escape(expr)));
    }

    pub fn io_sync() {
        log("io_sync".into());
    }

    pub fn get_eaddr(out: u32) {
        log("eaddr".into());
        let a = with(|w| w.eaddr);
        write_bytes(out, &a);
    }

    pub fn get_eaddr_into(out: &mut [u8; 6]) {
        log("eaddr".into());
        *out = with(|w| w.eaddr);
    }

    pub fn interface_address(_ei: *mut Ei) -> u32 {
        INTERFACE
    }

    pub fn add_child(parent: u32, c: &Component, data: u32) -> u32 {
        let ident = if c.identifier.is_null() {
            "-".to_string()
        } else {
            unsafe { core::ffi::CStr::from_ptr(c.identifier.cast()) }.to_string_lossy().into_owned()
        };
        let mut text = format!(
            "addchild 0x{parent:x} class={} type={} flags=0x{:x} ver={} rev={} key={} aff={} cfg=0x{:x} idlen={} id={ident}",
            c.class, c.kind, c.flags, c.version, c.revision, c.key, c.affinity, c.config_size, c.id_length
        );
        if data != 0 {
            let raw = read_bytes(data, 0x4c);
            let strs: Vec<String> = (1..4).map(|i| cstr(u32::from_be_bytes(raw[4 * i..4 * i + 4].try_into().unwrap()))).collect();
            let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
            text += &format!(" data={}|{}|{}", hex(&raw[..4]), strs.join(","), hex(&raw[16..]));
        }
        log(text);
        scripted("addchild_result", |w| &mut w.addchild)
    }

    pub fn set_net_driver_key(node: u32) {
        log(format!("setkey 0x{node:x}"));
    }

    pub fn net_free(m: u32) {
        log(format!("free 0x{m:x}"));
    }

    pub fn net_alloc(_a: u32, _b: u32) -> u32 {
        scripted("alloc", |w| &mut w.alloc)
    }

    pub fn net_ip_input(ifp: u32, m: u32) {
        log(format!("ip 0x{ifp:x} 0x{m:x}"));
    }

    pub fn net_arp_input(ifp: u32, m: u32) {
        log(format!("arp_in 0x{ifp:x} 0x{m:x}"));
    }

    pub fn net_arp_resolve(ifp: u32, ip: u32, out: u32) {
        let ip: String = read_bytes(ip, 4).iter().map(|b| format!("{b:02x}")).collect();
        log(format!("arp_res 0x{ifp:x} {ip}"));
        let mac = with(|w| w.arp);
        write_bytes(out, &mac);
    }

    /// A doubleword-aligned scratch area in the simulated RAM.
    pub struct Scratch<const N: usize>(u32);

    impl<const N: usize> Scratch<N> {
        pub fn new() -> Self {
            Self(with(|w| {
                let a = w.stack;
                w.stack += (N as u32 + 7) & !7;
                a
            }))
        }

        pub fn addr(&mut self) -> u32 {
            self.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORDED: &str = include_str!("../tests/mace_ec_stock.txt");
    fn num(s: &str) -> u64 {
        u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    /// The interface's fields as (offset, bytes) in the order the recorder lists them.
    const FIELDS: [(usize, usize); 12] =
        [(0, 2), (2, 2), (4, 2), (0x28, 4), (0x2c, 4), (0x30, 4), (0x48, 6), (0x50, 1), (0x51, 1), (0x52, 2), (0x54, 2), (0x56, 2)];

    fn ei_fields() -> Vec<(usize, usize)> {
        let mut f = FIELDS.to_vec();
        f.extend((0..16).map(|i| (0x58 + 4 * i, 4)));
        f.push((0x98, 4));
        f.extend((0..16).map(|i| (0x9c + 4 * i, 4)));
        f.extend([(0xdc, 4), (0xe0, 4), (0xe4, 4)]);
        f
    }

    /// The interface as the recorder's big-endian image of its fields.
    fn ei_image() -> Vec<u8> {
        let e = ei();
        let mut b = vec![0u8; 0xe8];
        let put = |b: &mut Vec<u8>, off: usize, v: &[u8]| b[off..off + v.len()].copy_from_slice(v);
        put(&mut b, 0, &e.unit.to_be_bytes());
        put(&mut b, 2, &e.mtu.to_be_bytes());
        put(&mut b, 4, &e.flags.to_be_bytes());
        put(&mut b, 0x28, &e.output.to_be_bytes());
        put(&mut b, 0x2c, &e.ioctl.to_be_bytes());
        put(&mut b, 0x30, &e.poll.to_be_bytes());
        put(&mut b, 0x48, &e.address);
        b[0x50] = e.open_count;
        b[0x51] = e.rx_next;
        put(&mut b, 0x52, &e.tx_reap.to_be_bytes());
        put(&mut b, 0x54, &e.tx_put.to_be_bytes());
        put(&mut b, 0x56, &e.tx_pending.to_be_bytes());
        for i in 0..16 {
            put(&mut b, 0x58 + 4 * i, &e.tx_buf[i].to_be_bytes());
            put(&mut b, 0x9c + 4 * i, &e.rx_buf[i].to_be_bytes());
        }
        put(&mut b, 0x98, &e.tx_fifo.to_be_bytes());
        put(&mut b, 0xdc, &e.regs.to_be_bytes());
        put(&mut b, 0xe0, &e.pool.to_be_bytes());
        put(&mut b, 0xe4, &e.last_tx.to_be_bytes());
        b
    }

    fn set_ei(b: &[u8]) {
        let w = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap());
        let h = |o: usize| u16::from_be_bytes(b[o..o + 2].try_into().unwrap());
        let e = ei();
        *e = Ei::ZERO;
        e.unit = h(0) as i16;
        e.mtu = h(2) as i16;
        e.flags = h(4);
        e.output = w(0x28);
        e.ioctl = w(0x2c);
        e.poll = w(0x30);
        e.address.copy_from_slice(&b[0x48..0x4e]);
        e.open_count = b[0x50];
        e.rx_next = b[0x51];
        e.tx_reap = h(0x52) as i16;
        e.tx_put = h(0x54) as i16;
        e.tx_pending = h(0x56) as i16;
        for i in 0..16 {
            e.tx_buf[i] = w(0x58 + 4 * i);
            e.rx_buf[i] = w(0x9c + 4 * i);
        }
        e.tx_fifo = w(0x98);
        e.regs = w(0xdc);
        e.pool = w(0xe0);
        e.last_tx = w(0xe4);
    }

    fn statics() -> String {
        format!(
            "phy_addr=0x{:x} phy_id=0x{:x} phy_rev=0x{:x} mac_rev=0x{:x} in_poll=0x{:x}",
            *PHY_ADDR.get(), *PHY_ID.get(), *PHY_REVISION.get(), *MAC_REVISION.get(), *IN_POLL.get()
        )
    }

    fn text(p: *const u8) -> String {
        if p.is_null() { "-".into() } else { unsafe { core::ffi::CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned() }
    }

    /// Run the routine a case names, as the recorder did; the result when it has one.
    fn call(name: &str, a: &[u32]) -> Option<u32> {
        Some(match name {
            "reset" => {
                ec_reset_interface();
                return None;
            }
            "mdio_read" => ec_mdio_read(a[0], a[1]) as u32,
            "mdio_write" => mdio_write(a[0], a[1], a[2]) as u32,
            "mdio_update" => mdio_update(a[0], a[1], a[2], a[3]) as u32,
            "probe" => ec_mdio_probe(a[0]) as u32,
            "set_up" => phy_set_up(a[0]),
            "up" => controller_up() as u32,
            "tx_reap" => tx_reap(),
            "tx_queue" => tx_queue(a[0]) as u32,
            "output" => ec_output(a[0], a[1], a[2]) as u32,
            "control" => ec_control(a[0]),
            "deliver" => {
                rx_deliver(a[0]);
                return None;
            }
            "rx_reap" => rx_reap(),
            "poll" => ec_poll(a[0]),
            "open" => mace_ec_open(a[0]),
            "close" => {
                mace_ec_close();
                return None;
            }
            "init" => mace_ec_init(),
            "unit" => unit_status(a[0]) as u32,
            "helper_a" => {
                latch_mac_revision();
                return None;
            }
            "helper_b" => probe_phy() as u32,
            "name" => {
                ec_phy_name(a[0]);
                return None;
            }
            "build" => {
                ec_build_peripheral(a[0]);
                return None;
            }
            "install" => {
                mace_ec_install(a[0]);
                return None;
            }
            "t1" => selftest_empty_first() as u32,
            "selftest" => rx_fifo_selftest() as u32,
            "t4" => selftest_empty_last() as u32,
            "test" => mace_ec_test(),
            _ => panic!("no routine {name}"),
        })
    }

    fn reset_statics() {
        *PHY_ADDR.get() = PHY_NONE;
        *PHY_ID.get() = 0;
        *PHY_REVISION.get() = 0;
        *MAC_REVISION.get() = 0;
        *IN_POLL.get() = 0;
        *NAMES.get() = PHY_NAMES;
        *IDENTIFIER.get() = CONTROLLER_IDENTIFIER;
        *UNKNOWN_NAME.get() = UNKNOWN_PHY_BUFFER;
        PERIPHERAL.get().id_length = 0;
        PERIPHERAL.get().identifier = core::ptr::null();
        CONTROLLER.get().identifier = core::ptr::null();
        *EI_PTR.get() = EI.as_ptr();
    }

    /// Replays tests/record/mace_ec_stock.py's runs of the stock routines: requests in order, result,
    /// interface, watched memory and variables must all match.
    #[test]
    fn routines_make_the_requests_the_stock_ones_do() {
        let mut ran = 0;
        for case in RECORDED.split("\ncase ").skip(1) {
            let name = case.lines().next().unwrap().to_string();
            let (setup, rest) = case.split_once("\n=\n").unwrap();
            ext::reset();
            reset_statics();
            let mut func = ("", vec![]);
            let mut watches = vec![];
            for line in setup.lines().skip(1) {
                let f: Vec<&str> = line.split(' ').collect();
                match f[0] {
                    "fn" => func = (f[1], f[2..].iter().filter(|s| !s.is_empty()).map(|s| num(s) as u32).collect()),
                    "st" => {
                        for kv in &f[1..] {
                            let (k, v) = kv.split_once('=').unwrap();
                            let v = num(v);
                            match k {
                                "phy_addr" => *PHY_ADDR.get() = v as u8,
                                "phy_id" => *PHY_ID.get() = v as u32,
                                "phy_rev" => *PHY_REVISION.get() = v as u8,
                                "mac_rev" => *MAC_REVISION.get() = v as u8,
                                "in_poll" => *IN_POLL.get() = v as u32,
                                "debug" => ext::with(|w| w.debug = v as i32),
                                "verbose" => ext::with(|w| w.verbose = v != 0),
                                _ => panic!("{k}"),
                            }
                        }
                    }
                    "ei" => set_ei(&unhex(f[1])),
                    "rd" => ext::with(|w| {
                        w.regs.insert(num(f[1]) as u32, f[2..].iter().map(|v| num(v)).collect());
                    }),
                    "time" => ext::with(|w| w.time = f[1..].iter().map(|v| num(v) as u32).collect()),
                    "tile" => ext::with(|w| w.tile = f[1..].iter().map(|v| num(v) as u32).collect()),
                    "alloc" => ext::with(|w| w.alloc = f[1..].iter().map(|v| num(v) as u32).collect()),
                    "addchild" => ext::with(|w| w.addchild = f[1..].iter().map(|v| num(v) as u32).collect()),
                    "getenv" => ext::with(|w| w.getenv = Some(f[1].as_bytes().to_vec())),
                    "eaddr" => ext::with(|w| w.eaddr = unhex(f[1]).try_into().unwrap()),
                    "arp" => ext::with(|w| w.arp = unhex(f[1]).try_into().unwrap()),
                    "mem" => ext::write_bytes(num(f[1]) as u32, &num(f[3]).to_be_bytes()[8 - f[2].parse::<usize>().unwrap()..]),
                    "bytes" => ext::write_bytes(num(f[1]) as u32, &unhex(f[2])),
                    "watch" => watches.push((num(f[1]) as u32, f[2].parse().unwrap())),
                    _ => panic!("{name}: {line}"),
                }
            }
            let result = call(func.0, &func.1);
            let log: Vec<String> = ext::with(|w| std::mem::take(&mut w.log));
            let expected: Vec<&str> = rest.lines().filter_map(|l| l.strip_prefix("ev ")).collect();
            assert_eq!(log.iter().map(String::as_str).collect::<Vec<_>>(), expected, "{name}: requests");
            let mut dumps = vec![];
            for line in rest.lines() {
                let f: Vec<&str> = line.split(' ').collect();
                match f[0] {
                    "ret" => assert_eq!(u64::from(result.unwrap()), num(f[1]), "{name}: result"),
                    "ei" => assert_eq!(unhex(f[1]), ei_image(), "{name}: interface"),
                    "sts" => assert_eq!(statics(), f[1..].join(" "), "{name}: variables"),
                    "periph" => {
                        let p = PERIPHERAL.get();
                        assert_eq!(format!("idlen={} id={}", p.id_length, text(p.identifier)), f[1..].join(" "), "{name}: peripheral");
                    }
                    "ctrl" => assert_eq!(text(IDENTIFIER.get().as_ptr()), f[1..].join(" "), "{name}: controller identifier"),
                    "dump" => dumps.push((num(f[1]) as u32, f[3])),
                    _ => {}
                }
            }
            for ((addr, n), (_, hex)) in watches.iter().zip(&dumps) {
                let got: String = ext::read_bytes(*addr, *n).iter().map(|b| format!("{b:02x}")).collect();
                assert_eq!(got, *hex, "{name}: memory at {addr:#x}");
            }
            ran += 1;
        }
        assert!(ran > 100);
    }

    #[test]
    fn interface_layout_is_the_network_stacks() {
        use core::mem::offset_of;
        assert_eq!(core::mem::size_of::<Ei>(), 0xe8);
        assert_eq!(offset_of!(Ei, output), 0x28);
        assert_eq!(offset_of!(Ei, address), 0x48);
        assert_eq!(offset_of!(Ei, open_count), 0x50);
        assert_eq!(offset_of!(Ei, tx_buf), 0x58);
        assert_eq!(offset_of!(Ei, rx_buf), 0x9c);
        assert_eq!(offset_of!(Ei, last_tx), 0xe4);
        assert_eq!(ei_fields().len(), 12 + 16 + 1 + 16 + 3);
    }
}
