extern crate std;
use std::vec;
use std::vec::Vec;

use seeq8003::enet::{filter, Stats, RING, SLOT};
use seeq8003::enet_cfg::{parse, Resources};
use seeq8003::enet_info::*;

const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];
const K: Consts = Consts { medium_802_3: 0, hardware_ready: 0, media_connected: 0, mac_options: 0x0f, driver_version: 0x0300 };
const NUMS: [u32; 3] = [0x0001_0101, 0x0001_0102, 0x0101_0101];

fn ask(oid: Oid, s: &Settings, stats: Stats, cap: usize) -> (Reply, Vec<u8>) {
    let a = Adapter { mac: MAC, settings: s, stats, supported: &NUMS, k: K };
    let mut out = vec![0xee; cap];
    let r = query(oid, &a, &mut out);
    (r, out)
}

fn u32le(v: &[u8]) -> u32 {
    u32::from_le_bytes(v[..4].try_into().unwrap())
}

#[test]
fn counters_answer_from_the_stats() {
    let st = Stats { tx_ok: 1, rx_ok: 2, tx_err: 3, rx_err: 4, rx_no_buffer: 5, rx_align: 6, collisions: 7, max_collisions: 8, late_collisions: 9, ..Default::default() };
    let s = Settings::new();
    for (oid, want) in [
        (Oid::XmitOk, 1), (Oid::RcvOk, 2), (Oid::XmitError, 3), (Oid::RcvError, 4), (Oid::RcvNoBuffer, 5),
        (Oid::RcvErrorAlignment, 6), (Oid::XmitOneCollision, 7), (Oid::XmitMoreCollisions, 17),
    ] {
        let (r, out) = ask(oid, &s, st, 4);
        assert_eq!(r, Reply::Written(4), "{oid:?}");
        assert_eq!(u32le(&out), want, "{oid:?}");
    }
}

#[test]
fn addresses_and_vendor() {
    let s = Settings::new();
    for oid in [Oid::PermanentAddress, Oid::CurrentAddress] {
        let (r, out) = ask(oid, &s, Stats::default(), 6);
        assert_eq!((r, &out[..]), (Reply::Written(6), &MAC[..]));
    }
    let (_, out) = ask(Oid::VendorId, &s, Stats::default(), 4);
    assert_eq!(&out[..], &[0x08, 0x00, 0x69, 0x00]);
    let (r, out) = ask(Oid::VendorDescription, &s, Stats::default(), 64);
    let Reply::Written(n) = r else { panic!() };
    assert_eq!(out[n - 1], 0);
    assert!(out[..n - 1].starts_with(b"SGI"));
}

#[test]
fn fixed_answers() {
    let s = Settings::new();
    let q = |o| u32le(&ask(o, &s, Stats::default(), 4).1);
    assert_eq!(q(Oid::MaximumFrameSize), 1500);
    assert_eq!(q(Oid::MaximumLookahead), 1500);
    assert_eq!(q(Oid::MaximumTotalSize), 1514);
    assert_eq!(q(Oid::LinkSpeed), 100_000);
    assert_eq!(q(Oid::TransmitBufferSpace), (RING * SLOT) as u32);
    assert_eq!(q(Oid::MacOptions), 0x0f);
    assert_eq!(q(Oid::MaximumListSize), 32);
    assert_eq!(q(Oid::CurrentLookahead), 1500);
    let (r, out) = ask(Oid::DriverVersion, &s, Stats::default(), 2);
    assert_eq!((r, &out[..]), (Reply::Written(2), &[0x00, 0x03][..]));
}

#[test]
fn a_short_buffer_reports_the_size_needed_and_is_left_alone() {
    let s = Settings::new();
    let (r, out) = ask(Oid::XmitOk, &s, Stats::default(), 3);
    assert_eq!(r, Reply::TooShort(4));
    assert_eq!(out, [0xee; 3]);
    assert_eq!(ask(Oid::CurrentAddress, &s, Stats::default(), 5).0, Reply::TooShort(6));
    assert_eq!(ask(Oid::SupportedList, &s, Stats::default(), 11).0, Reply::TooShort(12));
}

#[test]
fn the_supported_list_is_the_numbers_the_driver_gave() {
    let (r, out) = ask(Oid::SupportedList, &Settings::new(), Stats::default(), 12);
    assert_eq!(r, Reply::Written(12));
    assert_eq!(u32le(&out), NUMS[0]);
    assert_eq!(u32le(&out[8..]), NUMS[2]);
}

#[test]
fn a_set_only_option_cannot_be_queried() {
    assert_eq!(ask(Oid::ProtocolOptions, &Settings::new(), Stats::default(), 4).0, Reply::NotSupported);
}

#[test]
fn packet_filter_set_validates_and_reports_a_change() {
    let mut s = Settings::new();
    let f = (filter::DIRECTED | filter::BROADCAST).to_le_bytes();
    assert_eq!(s.set(Oid::CurrentPacketFilter, &f), Ok(Set::FilterChanged));
    assert_eq!(s.set(Oid::CurrentPacketFilter, &f), Ok(Set::Done));
    assert_eq!(u32le(&ask(Oid::CurrentPacketFilter, &s, Stats::default(), 4).1), 9);
    assert_eq!(s.set(Oid::CurrentPacketFilter, &[1, 0]), Err(SetError::InvalidLength));
    // source routing is a token-ring bit
    assert_eq!(s.set(Oid::CurrentPacketFilter, &0x10u32.to_le_bytes()), Err(SetError::NotSupported));
    assert_eq!(s.filter, 9, "a refused set changes nothing");
}

#[test]
fn lookahead_set_is_bounded() {
    let mut s = Settings::new();
    assert_eq!(s.set(Oid::CurrentLookahead, &128u32.to_le_bytes()), Ok(Set::Done));
    assert_eq!(u32le(&ask(Oid::CurrentLookahead, &s, Stats::default(), 4).1), 128);
    assert_eq!(s.set(Oid::CurrentLookahead, &1501u32.to_le_bytes()), Err(SetError::InvalidData));
    assert_eq!(s.lookahead, 128);
}

#[test]
fn multicast_list_set_validates_and_round_trips() {
    let mut s = Settings::new();
    let a = [0x01, 0x00, 0x5e, 0, 0, 1];
    let b = [0x33, 0x33, 0, 0, 0, 2];
    let both: Vec<u8> = [a, b].concat();
    assert_eq!(s.set(Oid::MulticastList, &both), Ok(Set::Done));
    let (r, out) = ask(Oid::MulticastList, &s, Stats::default(), 64);
    assert_eq!((r, &out[..12]), (Reply::Written(12), &both[..]));
    assert_eq!(s.set(Oid::MulticastList, &both[..7]), Err(SetError::InvalidLength));
    assert_eq!(s.set(Oid::MulticastList, &MAC), Err(SetError::InvalidData), "a unicast address");
    assert_eq!(s.multicast().len(), 2, "refused sets change nothing");
    assert_eq!(s.set(Oid::MulticastList, &vec![0x01; 6 * 33]), Err(SetError::MulticastFull));
    assert_eq!(s.set(Oid::MulticastList, &[]), Ok(Set::Done));
    assert!(s.multicast().is_empty());
}

#[test]
fn other_sets_are_refused() {
    let mut s = Settings::new();
    assert_eq!(s.set(Oid::ProtocolOptions, &[0; 4]), Ok(Set::Done));
    assert_eq!(s.set(Oid::CurrentAddress, &MAC), Err(SetError::NotSupported));
    assert_eq!(s.set(Oid::LinkSpeed, &[0; 4]), Err(SetError::NotSupported));
}

// ---- resources ----

fn le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

fn desc(ty: u8, a: u32, b: u32, c: u32) -> Vec<u8> {
    let mut d = vec![ty, 1, 0, 0];
    d.extend(le(a));
    d.extend(le(b));
    d.extend(le(c));
    d
}

fn list(descs: Vec<Vec<u8>>, count: u32) -> Vec<u8> {
    let mut l = vec![0, 0, 0, 0];
    l.extend(le(count));
    for d in descs {
        l.extend(d);
    }
    l
}

#[test]
fn the_tree_resources_are_found_in_any_order() {
    let mut mac_desc = desc(5, 6, 0, 0);
    mac_desc.extend(MAC);
    let l = list(
        vec![
            desc(3, 0x1fb9_4000, 0, 0x4000),
            desc(2, 0, 3, 1),
            mac_desc.clone(),
            desc(3, 0x1fbd_4000, 0, 0x100),
        ],
        4,
    );
    let r = parse(&l);
    assert_eq!(r, Resources { channels: Some((0x1fb9_4000, 0x4000)), chip: Some((0x1fbd_4000, 0x100)), irq: Some((0, 3)), mac: Some(MAC) });
    // the chip window first gives the same answer
    let l = list(vec![desc(3, 0x1fbd_4000, 0, 0x100), desc(3, 0x1fb9_4000, 0, 0x4000), mac_desc, desc(2, 0, 3, 1)], 4);
    assert_eq!(parse(&l), r);
}

#[test]
fn a_device_block_that_is_not_six_bytes_is_not_an_address_and_is_stepped_over() {
    let mut odd = desc(5, 8, 0, 0);
    odd.extend([0xaa; 8]);
    let l = list(vec![odd, desc(2, 0, 3, 1)], 2);
    let r = parse(&l);
    assert_eq!(r.mac, None);
    assert_eq!(r.irq, Some((0, 3)), "the walk resumed after the block's data");
}

#[test]
fn a_truncated_or_empty_list_gives_what_was_read() {
    assert_eq!(parse(&[]), Resources::default());
    let mut l = list(vec![desc(2, 0, 3, 1), desc(3, 0x1fb9_4000, 0, 0x4000)], 2);
    l.truncate(8 + 16 + 10);
    assert_eq!(parse(&l), Resources { irq: Some((0, 3)), ..Default::default() });
    // a count larger than the data
    assert_eq!(parse(&list(vec![desc(2, 0, 3, 1)], 5)).irq, Some((0, 3)));
}

#[test]
fn a_memory_range_above_4_gib_is_ignored() {
    let l = list(vec![desc(3, 0x1000, 1, 0x4000)], 1);
    assert_eq!(parse(&l).channels, None);
}
