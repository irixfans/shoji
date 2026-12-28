use crate::enet_cfg::{parse, DESC, HEADER, TYPE_DEVICE_SPECIFIC};
use ndis_eth::addr::{pick, Invalid, Mac, Refusal, Source};

const NODE: Mac = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];
const REG: Mac = [0x02, 0x00, 0x00, 0xaa, 0xbb, 0xcc];

/// A resource list holding one device-specific block of `data`.
fn list(data: &[u8; 6]) -> [u8; HEADER + DESC + 6] {
    let mut v = [0u8; HEADER + DESC + 6];
    v[4] = 1;
    v[HEADER] = TYPE_DEVICE_SPECIFIC;
    v[HEADER + 4] = 6;
    v[HEADER + DESC..].copy_from_slice(data);
    v
}

fn station(registry: Option<&[u8]>, node: Option<Mac>) -> Result<(Mac, Source), Refusal> {
    pick(registry, &mut [&mut || node])
}

#[test]
fn the_registry_address_wins_over_the_nodes_block() {
    let node = parse(&list(&NODE)).mac;
    assert_eq!(node, Some(NODE));
    assert_eq!(station(Some(&REG), node), Ok((REG, Source::Registry)));
}

#[test]
fn the_nodes_block_is_used_without_a_registry_value() {
    assert_eq!(station(None, parse(&list(&NODE)).mac), Ok((NODE, Source::Machine)));
}

#[test]
fn a_bad_registry_value_is_not_replaced_by_the_nodes_block() {
    let node = parse(&list(&NODE)).mac;
    assert_eq!(station(Some(&[0; 6]), node), Err(Refusal::RegistryInvalid(Invalid::Zero)));
}

/// NDIS reports an unparsable value as absent; one it returns with the wrong length is malformed and refused.
#[test]
fn an_absent_registry_value_falls_back_and_a_malformed_one_is_refused() {
    let node = parse(&list(&NODE)).mac;
    assert_eq!(station(None, node), Ok((NODE, Source::Machine)));
    assert_eq!(station(Some(&REG[..5]), node), Err(Refusal::RegistryLength));
    assert_eq!(station(Some(&[]), node), Err(Refusal::RegistryLength));
}

#[test]
fn no_block_and_no_registry_value_is_a_refusal() {
    assert_eq!(parse(&[0; HEADER]).mac, None);
    assert_eq!(station(None, None), Err(Refusal::NoSource));
    assert_eq!(station(None, parse(&list(&[0xff; 6])).mac), Err(Refusal::MachineInvalid(Invalid::Broadcast)));
}

#[test]
fn a_device_block_of_another_size_is_skipped_and_the_next_six_byte_block_is_the_address() {
    let mut v = [0u8; HEADER + DESC + 4 + DESC + 6];
    v[4] = 2;
    v[HEADER] = TYPE_DEVICE_SPECIFIC;
    v[HEADER + 4] = 4;
    let second = HEADER + DESC + 4;
    v[second] = TYPE_DEVICE_SPECIFIC;
    v[second + 4] = 6;
    v[second + DESC..].copy_from_slice(&NODE);
    assert_eq!(parse(&v).mac, Some(NODE));
}
