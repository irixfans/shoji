//! The network loaders against SGI's routines run under an emulator (tests/record/net_boot.py): the
//! return values, the calls the code makes (heap, console, timeout, the device) and the words it changes.

use crate::net_boot::*;
use crate::net_model_tests::{self as m, Hooks};

const FIXTURE: &str = include_str!("../tests/net_boot_stock.txt");

fn setup() {
    m::bind_static(&RECORDS, 0x8106_f788);
    m::bind_handler(wait_timeout, "wait_timeout");
    *TRANSACTION.get() = 0;
}

fn call(name: &str, a: &[u32]) -> u32 {
    match name {
        "tftp_helper" => {
            tftp_helper();
            0
        }
        "tftp_init" => {
            tftp_init();
            0
        }
        "tftp_dispatch" => tftp_dispatch(a[0]),
        "bootpopen" => bootpopen(a[0]),
        "bootpread" => bootpread(a[0]),
        "bootpclose" => bootpclose(a[0]),
        "bootp_build" => {
            bootp_build(a[0], a[1], a[2], a[3], a[4]);
            0
        }
        "bootp_exchange" => bootp_exchange(a[0], a[1], a[2]),
        "bootp_accept" => bootp_accept(a[0], a[1], a[2] as i32),
        "tftp_open" => tftp_open(a[0]),
        "tftpread" => tftpread(a[0]),
        "tftp_wait" => tftp_wait(a[0]),
        "tftprecv" => tftprecv(a[0], a[1], a[2] as i32),
        "tftpack" => {
            tftpack(a[0]);
            0
        }
        "tftpabort" => {
            tftpabort(a[0]);
            0
        }
        "get_rand" => get_rand(a[0] as i32, a[1] as i32),
        "read_status" => read_status(a[0]),
        "file_information" => file_information(a[0]),
        "tpd_valid" => tpd_valid(a[0]),
        "tpd_find" => tpd_find(a[0], a[1], a[2]),
        "tpd_list" => {
            tpd_list(a[0]);
            0
        }
        "tpd_swap" => {
            tpd_swap(a[0]);
            0
        }
        other => panic!("no routine {other}"),
    }
}

const STATES: &[&str] = &["TRANSACTION"];

fn state(name: &str) -> u32 {
    assert_eq!(name, "TRANSACTION");
    *TRANSACTION.get()
}

fn set_state(name: &str, v: u32) {
    assert_eq!(name, "TRANSACTION");
    *TRANSACTION.get() = v;
}

#[test]
fn loaders_match_the_stock_routines() {
    m::replay(FIXTURE, &Hooks { setup, call, states: STATES, state, set_state });
}
