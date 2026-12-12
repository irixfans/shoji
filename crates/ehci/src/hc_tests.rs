use crate::hc::*;
use crate::regs::*;
use crate::sim::{Mem, Sim, SimCfg, BUS_BASE};
use std::string::String;
use std::vec;
use std::vec::Vec;
use usb::sim::{Dev, Node, Topology};
use usb::{Bus, Error, HostController, PipeId, Poll, Setup, Speed, Target, Tt};
use usbhid::{Hid, KeyEvent};

type Ctl = Ehci<Sim, Mem>;

struct Rig {
    hc: Ctl,
    sim: Sim,
    mem: Mem,
}

fn start(sim: Sim, mem: Mem) -> Rig {
    let mut hc = Ehci::new(sim.clone(), mem.clone());
    hc.init().unwrap();
    Rig { hc, sim, mem }
}

fn rig(topo: Topology) -> Rig {
    let mem = Mem::new();
    start(Sim::new(mem.clone(), topo), mem)
}

fn clean(r: &Rig) {
    assert_eq!(r.sim.0.borrow().problems, Vec::<String>::new());
}

fn high_speed_keyboard() -> Node {
    Node { low_speed: false, high_speed: true, ..Node::keyboard() }
}

/// A high speed hub on the first root port with a full speed keyboard on its second port.
fn hub_with_keyboard() -> Topology {
    let mut hub = Node::high_speed_hub(2);
    let Dev::Hub(ports) = &mut hub.dev else { unreachable!() };
    ports[1].node = Some(Node::full_speed_keyboard());
    let mut t = Topology::new(2);
    t.plug(0, hub);
    t
}

fn press(r: &Rig, report: &[u8]) {
    let mut s = r.sim.0.borrow_mut();
    let kbd = s.topo.root[0].node.as_mut().and_then(|n| match &mut n.dev {
        Dev::Hub(ports) => ports[1].node.as_mut(),
        _ => Some(n),
    });
    kbd.unwrap().push_report(report);
}

fn frames(r: &mut Rig, n: u32) {
    r.hc.stall_us(n * 1000);
}

// ---- the start-up sequence

#[test]
fn init_resets_and_programs_the_controller_and_sets_the_configure_flag_last() {
    let mut r = rig(Topology::new(2));
    let s = r.sim.0.borrow();
    assert_eq!(s.hc_resets, 1);
    assert_eq!(s.cmd & (CMD_RUN | CMD_ASE | CMD_PSE | CMD_RESET), CMD_RUN | CMD_ASE | CMD_PSE);
    assert_eq!(s.cmd >> 16 & 0xff, 8);
    assert_eq!((s.plb, s.asyncaddr, s.intr, s.cf), (BUS_BASE, BUS_BASE + 0x1060, 0, 1));
    assert_eq!(s.ctrlds, None, "no 64-bit capability, no segment");
    let w: Vec<u32> = s.reg_writes.iter().map(|w| w.0).collect();
    let pos = |reg, v| s.reg_writes.iter().position(|&w| w == (reg, v)).unwrap();
    assert!(pos(USBCMD, CMD_RESET) < pos(PERIODICLISTBASE, BUS_BASE));
    assert!(pos(ASYNCLISTADDR, BUS_BASE + 0x1060) < pos(USBCMD, CMD_RUN | CMD_ASE | CMD_PSE | CMD_ITC_8));
    assert!(pos(USBCMD, CMD_RUN | CMD_ASE | CMD_PSE | CMD_ITC_8) < pos(CONFIGFLAG, 1), "{w:?}");
    drop(s);
    assert_eq!(r.hc.root_ports(), 2);
}

#[test]
fn the_schedules_start_with_a_sentinel_and_a_halted_async_head() {
    let r = rig(Topology::new(1));
    let sentinel = BUS_BASE + 0x1000 | LINK_QH;
    assert!((0..1024).all(|i| r.mem.read32(4 * i) == sentinel));
    assert_eq!(r.mem.read32(0x1000), LINK_T, "nothing behind the sentinel");
    assert_ne!(r.mem.read32(0x1000 + 0x18) & QTD_HALT, 0, "so it never runs a transaction");
    assert_eq!(r.mem.read32(0x1060), BUS_BASE + 0x1060 | LINK_QH, "the async head links to itself");
    assert_eq!(r.mem.read32(0x1060 + 4) & QH_HEAD, QH_HEAD);
    assert_ne!(r.mem.read32(0x1060 + 0x18) & QTD_HALT, 0);
}

#[test]
fn a_sixty_four_bit_controller_is_given_segment_zero() {
    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), Topology::new(1));
    sim.0.borrow_mut().hcc = HCC_64BIT;
    let r = start(sim, mem);
    assert_eq!(r.sim.0.borrow().ctrlds, Some(0));
}

#[test]
fn a_running_controller_is_stopped_before_it_is_reset() {
    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), Topology::new(1));
    sim.0.borrow_mut().cmd = CMD_RUN | CMD_ASE;
    let r = start(sim, mem);
    clean(&r);
    assert_eq!(r.sim.0.borrow().hc_resets, 1);
}

#[test]
fn a_window_that_is_not_an_ehci_or_that_will_not_start_is_refused() {
    let fresh = |f: &dyn Fn(&mut crate::sim::State)| {
        let mem = Mem::new();
        let sim = Sim::new(mem.clone(), Topology::new(1));
        f(&mut sim.0.borrow_mut());
        Ehci::new(sim, mem).init()
    };
    assert_eq!(fresh(&|s| s.version = 0), Err(InitError::NotEhci));
    assert_eq!(fresh(&|s| s.caplen = 4), Err(InitError::NotEhci));
    assert_eq!(fresh(&|s| s.reset_sticks = true), Err(InitError::Reset));
    assert_eq!(fresh(&|s| s.stuck_halted = true), Err(InitError::Run));
    assert_eq!(fresh(&|s| {
        s.cmd = CMD_RUN;
        s.never_halts = true;
    }), Err(InitError::Halt));
    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), Topology::new(0));
    assert_eq!(Ehci::new(sim, mem).init(), Err(InitError::NoPorts));
}

#[test]
fn stop_halts_the_controller_and_gives_the_ports_to_the_companions() {
    let mut r = rig(hub_with_keyboard());
    r.hc.stop();
    let s = r.sim.0.borrow();
    assert_eq!(s.cmd & (CMD_RUN | CMD_ASE | CMD_PSE), 0);
    assert_eq!((s.cf, s.intr), (0, 0));
    assert!(s.owner.iter().all(|&o| o));
}

// ---- the firmware's hold on the controller

fn legacy_rig(first: u32) -> (Sim, SimCfg) {
    let sim = Sim::new(Mem::new(), Topology::new(1));
    {
        let mut s = sim.0.borrow_mut();
        s.hcc = 0xa0 << 8;
        s.cf = 1;
    }
    let mut cfg = SimCfg::new();
    cfg.dwords.insert(0xa0, first);
    (sim, cfg)
}

#[test]
fn a_firmware_that_holds_the_controller_is_asked_with_the_os_semaphore_and_gives_it_up() {
    let (mut sim, mut cfg) = legacy_rig(USBLEGSUP_BIOS | 1);
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::Released);
    assert_eq!(cfg.writes[0], (0xa0, USBLEGSUP_BIOS | USBLEGSUP_OS | 1));
    assert_eq!(cfg.writes.last(), Some(&(0xa4, 0)), "its system management interrupts go off");
    assert_eq!(sim.0.borrow().cf, 0, "no power session survives the firmware's use");
}

#[test]
fn a_firmware_that_never_lets_go_is_cleared_by_force_after_a_second() {
    let (mut sim, mut cfg) = legacy_rig(USBLEGSUP_BIOS | 1);
    cfg.bios_releases = false;
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::Forced);
    assert_eq!(cfg.dwords[&0xa0] & USBLEGSUP_BIOS, 0);
    assert!(sim.0.borrow().time_us >= 1_000_000);
}

#[test]
fn a_controller_the_firmware_does_not_hold_is_left_alone_but_its_smis_are_turned_off() {
    let (mut sim, mut cfg) = legacy_rig(1);
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::NotHeld);
    assert_eq!(cfg.writes, [(0xa4, 0)]);
    assert_eq!(sim.0.borrow().cf, 1);
}

/// The NEC EHCI function as the PROM leaves it: HCCPARAMS 0x0000e806 puts the legacy support capability at configuration offset 0xe8, and
/// the function's CONFIGFLAG resets to 0 and stays there (chips and sysco, rated inferred for the card).
#[test]
fn the_necs_hccparams_name_the_legacy_capability_at_e8_and_a_clear_configure_flag_stays_clear() {
    let (mut sim, mut cfg) = legacy_rig(0);
    {
        let mut s = sim.0.borrow_mut();
        s.hcc = 0x0000_e806;
        s.cf = 0;
    }
    cfg.dwords.insert(0xe8, 1);
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::NotHeld);
    assert_eq!(cfg.writes, [(0xec, 0)], "the capability at 0xe8, its system management interrupts off");
    assert_eq!(sim.0.borrow().cf, 0);
}

#[test]
fn the_capability_list_is_walked_past_other_capabilities_and_a_loop_ends() {
    let (mut sim, mut cfg) = legacy_rig(0x00b0_0a);
    cfg.dwords.insert(0xb0, USBLEGSUP_BIOS | 1);
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::Released);
    assert_eq!(cfg.writes[0].0, 0xb0);

    let (mut sim, mut cfg) = legacy_rig(0x0000_a00a);
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::NoCapability);
    assert!(cfg.writes.is_empty());
}

#[test]
fn no_extended_capability_pointer_means_nothing_to_hand_off() {
    let (mut sim, mut cfg) = legacy_rig(USBLEGSUP_BIOS | 1);
    sim.0.borrow_mut().hcc = 0;
    assert_eq!(take_from_bios(&mut sim, &mut cfg), Handoff::NoCapability);
    assert!(cfg.writes.is_empty());
}

// ---- root ports

#[test]
fn a_high_speed_device_on_a_root_port_is_reset_for_fifty_milliseconds_and_enabled() {
    let mut t = Topology::new(2);
    t.plug(0, high_speed_keyboard());
    let mut r = rig(t);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut r.hc), 1);
    clean(&r);
    let d = bus.devices().next().unwrap();
    assert_eq!((d.speed, d.tt, d.desc.max_packet0), (Speed::High, None, 64));
    let s = r.sim.0.borrow();
    assert_eq!(s.pulses.len(), 1);
    assert!(s.pulses[0].2 - s.pulses[0].1 >= 50_000);
    assert!(s.handed_off.is_empty());
}

#[test]
fn a_full_speed_device_that_does_not_enable_after_reset_goes_to_the_companion() {
    let mut t = Topology::new(2);
    t.plug(1, Node::full_speed_keyboard());
    let mut r = rig(t);
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut r.hc), 0);
    clean(&r);
    let s = r.sim.0.borrow();
    assert_eq!((s.handed_off.clone(), s.pulses.len()), (vec![1], 1));
    assert!(s.owner[1] && s.topo.root[1].node.is_some(), "the companion has it, and the device is still there");
    drop(s);
    assert!(!r.hc.root_port_status(2).connected, "the EHCI no longer sees it");
}

#[test]
fn a_low_speed_device_is_handed_over_without_a_reset() {
    let mut t = Topology::new(1);
    t.plug(0, Node::keyboard());
    let mut r = rig(t);
    r.hc.root_port_power(1, true);
    assert!(r.hc.root_port_status(1).low_speed);
    assert_eq!(r.hc.root_port_reset(1), Err(Error::Unsupported));
    let s = r.sim.0.borrow();
    assert_eq!((s.handed_off.clone(), s.pulses.len()), (vec![0], 0));
}

#[test]
fn resetting_an_empty_port_reports_the_disconnect() {
    let mut r = rig(Topology::new(1));
    assert_eq!(r.hc.root_port_reset(1), Err(Error::Disconnected));
    assert!(r.sim.0.borrow().pulses.is_empty());
}

#[test]
fn port_power_is_switched_only_where_the_controller_has_it() {
    let mut t = Topology::new(1);
    t.plug(0, high_speed_keyboard());
    let mut r = rig(t);
    assert!(!r.hc.root_port_status(1).powered);
    r.hc.root_port_power(1, true);
    assert!(r.hc.root_port_status(1).powered);
    r.hc.root_port_power(1, false);
    assert!(!r.hc.root_port_status(1).powered);

    let mem = Mem::new();
    let sim = Sim::new(mem.clone(), Topology::new(1));
    sim.0.borrow_mut().ppc = false;
    let mut r = start(sim, mem);
    assert!(r.hc.root_port_status(1).powered, "always powered, and the register is not written");
    r.hc.root_port_power(1, false);
    assert!(r.hc.root_port_status(1).powered);
    assert!(!r.sim.0.borrow().reg_writes.iter().any(|w| w.0 >= PORTSC));
}

#[test]
fn clearing_the_change_bits_leaves_an_enabled_port_enabled() {
    let mut t = Topology::new(1);
    t.plug(0, high_speed_keyboard());
    let mut r = rig(t);
    Bus::new().scan_root(&mut r.hc);
    assert!(r.hc.root_port_status(1).enabled);
    r.sim.0.borrow_mut().topo.root[0].conn_change = true;
    assert!(r.hc.root_port_status(1).connect_change);
    r.hc.root_port_clear_changes(1);
    let st = r.hc.root_port_status(1);
    assert!(!st.connect_change && st.enabled && st.connected);
}

#[test]
fn a_device_plugged_in_later_is_found_by_the_rescan() {
    let mut r = rig(Topology::new(2));
    let mut bus = Bus::new();
    assert_eq!(bus.scan_root(&mut r.hc), 0);
    assert!(!usb::root_changed(&mut r.hc));
    r.sim.0.borrow_mut().topo.plug(1, high_speed_keyboard());
    assert!(usb::root_changed(&mut r.hc));
    let rescan = bus.rescan_root(&mut r.hc);
    assert_eq!((rescan.added, rescan.removed), (1, 0));
    assert_eq!(bus.devices().next().unwrap().port, 2);
    assert!(!usb::root_changed(&mut r.hc));
    clean(&r);
}

#[test]
fn the_frame_counter_is_extended_past_the_controllers_eleven_bits() {
    let mut r = rig(Topology::new(1));
    let first = r.hc.frame_number();
    let mut last = first;
    // a poll every 15 ms for 10 s crosses the 2048-frame wrap four times
    for _ in 0..666 {
        frames(&mut r, 15);
        let now = r.hc.frame_number();
        assert_eq!(now.wrapping_sub(last), 15, "{last} to {now}");
        last = now;
    }
    assert_eq!(last.wrapping_sub(first), 666 * 15);
}

// ---- control transfers

fn enumerated(topo: Topology) -> (Rig, Bus) {
    let mut r = rig(topo);
    let mut bus = Bus::new();
    bus.scan_root(&mut r.hc);
    (r, bus)
}

#[test]
fn a_full_speed_keyboard_behind_a_high_speed_hub_is_enumerated_through_split_transactions() {
    let (r, bus) = enumerated(hub_with_keyboard());
    clean(&r);
    let kbd = bus.devices().find(|d| d.parent == 1).unwrap();
    assert_eq!((kbd.speed, kbd.tt, kbd.addr), (Speed::Full, Some(Tt { hub: 1, port: 2 }), 2));
    assert_eq!(r.sim.0.borrow().topo.root[0].node.as_ref().unwrap().addr, 1);
    let s = r.sim.0.borrow();
    assert!(!s.splits.is_empty());
    // every transaction to the keyboard, the ones at the default address included, names hub 1 and its port 2
    assert!(s.splits.iter().all(|&(_, _, eps, hub, port)| (eps, hub, port) == (0, 1, 2)), "{:?}", s.splits);
    assert!(s.splits.iter().any(|&(a, ..)| a == 0));
}

fn target_for(bus: &Bus, addr: u8) -> Target {
    let d = bus.devices().find(|d| d.addr == addr).unwrap();
    d.target(0, d.desc.max_packet0 as u16)
}

#[test]
fn a_short_data_stage_skips_to_the_status_stage() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 2);
    let mut b = [0u8; 64];
    // 18 bytes come back where 64 were asked for
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 64), &mut b), Ok(18));
    assert_eq!(&b[..2], &[18, 1]);
    clean(&r);
    // the data qTD's alternate pointer is the status qTD, so a short packet cannot leave the queue without one
    assert_eq!(r.mem.read32(0x1120 + 0x40 + 4), BUS_BASE + 0x1120 + 0x80);
}

#[test]
fn a_report_shorter_than_the_transfer_does_not_stop_the_queue() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let p = open(&mut r, &bus, 2);
    for i in 1..=4u8 {
        press(&r, &[0, 0, i]);
    }
    let mut got = Vec::new();
    for _ in 0..20 {
        frames(&mut r, 3);
        if let Poll::Data(n) = poll(&mut r, p) {
            assert_eq!(n, 3);
            got.push(last()[2]);
        }
    }
    assert_eq!(got, [1, 2, 3, 4]);
    clean(&r);
}

#[test]
fn an_out_data_stage_reaches_the_device() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 2);
    assert_eq!(r.hc.control(t, &Setup::hid_set_report(0, 2, 0, 1), &mut [0x03]), Ok(1));
    let s = r.sim.0.borrow();
    let Dev::Hub(ports) = &s.topo.root[0].node.as_ref().unwrap().dev else { unreachable!() };
    let Dev::Keyboard(k) = &ports[1].node.as_ref().unwrap().dev else { unreachable!() };
    assert_eq!(k.set_reports, [vec![3]]);
}

#[test]
fn a_stall_and_a_missing_device_come_back_as_errors_and_the_next_transfer_still_works() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 2);
    let mut b = [0u8; 8];
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(3, 0, 8), &mut b), Err(Error::Stall));
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b), Ok(8));
    let gone = Target { addr: 99, ..t };
    assert_eq!(r.hc.control(gone, &Setup::get_descriptor(1, 0, 8), &mut b), Err(Error::Timeout));
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b), Ok(8));
    clean(&r);
}

#[test]
fn every_transfer_leaves_the_async_list_with_only_its_head_and_rings_the_doorbell_once() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 1);
    let rings = |r: &Rig| r.sim.0.borrow().reg_writes.iter().filter(|w| w.0 == USBCMD && w.1 & CMD_IAAD != 0).count();
    let before = rings(&r);
    let mut b = [0u8; 18];
    r.hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut b).unwrap();
    assert_eq!(rings(&r), before + 1);
    assert_eq!(r.mem.read32(0x1060), BUS_BASE + 0x1060 | LINK_QH);
    let s = r.sim.0.borrow();
    assert_eq!(s.cmd & CMD_IAAD, 0);
    assert_eq!(s.reg_writes.last().map(|w| w.0), Some(USBCMD));
}

#[test]
fn a_controller_that_never_answers_the_doorbell_does_not_wedge_the_transfer() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    r.sim.0.borrow_mut().no_doorbell = true;
    let t = target_for(&bus, 1);
    let mut b = [0u8; 18];
    let start = r.sim.0.borrow().time_us;
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 18), &mut b), Ok(18));
    assert!(r.sim.0.borrow().time_us - start >= 20_000);
}

#[test]
fn the_queue_head_carries_the_endpoint_the_way_the_speed_wants_it() {
    let mut t = Topology::new(1);
    t.plug(0, high_speed_keyboard());
    let (mut r, bus) = enumerated(t);
    let d = *bus.devices().next().unwrap();
    let mut b = [0u8; 8];
    r.hc.control(d.target(0, 64), &Setup::get_descriptor(1, 0, 8), &mut b).unwrap();
    let info1 = r.mem.read32(0x10c0 + 4);
    assert_eq!(info1 & 0x7f, 1);
    assert_eq!(info1 >> 16 & 0x7ff, 64, "a high speed control endpoint is always 64 bytes");
    assert_eq!(info1 & (3 << 12), QH_HIGH_SPEED);
    assert_eq!(info1 & (QH_TOGGLE_CTL | QH_CONTROL_EP), QH_TOGGLE_CTL);
    assert_eq!(info1 >> 28, 4, "NAK reload");
    assert_eq!(r.mem.read32(0x10c0 + 8) >> 30, 1);

    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 2);
    r.hc.control(t, &Setup::get_descriptor(1, 0, 8), &mut b).unwrap();
    let (info1, info2) = (r.mem.read32(0x10c0 + 4), r.mem.read32(0x10c0 + 8));
    assert_eq!(info1 & (3 << 12), QH_FULL_SPEED);
    assert_eq!(info1 & (QH_TOGGLE_CTL | QH_CONTROL_EP), QH_TOGGLE_CTL | QH_CONTROL_EP);
    assert_eq!(info1 >> 16 & 0x7ff, 8);
    assert_eq!((info2 >> 16 & 0x7f, info2 >> 23 & 0x7f), (1, 2));
}

#[test]
fn a_target_the_controller_cannot_reach_is_refused_before_anything_is_queued() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let t = target_for(&bus, 2);
    let mut b = [0u8; 8];
    // a full speed device with no translator is the companion's; a high speed one with a translator is nonsense
    let no_tt = Target { tt: None, ..t };
    let odd = Target { speed: Speed::High, ..t };
    for bad in [no_tt, odd] {
        assert_eq!(r.hc.control(bad, &Setup::get_descriptor(1, 0, 8), &mut b), Err(Error::Unsupported));
        assert_eq!(r.hc.open_interrupt(bad, 10), Err(Error::Unsupported));
    }
    let mut big = [0u8; 0x201];
    assert_eq!(r.hc.control(t, &Setup::get_descriptor(1, 0, 0x201), &mut big), Err(Error::Unsupported));
    let rings_before = r.sim.0.borrow().reg_writes.len();
    assert_eq!(r.hc.control(no_tt, &Setup::get_descriptor(1, 0, 8), &mut b), Err(Error::Unsupported));
    assert_eq!(r.sim.0.borrow().reg_writes.len(), rings_before);
    assert_eq!(r.hc.bulk(t, true, &mut b), Err(Error::Unsupported));
}

// ---- interrupt pipes

fn open(r: &mut Rig, bus: &Bus, addr: u8) -> PipeId {
    let d = bus.devices().find(|d| d.addr == addr).unwrap();
    r.hc.open_interrupt(d.target(1, 8), 10).unwrap()
}

fn poll(r: &mut Rig, p: PipeId) -> Poll {
    let mut b = [0u8; 8];
    match r.hc.poll_interrupt(p, &mut b) {
        Poll::Data(n) => {
            LAST.with(|l| *l.borrow_mut() = b[..n].to_vec());
            Poll::Data(n)
        }
        o => o,
    }
}

thread_local! {
    static LAST: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn last() -> Vec<u8> {
    LAST.with(|l| l.borrow().clone())
}

#[test]
fn a_report_from_a_full_speed_keyboard_behind_the_hub_arrives_through_the_split_queue_head() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let p = open(&mut r, &bus, 2);
    let (info1, info2) = (r.mem.read32(0x1200 + 4), r.mem.read32(0x1200 + 8));
    assert_eq!(info1 & (3 << 12) | info1 & QH_TOGGLE_CTL, QH_FULL_SPEED);
    assert_eq!(info1 >> 16 & 0x7ff, 8);
    assert_eq!(info2 & 0xffff, 0x1c01, "start in microframe 0, complete in 2 to 4");
    assert_eq!((info2 >> 16 & 0x7f, info2 >> 23 & 0x7f, info2 >> 30), (1, 2, 1));
    frames(&mut r, 5);
    assert_eq!(poll(&mut r, p), Poll::Idle);
    press(&r, &[0, 0, 4, 0, 0, 0, 0, 0]);
    frames(&mut r, 3);
    assert_eq!(poll(&mut r, p), Poll::Data(8));
    assert_eq!(last(), [0, 0, 4, 0, 0, 0, 0, 0]);
    assert_eq!(poll(&mut r, p), Poll::Idle);
    clean(&r);
}

#[test]
fn a_high_speed_keyboard_on_a_root_port_is_polled_without_a_complete_split() {
    let mut t = Topology::new(1);
    t.plug(0, high_speed_keyboard());
    let (mut r, bus) = enumerated(t);
    let p = open(&mut r, &bus, 1);
    assert_eq!(r.mem.read32(0x1200 + 8) & 0xffff, 0x0001);
    r.sim.0.borrow_mut().topo.root[0].node.as_mut().unwrap().push_report(&[2, 0, 5, 0, 0, 0, 0, 0]);
    frames(&mut r, 3);
    assert_eq!(poll(&mut r, p), Poll::Data(8));
    assert_eq!(last()[2], 5);
    clean(&r);
}

#[test]
fn reports_queued_faster_than_the_poll_run_all_arrive_in_order_whether_or_not_the_controller_takes_the_idle_qtd() {
    for dummy_overlay in [false, true] {
        let (mut r, bus) = enumerated(hub_with_keyboard());
        r.sim.0.borrow_mut().dummy_overlay = dummy_overlay;
        let p = open(&mut r, &bus, 2);
        for i in 1..=9u8 {
            press(&r, &[0, 0, i, 0, 0, 0, 0, 0]);
        }
        let mut got = Vec::new();
        for _ in 0..200 {
            frames(&mut r, 3);
            if let Poll::Data(_) = poll(&mut r, p) {
                got.push(last()[2]);
            }
        }
        assert_eq!(got, (1..=9).collect::<Vec<u8>>(), "dummy_overlay {dummy_overlay}");
        clean(&r);
    }
}

#[test]
fn a_hundred_reports_one_at_a_time_all_arrive() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let p = open(&mut r, &bus, 2);
    let mut got = Vec::new();
    for i in 0..100u8 {
        press(&r, &[0, 0, i + 1, 0, 0, 0, 0, 0]);
        frames(&mut r, 9);
        if let Poll::Data(_) = poll(&mut r, p) {
            got.push(last()[2]);
        }
    }
    assert_eq!(got, (1..=100).collect::<Vec<u8>>());
    clean(&r);
}

#[test]
fn a_halted_transfer_is_reported_and_the_pipe_goes_on_with_the_next() {
    for (status, want) in [(QTD_XACT, Error::Timeout), (0, Error::Stall)] {
        let (mut r, bus) = enumerated(hub_with_keyboard());
        let p = open(&mut r, &bus, 2);
        r.sim.0.borrow_mut().fault_interrupt = Some(status);
        press(&r, &[0, 0, 7, 0, 0, 0, 0, 0]);
        frames(&mut r, 3);
        assert_eq!(poll(&mut r, p), Poll::Failed(want));
        // the report the failed transaction did not take is still on the device
        let mut got = None;
        for _ in 0..10 {
            frames(&mut r, 3);
            if let Poll::Data(_) = poll(&mut r, p) {
                got = Some(last()[2]);
                break;
            }
        }
        assert_eq!(got, Some(7), "{want:?}");
        clean(&r);
    }
}

#[test]
fn the_token_that_makes_a_qtd_live_is_the_last_word_written_to_it() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let p = open(&mut r, &bus, 2);
    press(&r, &[0, 0, 4, 0, 0, 0, 0, 0]);
    frames(&mut r, 3);
    r.mem.writes.borrow_mut().clear();
    assert_eq!(poll(&mut r, p), Poll::Data(8));
    let w = r.mem.writes.borrow().clone();
    // slot 3 was the dummy and becomes live; the retired slot 0 becomes the new dummy
    let live = 0x1200 + 0x60 + 3 * 0x40;
    let mine: Vec<&(u32, u32)> = w.iter().filter(|x| (live..live + 0x40).contains(&x.0)).collect();
    assert_eq!(mine.last().unwrap().0, live + QTD_TOKEN_OFF);
    assert_ne!(mine.last().unwrap().1 & QTD_ACTIVE, 0);
    assert_eq!(r.mem.read32(live), BUS_BASE + 0x1200 + 0x60, "it ends at the new dummy");
    let dummy = 0x1200 + 0x60;
    assert_eq!(r.mem.read32(dummy + QTD_TOKEN_OFF) & QTD_ACTIVE, 0);
    assert_eq!(r.mem.read32(dummy), LINK_T);
}

const QTD_TOKEN_OFF: u32 = 8;

#[test]
fn closing_a_pipe_unlinks_it_waits_a_frame_and_frees_the_slot() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let a = open(&mut r, &bus, 2);
    let b = open(&mut r, &bus, 2);
    assert_eq!(r.mem.read32(0x1000), BUS_BASE + 0x1200 + 0x160 | LINK_QH, "the newest pipe is first behind the sentinel");
    let before = r.sim.0.borrow().time_us;
    r.hc.close_pipe(a);
    assert!(r.sim.0.borrow().time_us - before >= 2_000);
    assert_eq!(r.mem.read32(0x1000), BUS_BASE + 0x1200 + 0x160 | LINK_QH);
    assert_eq!(r.mem.read32(0x1200 + 0x160), LINK_T);
    // nothing runs a closed pipe, and polling it says so
    press(&r, &[0, 0, 4, 0, 0, 0, 0, 0]);
    r.hc.close_pipe(b);
    assert_eq!(r.mem.read32(0x1000), LINK_T);
    frames(&mut r, 10);
    assert_eq!(r.sim.0.borrow().transactions, 0);
    assert_eq!(poll(&mut r, a), Poll::Failed(Error::Disconnected));
    let c = open(&mut r, &bus, 2);
    assert_eq!(c, PipeId(0));
    frames(&mut r, 3);
    assert_eq!(poll(&mut r, c), Poll::Data(8), "the slot works again and the report was still waiting");
}

#[test]
fn only_four_pipes_fit() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    for i in 0..4 {
        assert_eq!(open(&mut r, &bus, 2), PipeId(i));
    }
    let d = bus.devices().find(|d| d.addr == 2).unwrap();
    assert_eq!(r.hc.open_interrupt(d.target(1, 8), 10), Err(Error::Unsupported));
}

// ---- through the class driver

#[test]
fn a_key_typed_on_a_keyboard_behind_a_high_speed_hub_arrives_and_its_leds_are_set() {
    let (mut r, bus) = enumerated(hub_with_keyboard());
    let mut hid = Hid::new();
    assert_eq!(hid.bind(&mut r.hc, &bus), 1);
    press(&r, &[0, 0, 4, 0, 0, 0, 0, 0]);
    frames(&mut r, 20);
    let mut k = Vec::new();
    hid.poll(&mut r.hc, &mut |e| k.push(e), &mut |_| {});
    assert_eq!(k, [KeyEvent { code: 0x1e, extended: false, released: false }]);
    hid.set_leds(usbhid::LED_CAPS_LOCK);
    hid.sync_leds(&mut r.hc);
    let s = r.sim.0.borrow();
    let Dev::Hub(ports) = &s.topo.root[0].node.as_ref().unwrap().dev else { unreachable!() };
    let Dev::Keyboard(kbd) = &ports[1].node.as_ref().unwrap().dev else { unreachable!() };
    assert_eq!(kbd.set_reports.len(), 1);
    drop(s);
    clean(&r);
}
