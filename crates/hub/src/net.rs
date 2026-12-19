//! Node numbers and routes for the Hubs of one Origin 2000 module, set by the stage running on the node in slot N1.
//!
//! Every Hub comes up as node 0, and the stage reaches the others before they have a number by vector route: the route words of
//! the PROM manual's Table 6-1 (`108-0170-001` p. 6-3, as QEMU's `router.rst` prints them: from N1, N2 is `4`, N3 `0x56`, N4
//! `0x46`, Router R1 `0` and R2 `6`; established) fix R1's port 5 to N1, port 4 to N2 and port 6 to R2, and R2's port 5 to N3,
//! port 4 to N4 and port 6 to R1. Node k is slot Nk+1: N1 is the master, 0. The PROM numbers a router's Hubs consecutively from the
//! router's own number (chips `platforms/ip27/prom-routing-tables.md`, established for the code, inferred for a real machine),
//! which is 0 and 1 on R1 and 2 and 3 on R2.
//!
//! The tables written are the ones that page describes: a Hub's local table holds the turn its first router takes, a router's
//! local table the turn the next router takes, each entry a count of clockwise turns modulo 6 from the entry port.
#![allow(clippy::needless_range_loop)]

/// Nodes in a fully populated module.
pub const NODES: usize = 4;

/// Register offsets in the target's own space, as a vector operation addresses them (address bits 19:3).
pub const NI_STATUS: u64 = 0;
pub const NI_LOCAL_TABLE: u64 = 0x3_8100;
pub const ROUTER_PROTECTION: u64 = 0x10;
pub const ROUTER_LOCAL_TABLE: u64 = 0x7_0100;

/// `NI_STATUS_REV_ID` bits 16:8 are the node number; bits 3:0 of a Hub's and a Router's status name the chip.
const NODE_SHIFT: u32 = 8;
const NODE_MASK: u64 = 0x1ff << NODE_SHIFT;
const IDENTITY: u64 = 0xf;
const HUB: u64 = 0;
const ROUTER: u64 = 1;
/// Protection configuration: bit 11 meta identifier valid, bits 10:6 the meta identifier (the router number >> 4, 0 for R1 and R2).
const META_VALID: u64 = 1 << 11;
const META_ID: u64 = 0x1f << 6;
/// A router's local-table entry whose fields all read "no turn" (all ones).
const ENTRY_BLANK: u64 = 0xff_ffff;

/// The route from N1 to each node's Hub (Table 6-1), and to each Router. N1's own `5` leaves R1 by its port 5 back to N1.
pub const NODE_ROUTE: [u64; NODES] = [0x5, 0x4, 0x56, 0x46];
pub const ROUTER_ROUTE: [u64; 2] = [0x0, 0x6];
/// The router port each Hub hangs on (N1 and N3 on 5, N2 and N4 on 4), and the port the two routers share.
const HUB_PORT: [u8; NODES] = [5, 4, 5, 4];
const LINK_PORT: u8 = 6;

/// The Crossbow widget each node's Hub answers at: N1 and N4 at 9, N2 and N3 at A (the stock PROM's node-slot table, QEMU's
/// `ip27.rst` rack widget map; a software expectation). N1 and N3 share Crossbow 0.
pub const HUB_WIDGET: [u8; NODES] = [9, 0xa, 0xa, 9];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The Hub the stage runs on, through its own register window.
    Own,
    /// Another chip, by vector route.
    Route(u64),
}

/// Register access to the chips of the module. A read gives `None` when nothing answers the route.
pub trait Net {
    fn read(&mut self, at: Target, reg: u64) -> Option<u64>;
    fn write(&mut self, at: Target, reg: u64, value: u64) -> bool;
}

/// What `bring_up` found and did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Module {
    /// Bit k: node k answered and was numbered k. Node 0 is always set.
    pub nodes: u8,
    /// Bit r: Router R(r+1) answered.
    pub routers: u8,
    /// Register writes nothing accepted.
    pub failed: u32,
    /// The first chip on route 0 named an identity that is neither a Hub nor a Router; nothing was written.
    pub unknown: bool,
}

impl Module {
    pub fn count(&self) -> u32 {
        self.nodes.count_ones()
    }

    pub fn has(&self, node: usize) -> bool {
        self.nodes >> node & 1 != 0
    }

    /// N1's Hub widget when N3 is fitted: two Hubs are then up on N1's Crossbow, and its link status cannot say which is this one.
    pub fn hub_widget(&self) -> Option<u8> {
        self.has(2).then_some(HUB_WIDGET[0])
    }
}

/// The turn the Hub of node `from` asks for to send to node `to`: from its router port to the exit toward `to`'s router.
pub fn hub_entry(from: usize, to: usize) -> u64 {
    let exit = if from / 2 == to / 2 { HUB_PORT[to] } else { LINK_PORT };
    u64::from((exit + 6 - HUB_PORT[from]) % 6)
}

/// Router `router`'s local-table entry for node `to`. Fields are numbered by the port the packet enters the next router on: the
/// link port. A node on this router has no next router, and its entry stays all ones.
pub fn router_entry(router: usize, to: usize) -> u64 {
    if to / 2 == router {
        return ENTRY_BLANK;
    }
    let turn = u64::from((HUB_PORT[to] + 6 - LINK_PORT) % 6);
    let field = u64::from(LINK_PORT - 1) * 4;
    ENTRY_BLANK & !(0xf << field) | turn << field
}

fn target(node: usize) -> Target {
    if node == 0 { Target::Own } else { Target::Route(NODE_ROUTE[node]) }
}

/// Programs the routes between the Hubs that answer their Table 6-1 route, then numbers them. A Hub on the
/// other end of the cable with no router between (an Origin 200, a two-node deskside's null router) is node 1 and needs no table.
/// Nodes number in slot order, so a node past a missing one (a model never builds that) is left at 0.
pub fn bring_up(net: &mut impl Net) -> Module {
    let mut m = Module { nodes: 1, ..Module::default() };
    let Some(first) = net.read(Target::Route(0), NI_STATUS) else { return m };
    match first & IDENTITY {
        HUB => {
            number(net, &mut m, Target::Route(0), first, 1);
            return m;
        }
        ROUTER => m.routers |= 1,
        _ => {
            m.unknown = true;
            return m;
        }
    }
    if net.read(Target::Route(ROUTER_ROUTE[1]), NI_STATUS).is_some_and(|s| s & IDENTITY == ROUTER) {
        m.routers |= 2;
    }
    let mut found = [0u64; NODES];
    let mut present = 1u8;
    for node in 1..NODES {
        let Some(status) = net.read(Target::Route(NODE_ROUTE[node]), NI_STATUS).filter(|s| s & IDENTITY == HUB) else { break };
        found[node] = status;
        present |= 1 << node;
    }
    program(net, &mut m, present);
    // A parked processor leaves its wait when its Hub is numbered and then reads node 0, so the numbers come after every table.
    for node in (1..NODES).filter(|&n| present >> n & 1 != 0) {
        number(net, &mut m, Target::Route(NODE_ROUTE[node]), found[node], node);
    }
    m
}

fn number(net: &mut impl Net, m: &mut Module, at: Target, status: u64, node: usize) {
    if net.write(at, NI_STATUS, status & !NODE_MASK | (node as u64) << NODE_SHIFT) {
        m.nodes |= 1 << node;
    } else {
        m.failed += 1;
    }
}

fn put(net: &mut impl Net, m: &mut Module, at: Target, reg: u64, value: u64) {
    if !net.write(at, reg, value) {
        m.failed += 1;
    }
}

fn program(net: &mut impl Net, m: &mut Module, nodes: u8) {
    let routers = m.routers;
    let here = |n: usize| nodes >> n & 1 != 0;
    for router in (0..2).filter(|&r| routers >> r & 1 != 0) {
        let at = Target::Route(ROUTER_ROUTE[router]);
        // the reset value's permit bits stay; the local table serves every number below 16
        let Some(p) = net.read(at, ROUTER_PROTECTION) else {
            m.failed += 1;
            continue;
        };
        put(net, m, at, ROUTER_PROTECTION, p & !META_ID | META_VALID);
        for to in (0..NODES).filter(|&n| here(n)) {
            put(net, m, at, ROUTER_LOCAL_TABLE + 8 * to as u64, router_entry(router, to));
        }
    }
    for from in (0..NODES).filter(|&n| here(n)) {
        for to in (0..NODES).filter(|&n| here(n) && n != from) {
            put(net, m, target(from), NI_LOCAL_TABLE + 8 * to as u64, hub_entry(from, to));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::vec::Vec;

    /// A module as QEMU's `router.rst` describes it, to the depth the stage uses: chips answer by route, registers are plain storage.
    struct Fabric {
        hubs: [bool; NODES],
        routers: [bool; 2],
        /// (chip, register) -> value; chips are 0..4 for Hubs and 4, 5 for routers.
        regs: BTreeMap<(usize, u64), u64>,
        writes: Vec<(usize, u64, u64)>,
        refuse_writes: bool,
    }

    const R1: usize = NODES;
    const R2: usize = NODES + 1;

    impl Fabric {
        fn new(hubs: usize, routers: [bool; 2]) -> Fabric {
            let mut f = Fabric { hubs: [false; NODES], routers, regs: BTreeMap::new(), writes: Vec::new(), refuse_writes: false };
            for n in 0..hubs {
                f.hubs[n] = true;
                // reset: node number 0, region size set, link bits
                f.regs.insert((n, NI_STATUS), 1 << 17 | 1 << 29);
            }
            for r in 0..2 {
                f.regs.insert((NODES + r, NI_STATUS), 1 | 1 << 4 | 1 << 12);
                f.regs.insert((NODES + r, ROUTER_PROTECTION), 0x3f);
            }
            f
        }

        /// Follows a route from N1: the chip it ends on, by the module's wiring (R1: ports 5 and 4 to N1 and N2, 6 to R2; R2: 5, 4 to N3, N4, 6 to R1).
        fn chip(&self, route: u64) -> Option<usize> {
            let (mut at, mut route) = (R1, route);
            loop {
                if !self.routers[at - NODES] {
                    return None;
                }
                if route == 0 {
                    return Some(at);
                }
                let port = (route & 0xf) as u8;
                route >>= 4;
                let (hub0, hub1) = if at == R1 { (0, 1) } else { (2, 3) };
                match port {
                    5 | 4 => {
                        let n = if port == 5 { hub0 } else { hub1 };
                        // a Hub ends the path: nothing may follow it
                        return (route == 0 && self.hubs[n]).then_some(n);
                    }
                    6 => at = if at == R1 { R2 } else { R1 },
                    _ => return None,
                }
            }
        }
    }

    impl Net for Fabric {
        fn read(&mut self, at: Target, reg: u64) -> Option<u64> {
            let chip = match at {
                Target::Own => 0,
                Target::Route(r) => self.chip(r)?,
            };
            Some(self.regs.get(&(chip, reg)).copied().unwrap_or(0))
        }

        fn write(&mut self, at: Target, reg: u64, v: u64) -> bool {
            let chip = match at {
                Target::Own => 0,
                Target::Route(r) => match self.chip(r) {
                    Some(c) => c,
                    None => return false,
                },
            };
            if self.refuse_writes {
                return false;
            }
            self.writes.push((chip, reg, v));
            self.regs.insert((chip, reg), v);
            true
        }
    }

    /// The model's own forwarding rule (router.rst): a chip entered on port `e` with direction `d` leaves on `(e - 1 + d) mod 6 + 1`;
    /// a router reads the direction for the next chip from field `exit - 1` of the destination's entry. Returns the node reached.
    fn deliver(f: &Fabric, from: usize, to: usize) -> Option<usize> {
        let hub_table = |n: usize, d: usize| f.regs.get(&(n, NI_LOCAL_TABLE + 8 * d as u64)).copied();
        let router_table = |r: usize, d: usize| f.regs.get(&(r, ROUTER_LOCAL_TABLE + 8 * d as u64)).copied();
        let mut router = if from < 2 { R1 } else { R2 };
        let mut entered = HUB_PORT[from];
        let mut direction = hub_table(from, to)?;
        for _ in 0..3 {
            if direction > 5 {
                return None;
            }
            let exit = ((u64::from(entered) - 1 + direction) % 6) as u8 + 1;
            let hubs_here = if router == R1 { [0, 1] } else { [2, 3] };
            if let Some(n) = hubs_here.into_iter().find(|&n| HUB_PORT[n] == exit) {
                return (n == to).then_some(n);
            }
            if exit != LINK_PORT {
                return None;
            }
            // the entry's field numbered by the exit port is the next router's direction
            let entry = router_table(router, to)?;
            direction = entry >> (4 * (u64::from(exit) - 1)) & 0xf;
            router = if router == R1 { R2 } else { R1 };
            entered = LINK_PORT;
        }
        None
    }

    #[test]
    fn a_four_node_module_numbers_its_hubs_in_slot_order_and_routes_every_pair() {
        let mut f = Fabric::new(4, [true, true]);
        let m = bring_up(&mut f);
        assert_eq!((m.nodes, m.routers, m.failed, m.unknown), (0b1111, 0b11, 0, false));
        for n in 0..NODES {
            assert_eq!(f.regs[&(n, NI_STATUS)] >> 8 & 0x1ff, n as u64, "node {n}'s number");
            assert_eq!(f.regs[&(n, NI_STATUS)] & !NODE_MASK, 1 << 17 | 1 << 29, "the rest of the status is kept");
        }
        for from in 0..NODES {
            for to in (0..NODES).filter(|&t| t != from) {
                assert_eq!(deliver(&f, from, to), Some(to), "{from} to {to}");
            }
        }
    }

    #[test]
    fn the_tables_are_the_values_qemus_module_test_programs() {
        // tests/qtest/sn0-origin2000-test.c program_module: first_turns[from][to] and router_entries[router][to]
        let first_turns = [[0, 5, 1, 1], [1, 0, 2, 2], [1, 1, 0, 5], [2, 2, 1, 0]];
        let router_entries = [[0xff_ffff, 0xff_ffff, 0x5f_ffff, 0x4f_ffff], [0x5f_ffff, 0x4f_ffff, 0xff_ffff, 0xff_ffff]];
        for from in 0..NODES {
            for to in (0..NODES).filter(|&t| t != from) {
                assert_eq!(hub_entry(from, to), first_turns[from][to], "hub {from} to {to}");
            }
        }
        for r in 0..2 {
            for to in 0..NODES {
                assert_eq!(router_entry(r, to), router_entries[r][to], "router {r} to {to}");
            }
        }
    }

    #[test]
    fn three_nodes_number_two_on_the_first_router_and_one_on_the_second() {
        let mut f = Fabric::new(3, [true, true]);
        let m = bring_up(&mut f);
        assert_eq!((m.nodes, m.count(), m.failed), (0b111, 3, 0));
        for (from, to) in [(0, 2), (2, 0), (1, 2), (2, 1), (0, 1), (1, 0)] {
            assert_eq!(deliver(&f, from, to), Some(to), "{from} to {to}");
        }
        assert!(f.regs.get(&(3, NI_STATUS)).is_none(), "no fourth Hub was touched");
        assert!(f.writes.iter().all(|&(chip, ..)| chip != 3));
    }

    /// A parked processor leaves its wait once its Hub has a number and goes straight to node 0's memory, so by then every router
    /// and every Hub's local table must be written: the node numbers are the last writes.
    fn numbers_come_last(hubs: usize) {
        let mut f = Fabric::new(hubs, [true, true]);
        bring_up(&mut f);
        let first = f.writes.iter().position(|&(chip, reg, _)| chip < NODES && reg == NI_STATUS).expect("a Hub was numbered");
        let later: Vec<_> = f.writes[first..].iter().filter(|&&(_, reg, _)| reg != NI_STATUS).collect();
        assert!(later.is_empty(), "{hubs} nodes: table writes after the first node number: {later:x?}");
        assert!(first >= 2 * hubs, "{hubs} nodes: the tables were written before the numbers");
    }

    #[test]
    fn three_nodes_are_numbered_only_after_every_table_exists() {
        numbers_come_last(3);
    }

    #[test]
    fn four_nodes_are_numbered_only_after_every_table_exists() {
        numbers_come_last(4);
    }

    #[test]
    fn two_nodes_behind_standard_routers_are_routed_not_cabled() {
        // a rack module: R1 and R2 exist, only N1 and N2 are fitted
        let mut f = Fabric::new(2, [true, true]);
        let m = bring_up(&mut f);
        assert_eq!((m.nodes, m.routers), (0b11, 0b11));
        assert_eq!(deliver(&f, 0, 1), Some(1));
        assert_eq!(deliver(&f, 1, 0), Some(0));
    }

    #[test]
    fn a_router_is_never_numbered_as_a_hub() {
        let mut f = Fabric::new(2, [true, true]);
        bring_up(&mut f);
        assert!(f.writes.iter().all(|&(chip, reg, _)| chip < NODES || reg != NI_STATUS), "no router status was written");
    }

    #[test]
    fn a_hub_straight_across_the_cable_is_node_one_with_no_tables() {
        struct Direct(Vec<(u64, u64, u64)>);
        impl Net for Direct {
            fn read(&mut self, at: Target, reg: u64) -> Option<u64> {
                (at == Target::Route(0) && reg == NI_STATUS).then_some(1 << 17)
            }
            fn write(&mut self, at: Target, reg: u64, v: u64) -> bool {
                let Target::Route(r) = at else { return false };
                self.0.push((r, reg, v));
                true
            }
        }
        let mut d = Direct(Vec::new());
        let m = bring_up(&mut d);
        assert_eq!((m.nodes, m.routers), (0b11, 0));
        assert_eq!(d.0, [(0, NI_STATUS, 1 << 17 | 1 << 8)]);
    }

    #[test]
    fn nothing_on_route_zero_is_a_single_node() {
        let mut f = Fabric::new(1, [false, false]);
        let m = bring_up(&mut f);
        assert_eq!(m, Module { nodes: 1, ..Module::default() });
        assert!(f.writes.is_empty());
    }

    #[test]
    fn a_chip_of_an_unknown_identity_is_left_alone() {
        let mut f = Fabric::new(4, [true, true]);
        f.regs.insert((R1, NI_STATUS), 0x7);
        let m = bring_up(&mut f);
        assert!(m.unknown);
        assert_eq!(m.nodes, 1);
        assert!(f.writes.is_empty());
    }

    #[test]
    fn a_node_past_a_missing_one_stays_unnumbered() {
        let mut f = Fabric::new(4, [true, true]);
        f.hubs[2] = false;
        let m = bring_up(&mut f);
        assert_eq!(m.nodes, 0b11, "N4 is not taken as node 2 or 3");
        assert!(f.writes.iter().all(|&(chip, ..)| chip != 3));
    }

    #[test]
    fn writes_nothing_accepts_are_counted_and_the_node_is_not_claimed() {
        let mut f = Fabric::new(4, [true, true]);
        f.refuse_writes = true;
        let m = bring_up(&mut f);
        assert_eq!(m.nodes, 1);
        assert!(m.failed >= 3);
    }

    #[test]
    fn the_hub_widget_is_named_only_when_a_second_hub_shares_the_crossbow() {
        let widget = |nodes| Module { nodes, ..Module::default() }.hub_widget();
        assert_eq!((widget(0b1), widget(0b11), widget(0b111), widget(0b1111)), (None, None, Some(9), Some(9)));
    }

    #[test]
    fn the_router_protection_keeps_its_permits_and_selects_the_local_table() {
        let mut f = Fabric::new(4, [true, true]);
        bring_up(&mut f);
        for r in [R1, R2] {
            let p = f.regs[&(r, ROUTER_PROTECTION)];
            assert_eq!(p & 0x3f, 0x3f, "reset permits kept");
            assert_eq!((p & META_VALID != 0, p & META_ID), (true, 0));
        }
    }
}
