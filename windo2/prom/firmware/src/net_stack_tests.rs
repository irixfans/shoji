//! The network stack against SGI's routines run under an emulator (tests/record/net_stack_stock.py): the
//! return values, the calls the code makes (heap, console, timeout, driver) and the words it changes.

use crate::net_model_tests::{self as m, Hooks};
use crate::net_stack::*;

const FIXTURE: &str = include_str!("../tests/net_stack_stock.txt");

fn setup() {
    m::bind_static(&IFACES, 0x8106_2340);
    m::bind_static(&MAC_TEXT, 0x8106_2360);
    m::bind_static(&SOCKETS, 0x8106_2380);
    m::bind_static(&UDP_FROM, 0x8106_23c8);
    m::bind_static(&ARP_CACHE, 0x8106_ea10);
    m::bind_handler(arp_timeout, "arp_timeout");
    reset_for_test();
}

fn call(name: &str, a: &[u32]) -> u32 {
    match name {
        "net_init" => net_init(),
        "find_free_interface" => find_free_interface(),
        "probe_interfaces" => {
            probe_interfaces();
            0
        }
        "net_open" => net_open(a[0]),
        "net_poll" => {
            net_poll(a[0]);
            0
        }
        "ifstrategy" => ifstrategy(a[0], a[1]),
        "net_read_status" => net_read_status(a[0]),
        "net_ioctl" => net_ioctl(a[0]),
        "net_close" => net_close(a[0]),
        "format_mac" => format_mac(a[0]),
        "net_driver_dispatch" => net_driver_dispatch(a[0], a[1]),
        "net_clear_state" => {
            net_clear_state();
            0
        }
        "socket_bind" => socket_bind(a[0]),
        "socket_find" => socket_find(a[0]),
        "free_socket" => {
            free_socket(a[0]);
            0
        }
        "socket_enqueue" => socket_enqueue(a[0], a[1], a[2]),
        "socket_dequeue" => socket_dequeue(a[0]),
        "ip_input" => {
            ip_input(a[0], a[1]);
            0
        }
        "ip_output" => ip_output(a[0], a[1], a[2]),
        "in_cksum" => in_cksum(a[0], a[1]),
        "mbuf_init" => {
            mbuf_init();
            0
        }
        "mbuf_alloc" => mbuf_alloc(),
        "mbuf_free" => {
            mbuf_free(a[0]);
            0
        }
        "arp_init" => {
            arp_init();
            0
        }
        "arp_flush" => {
            arp_flush();
            0
        }
        "arp_whohas" => {
            arp_whohas(a[0], a[1]);
            0
        }
        "arp_resolve" => {
            arp_resolve(a[0], a[1], a[2]);
            0
        }
        "arp_input" => {
            arp_input(a[0], a[1]);
            0
        }
        "arp_cache_clear" => {
            arp_cache_clear(a[0]);
            0
        }
        "arp_cache_alloc" => arp_cache_alloc(a[0]),
        other => panic!("no routine {other}"),
    }
}

const STATES: &[&str] = &["MBUFS_IN_USE", "MBUF_FREE_HEAD", "MBUF_FREE_COUNT", "MBUF_REJECTS", "IP_ID", "ARP_LAST", "ARP_EVICT"];

fn state(name: &str) -> u32 {
    match name {
        "MBUFS_IN_USE" => *MBUFS_IN_USE.get(),
        "MBUF_FREE_HEAD" => *MBUF_FREE_HEAD.get(),
        "MBUF_FREE_COUNT" => *MBUF_FREE_COUNT.get(),
        "MBUF_REJECTS" => *MBUF_REJECTS.get(),
        "IP_ID" => u32::from(*IP_ID.get()),
        "ARP_LAST" => *ARP_LAST.get(),
        "ARP_EVICT" => *ARP_EVICT.get(),
        other => panic!("no state {other}"),
    }
}

fn set_state(name: &str, v: u32) {
    match name {
        "MBUFS_IN_USE" => *MBUFS_IN_USE.get() = v,
        "MBUF_FREE_HEAD" => *MBUF_FREE_HEAD.get() = v,
        "MBUF_FREE_COUNT" => *MBUF_FREE_COUNT.get() = v,
        "MBUF_REJECTS" => *MBUF_REJECTS.get() = v,
        "IP_ID" => *IP_ID.get() = v as u16,
        "ARP_LAST" => *ARP_LAST.get() = v,
        "ARP_EVICT" => *ARP_EVICT.get() = v,
        other => panic!("cannot set {other}"),
    }
}

#[test]
fn stack_matches_the_stock_routines() {
    m::replay(FIXTURE, &Hooks { setup, call, states: STATES, state, set_state });
}
