use std::vec;
use std::vec::Vec;

use seeq8003::enet_cfg::{parse, Resources};

const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];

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
