//! The Origin 350's front-end (an IP53 board on the IP35 software platform): one PIC at widget 15 in place of the Origin 300's
//! two XBridges, the IO9's IOC4 on its head 0 as the console, its ISP12160 behind head 0 as the disk. A Tezro's two- and
//! four-processor board has a second PIC at widget 11, which the stage uses only when widget 11 answers as one. The PIC's
//! little-endian mode is rule R of the IP35 design, an approximation.
use super::*;
use pic::window::{Space, Windows};
use pic::{Config, Head};

/// The IOC4's INTA pin.
pub const IOC4_PIN: u32 = pic::irq::pin_of(ioc4::DEVICE, 0) as u32;
use pic::cfg::{IOC4_BAR0, ISP12160_BAR1};

/// The resource list of the SerialController node for the IOC4's UART 1, which `ioc4ser` takes: a memory port at its bus address
/// and the interrupt with the bus level the HAL translates (the INTA pin plus one). Returns the bytes used.
pub fn uart_node(out: &mut [u8; 40]) -> usize {
    let level = IOC4_PIN + 1;
    resource_list(out, &[(1, [IOC4_BAR0 + ioc4::uart(1) as u32, 0, ioc4::uart::PORT_LEN]), (2, [level, level, 0])], &[])
}
const BAUD: u32 = 9600;
/// The VPro's crossbar port, which cannot be the Bedrock's; zero without the board.
#[cfg(feature = "vpro")]
const VPRO_PORT: u32 = VPRO_WIDGET as u32;
#[cfg(not(feature = "vpro"))]
const VPRO_PORT: u32 = 0;
/// The pipe's widget part and manufacturer (kona crates/kona-defs, the XG widget identification word).
const XG_PART: u32 = 0xc102;
const XG_MANUFACTURER: u32 = 0x2aa;

/// What `setup` found, kept for `report`: zero is a bring-up that worked. All zero, so it lives in `.bss`.
struct State {
    uart: u32,
    /// Whether widget 11 answered as a PIC; its heads are buses 2 and 3.
    second: bool,
    err: [u8; BUSES],
    raw: [u64; BUSES],
    id: [u32; BUSES],
    speed: [u8; BUSES],
    pcix: [bool; BUSES],
    /// The second PIC's occupied-device masks, filled by `probe`.
    second_present: [u8; 2],
    /// A PCI-to-PCI bridge `probe` found on head 0: its device (0: none) and the mask of devices that answered behind it.
    bridge: u8,
    behind_present: u16,
    /// Per head, the functions 1 to 7 that answered, byte n for device n + 1 (`pic::block::Block::functions`).
    functions: [u32; BUSES],
}

/// PCI buses of the most PICs a board has.
const BUSES: usize = pic::pics::MAX * pic::HEADS as usize;

/// Head 0's window table, shared by the console and the disk so the two never aim one window at both. Zeroed, not an `Option` table,
/// since the image has no initialised data.
static WINDOWS: Global<core::mem::MaybeUninit<Windows>> = Global::new(core::mem::MaybeUninit::zeroed());

static STATE: Global<State> =
    Global::new(State { uart: 0, second: false, err: [0; BUSES], raw: [0; BUSES], id: [0; BUSES], speed: [0; BUSES], pcix: [false; BUSES], second_present: [0; 2], bridge: 0, behind_present: 0, functions: [0; BUSES] });

/// The console's UART, through head 0's window; the register lane is `reg`'s.
pub fn uart() -> u32 {
    STATE.m().uart
}

fn va(pa: u64) -> u32 {
    io_va(pa as u32)
}

/// The PICs this board has: the first at widget 15, and the second if widget 11 answered as one.
fn pics() -> pic::Pics {
    pic::Pics::new(pic::WIDGET, STATE.m().second.then_some(pic::SECOND_WIDGET))
}

/// The second PIC for the platform block: its widget and the occupied-device masks of its heads.
pub fn second() -> Option<pic::block::Second> {
    let st = STATE.m();
    st.second.then_some(pic::block::Second { widget: pic::SECOND_WIDGET, present: st.second_present })
}

/// The bridge on head 0 and the bus behind it, for the platform block; `None` when `probe` found no bridge or nothing behind it.
pub fn behind() -> Option<pic::behind::Behind> {
    let st = STATE.m();
    pic::behind::Behind::new(st.bridge, pic::behind::SECONDARY_BUS, st.behind_present)
}

/// The functions `probe` saw answer, for the platform block: the HAL reads no function the stage did not.
pub fn functions() -> [u32; 4] {
    STATE.m().functions
}

/// Whether `widget` answers with a PIC's identity word (in either byte order). An empty widget reads zero or takes a bus error.
fn answers_as_pic(widget: u8) -> bool {
    let base = pic::Head::new(widget, 0).base() as u32;
    guarded_read64(io_va(base)).is_some_and(|raw| pic::Id::identify(raw).is_some())
}

/// Brings both heads to little-endian system mode and sets up the IOC4's UART 0, the one thing the stage can print on.
pub fn setup() {
    unsafe {
        map_io_pair(0, VA_HEAD_E, HEAD_E_PHYS, HEAD_F_PHYS);
        map_io_pair(1, VA_HUB, HUB_PHYS, 0);
        map_io_pair(2, VA_SECOND, SECOND_PHYS, 0);
        #[cfg(feature = "vpro")]
        map_io_pair(3, VA_VPRO, VPRO_PHYS, 0);
        map_io_pair(4, VA_IR4, IR4_PHYS, 0);
        map_io_pair(6, VA_XBOW, 0, 0);
    }
    let (st, mut bus) = (STATE.m(), Bus);
    st.second = answers_as_pic(pic::SECOND_WIDGET);
    read_bedrock_widget(&[pic::WIDGET as u32, if st.second { pic::SECOND_WIDGET as u32 } else { 0 }, VPRO_PORT]);
    // no usable widget: `boot` stops and says so before the heads' state matters
    if !BEDROCK.m().1 {
        return;
    }
    let pics = pics();
    for n in 0..pics.buses() {
        let c = Config { bus: n, bedrock_widget: bedrock_widget() as u8, dma_offset: 0 };
        let n = n as usize;
        match pics.head(n as u8).unwrap().bring_up(&mut bus, &c) {
            Ok(i) => {
                st.id[n as usize] = i.id.0;
                st.speed[n as usize] = i.speed;
                st.pcix[n as usize] = i.mode == pic::BusMode::PciX;
            }
            Err(pic::Error::NotAPic(v)) => (st.err[n as usize], st.raw[n as usize]) = (1, v),
            Err(pic::Error::ControlReadback(v)) => (st.err[n as usize], st.raw[n as usize]) = (2, v),
            Err(pic::Error::BigEndian(_) | pic::Error::DirectMap(_)) => st.err[n as usize] = 3,
        }
    }
    // the console is worth trying whatever else failed, so the failure can be printed
    if st.err[0] == 1 {
        return;
    }
    let h0 = Head::new(pic::WIDGET, 0);
    h0.cfg_write32(&mut bus, ioc4::DEVICE, 0, 0x10, IOC4_BAR0);
    h0.cfg_write32(&mut bus, ioc4::DEVICE, 0, 0x04, 0x6);
    let Some(pa) = WINDOWS.m().write(Windows::new(h0)).physical(&mut bus, IOC4_BAR0, Space::Memory) else { return };
    let clock = if st.speed[0] == 0 { 33_333_333 } else { 66_666_667 };
    ioc4::set_baud(&mut bus, pa + ioc4::UART_0, clock, BAUD);
    st.uart = va(pa + ioc4::UART_0);
}

/// Prints what the heads came up as; a head that is not a little-endian PIC stops the stage, since the HAL would bug-check on it.
pub fn report() {
    let st = STATE.m();
    let mut bad = false;
    for n in 0..pics().buses() as usize {
        match st.err[n] {
            0 => arcfw::p!(
                "PIC head {}: id {:#010x}, {}, bus speed code {}, little-endian\n",
                n, st.id[n], if st.pcix[n] { "PCI-X" } else { "PCI" }, st.speed[n]
            ),
            e => {
                arcfw::p!("PIC head {}: bring-up failed ({}, {:#x})\n", n, ["", "not a PIC", "control read-back", "still big-endian"][e as usize], st.raw[n]);
                bad = true;
            }
        }
    }
    arcfw::p!("PIC at widget {}, Bedrock at widget {:#x} (read from its widget control register), IOC4 console at {:#x}\n", pic::WIDGET, bedrock_widget(), uart());
    if st.second {
        arcfw::p!("second PIC at widget {}: PCI buses 2 and 3\n", pic::SECOND_WIDGET);
    }
    if bad {
        loop {}
    }
}

/// An Onyx 350's InfiniteReality4 pipe is port 10, free when the Bedrock is widget 11. Attaches it as IRIX does (`kona::ip35::attach`: the
/// crossbar's identity word from widget 0, the Hub's request-buffer entry, then the pipe's control word) and returns what the display node needs.
/// A refusal or a failed attach leaves no node.
pub fn attach_ir4() -> Option<kona::display::Config> {
    if bedrock_widget() != 11 {
        return None;
    }
    let raw = guarded_read(VA_IR4 + 4)?;
    let is_xg = |id: u32| id >> 12 & 0xffff == XG_PART && id >> 1 & 0x7ff == XG_MANUFACTURER;
    if !(is_xg(raw) || is_xg(raw.swap_bytes())) {
        arcfw::p!("widget {} answers {:#010x}, which is not an InfiniteReality4 pipe\n", IR4_WIDGET, raw);
        return None;
    }
    // widget 0 is the PIC's own crossbar face: an unreadable word is a refusal like the attach's own
    if guarded_read(VA_XBOW + 4).is_none() {
        arcfw::p!("InfiniteReality4 pipe at widget {} (id word {:#010x}): not attached, the crossbar's identity word does not read\n", IR4_WIDGET, raw);
        return None;
    }
    let wait = kona::Wait { polls: 5000, stall_us: 1 };
    // the Hub's registers read byte-reversed here, as the Bedrock widget read in `read_bedrock_widget`
    match kona::ip35::attach(&mut Bus, 0, IR4_WIDGET, bedrock_widget(), mmio::Lane::Reversed, wait, 4096) {
        Ok(a) => {
            let kind = kona::board::probe(&mut Bus, &a.pipe);
            let p = a.pipe;
            arcfw::p!("InfiniteReality4 pipe at widget {}: crossbar word {:#010x}, {} credits, revision {}, lane rule {:?}, SYS_END {}, {} map RAM entries, board kind {}\n",
                IR4_WIDGET, a.crossbar, a.plan.credits, p.revision, p.lanes.lane, p.lanes.sys_end, p.map_entries, kind.code());
            Some(kona::display::Config::new(IR4_WIDGET as u8, p.lanes.lane, p.lanes.sys_end).with_kind(kind))
        }
        Err(kona::ip35::Failure::Refused(r)) => {
            arcfw::p!("InfiniteReality4 pipe at widget {} (id word {:#010x}): not attached, no display node; {}\n", IR4_WIDGET, raw, r.why());
            None
        }
        Err(e) => {
            arcfw::p!("InfiniteReality4 pipe at widget {} (id word {:#010x}): attach failed: {:?}\n", IR4_WIDGET, raw, e);
            None
        }
    }
}

/// The buses the configuration tree gets a `PCI` node for, as a bit mask: head 0's, and each head with a card.
pub fn pci_buses(mask: u32, io_mask: u32) -> u8 {
    let second = STATE.m().second_present;
    let heads = pics().described_buses(&[mask, io_mask, second[0] as u32, second[1] as u32]);
    // the bus behind a bridge is the first NT bus after the heads (`Platform::secondary_bus`)
    heads | behind().map_or(0, |_| 1 << pics().buses())
}

/// Reads configuration devices 1 to 4 of every head under the bus-error guard, places the BARs of head 0's onboard devices, brings
/// up the ISP12160 and lists its disks.
pub fn probe(plat: &mut Ip35) -> Probed {
    let mut found: Probed0 = [(0, 0, 0, [0; 28], 0, 0); 8];
    let mut nfound = 0;
    let mut masks = [0u32; BUSES];
    let mut bus = Bus;
    let pics = pics();
    for head in 0..pics.buses() {
        let h = pics.head(head).unwrap();
        for dev in 1..=pic::SLOTS {
            let at = va(h.base() + pic::cfg::offset(dev, 0, 0));
            let Some(id) = guarded_read(at).filter(|&id| id != 0xffff_ffff && id != 0) else { continue };
            let class = h.cfg_read32(&mut bus, dev, 0, 8) >> 8;
            masks[head as usize] |= 1 << dev;
            note_functions(h, head, dev);
            arcfw::p!("PIC head {} device {}: {:04x}:{:04x} class {:06x}\n", head, dev, id as u16, (id >> 16) as u16, class);
            // a fitted display card is the Setup display: the tree names it for stock vga.sys, and the HAL assigns its BARs
            if class >> 16 == 3 {
                plat.vga = Some((id as u16, (id >> 16) as u16));
            }
            // an OpenHCI card (the Onyx 350's NEC card is two OpenHCI functions and an EHCI one): its BARs and Interrupt Lines, which no firmware sets
            if class == super::CLASS_OHCI {
                plat.ohci = true;
                place_usb(h, dev);
            }
            // a PCI-to-PCI bridge (the Tezro's PCI2050 at device 2) is numbered and opened, then the bus behind it is read
            if head == 0 && id == pic::behind::ID && class >> 8 == 0x0604 {
                h.program_bridge(&mut bus, dev);
                probe_behind(h, dev);
            }
            // the BCM5701's driver reads its BAR from configuration space, so it must be set before NT starts
            if head == 0 && id == 0x1645_14e4 {
                h.place_bar(&mut bus, dev, pic::cfg::onboard_bar(id).unwrap());
            }
            if head == 0 && id == 0x1216_1077 {
                let win = unsafe { WINDOWS.m().assume_init_mut() }.physical(&mut bus, ISP12160_BAR1, Space::Memory);
                h.place_bar(&mut bus, dev, pic::cfg::onboard_bar(id).unwrap());
                match win {
                    Some(pa) if start_onboard(va(pa), &mut found, &mut nfound) => {}
                    _ => arcfw::p!("ISP12160 in head 0 device {} did not answer\n", dev),
                }
            }
        }
    }
    STATE.m().second_present = [masks[2] as u8, masks[3] as u8];
    publish_disks(plat, &found, nfound);
    (found, nfound, masks[0], masks[1])
}

/// Records which of functions 1 to 7 of a multi-function device answer, each under the bus-error guard: an absent one takes a bus error,
/// which NT's kernel turns into a bug check when the HAL is the one that reads it.
fn note_functions(h: Head, head: u8, dev: u8) {
    if h.cfg_read32(&mut Bus, dev, 0, 0xc) >> 16 & 0x80 == 0 {
        return;
    }
    for f in 1..8u8 {
        if guarded_read(va(h.base() + pic::cfg::offset(dev, f, 0))).is_some_and(|id| id & 0xffff != 0xffff && id != 0) {
            STATE.m().functions[head as usize] |= 1 << (8 * (dev - 1) + f);
        }
    }
}

/// Where a USB card's function BARs go on a PIC head: a megabyte clear of the console's, the disk's and the BCM5701's, 4 KiB to a function
/// (the EHCI function's BAR is 256 bytes) and 16 KiB to a device.
const USB_BAR: u32 = 0x1060_0000;

/// Gives every USB function of `dev` (functions 1 to 7 only when function 0's header type says they exist) a BAR0, the Interrupt Line byte
/// the HAL reads back as the pin plus one, and memory decode and bus mastering. The stock PROM sets none of them (its OpenHCI-only driver
/// takes what it needs), so this is the stage's own convention, not a firmware fact.
fn place_usb(h: Head, dev: u8) {
    let mut bus = Bus;
    let functions = if h.cfg_read32(&mut bus, dev, 0, 0xc) >> 16 & 0x80 != 0 { 8 } else { 1 };
    for f in 0..functions {
        let answers = guarded_read(va(h.base() + pic::cfg::offset(dev, f, 0))).is_some_and(|id| id & 0xffff != 0xffff && id != 0);
        if !answers || h.cfg_read32(&mut bus, dev, f, 8) >> 16 != 0x0c03 {
            continue;
        }
        h.cfg_write32(&mut bus, dev, f, 0x10, USB_BAR + 0x4000 * u32::from(dev) + 0x1000 * u32::from(f));
        let line = h.cfg_read32(&mut bus, dev, f, 0x3c);
        if let Some(l) = pic::irq::line_of(dev, (line >> 8) as u8) {
            h.cfg_write32(&mut bus, dev, f, 0x3c, line & !0xff | u32::from(l));
        }
        h.cfg_write32(&mut bus, dev, f, 0x04, 0x6);
    }
}

/// Reads devices 0 to 15 behind the bridge at `bridge` through the head's type-1 window and records the ones that answer.
fn probe_behind(h: Head, bridge: u8) {
    let (st, mut bus) = (STATE.m(), Bus);
    st.bridge = bridge;
    for dev in 0..pic::behind::DEVICES {
        h.write(&mut bus, pic::cfg::CFG1_SELECT, pic::cfg::select(pic::behind::SECONDARY_BUS, dev));
        let Some(id) = guarded_read(va(h.base() + pic::cfg::CFG1)).filter(|&id| id != 0xffff_ffff && id != 0) else { continue };
        st.behind_present |= 1 << dev;
        arcfw::p!("PCI2050 at head 0 device {}, bus {} device {}: {:04x}:{:04x}\n", bridge, pic::behind::SECONDARY_BUS, dev, id as u16, (id >> 16) as u16);
    }
    // the window starts at one megabyte; widen it to what the cards' memory BARs need, so the HAL places them inside
    let Some(behind) = pic::behind::Behind::new(bridge, pic::behind::SECONDARY_BUS, st.behind_present) else { return };
    let mut sizes = [0u32; 16];
    let n = h.behind_mem_bars(&mut bus, behind, &mut sizes);
    match pic::behind::mem_window(&sizes[..n]) {
        Some((_, limit)) if limit != pic::behind::MEM_LIMIT => {
            h.program_bridge_mem(&mut bus, bridge, limit);
            arcfw::p!("PCI2050 memory window widened to {:#x}-{:#x} for {} memory BARs\n", pic::behind::MEM_BASE, limit, n);
        }
        Some(_) => {}
        None => arcfw::p!("PCI2050: its memory BARs do not fit {} MiB, the most one head window serves; the window stays at 1 MiB\n", pic::behind::MEM_MAX >> 20),
    }
}

/// The way back to IRIX: every head the stage brought up returns to big-endian system mode, which the stock PROM expects.
/// A head that was not brought up (a second PIC that did not answer) is left alone.
#[cfg(feature = "irix")]
pub fn restore_heads() {
    let mut bus = Bus;
    let pics = pics();
    for head in (0..pics.buses()).filter_map(|n| pics.head(n)) {
        let control = head.read(&mut bus, pic::CONTROL);
        head.write(&mut bus, pic::CONTROL, control | pic::CONTROL_SYS_END);
    }
}
