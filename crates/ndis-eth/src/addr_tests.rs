use crate::addr::*;

const REG: Mac = [0x02, 0x00, 0x00, 0xaa, 0xbb, 0xcc];
const MACH: Mac = [0x08, 0x00, 0x69, 0x12, 0x34, 0x56];

#[test]
fn registry_overrides_the_machine() {
    assert_eq!(resolve(Some(&REG), Some(MACH)), Ok((REG, Source::Registry)));
    assert_eq!(resolve(Some(&REG), None), Ok((REG, Source::Registry)));
}

#[test]
fn machine_used_without_a_registry_value() {
    assert_eq!(resolve(None, Some(MACH)), Ok((MACH, Source::Machine)));
}

#[test]
fn nothing_to_use_is_refused_not_invented() {
    assert_eq!(resolve(None, None), Err(Refusal::NoSource));
    assert!(!Refusal::NoSource.reason().is_empty());
}

/// `NdisReadNetworkAddress` fails the same way for a missing value and one it cannot parse, so a miniport passes `None` for both and the machine's
/// address is used: a user's unparsable `NetworkAddress` is not reported (an NT limit). A value NDIS did return is never replaced.
#[test]
fn an_unparsable_registry_value_looks_absent_and_one_ndis_returned_is_never_replaced() {
    assert_eq!(resolve(None, Some(MACH)), Ok((MACH, Source::Machine)));
    assert_eq!(resolve(Some(&REG[..5]), Some(MACH)), Err(Refusal::RegistryLength));
}

#[test]
fn bad_registry_value_is_refused_even_with_a_good_machine_address() {
    assert_eq!(resolve(Some(&REG[..5]), Some(MACH)), Err(Refusal::RegistryLength));
    assert_eq!(resolve(Some(&[0; 7]), Some(MACH)), Err(Refusal::RegistryLength));
    assert_eq!(resolve(Some(&[0; 6]), Some(MACH)), Err(Refusal::RegistryInvalid(Invalid::Zero)));
    assert_eq!(resolve(Some(&[0xff; 6]), Some(MACH)), Err(Refusal::RegistryInvalid(Invalid::Broadcast)));
    assert_eq!(resolve(Some(&[0x01, 0, 0x5e, 0, 0, 1]), Some(MACH)), Err(Refusal::RegistryInvalid(Invalid::Multicast)));
}

#[test]
fn bad_machine_address_is_refused() {
    // the stock O2 PROM's eaddr stays ff:ff:ff:ff:ff:ff when the ID chip read fails
    assert_eq!(resolve(None, Some([0xff; 6])), Err(Refusal::MachineInvalid(Invalid::Broadcast)));
    assert_eq!(resolve(None, Some([0; 6])), Err(Refusal::MachineInvalid(Invalid::Zero)));
    assert_eq!(resolve(None, Some([0x03, 0, 0, 0, 0, 1])), Err(Refusal::MachineInvalid(Invalid::Multicast)));
}

#[test]
fn validity_rules() {
    assert_eq!(validate(&MACH), Ok(()));
    assert_eq!(validate(&REG), Ok(()));
    assert_eq!(validate(&[0x00, 0, 0, 0, 0, 1]), Ok(()));
    assert_eq!(validate(&[0; 6]), Err(Invalid::Zero));
    assert_eq!(validate(&[0xff; 6]), Err(Invalid::Broadcast));
    assert_eq!(validate(&[0x01, 0, 0, 0, 0, 0]), Err(Invalid::Multicast));
}

#[test]
fn parses_eaddr_text() {
    assert_eq!(parse(b"08:00:69:12:34:56"), Some(MACH));
    assert_eq!(parse(b"08:00:69:AB:cd:Ef"), Some([0x08, 0, 0x69, 0xab, 0xcd, 0xef]));
    // the PROM's text lives in an 18-byte buffer, NUL terminated
    assert_eq!(parse(b"08:00:69:12:34:56\0"), Some(MACH));
    assert_eq!(parse(b"ff:ff:ff:ff:ff:ff\0"), Some([0xff; 6]));
}

#[test]
fn rejects_malformed_text() {
    for bad in [
        &b""[..], b"\0", b"08:00:69:12:34", b"08:00:69:12:34:5", b"08:00:69:12:34:56:78", b"08-00-69-12-34-56",
        b"0800.6912.3456", b"08:00:69:12:34:5g", b"08:00:69:12:34:56 ", b" 08:00:69:12:34:56", b"8:00:69:12:34:56:",
        b"08:00:69:12:34:56\0x", b"08:00:69:12:34:+6",
    ] {
        assert_eq!(parse(bad), None, "{:?}", core::str::from_utf8(bad));
    }
}

#[test]
fn first_machine_stops_at_the_first_valid_source() {
    let mut later = 0;
    let mut a = || Some(MACH);
    let mut b = || {
        later += 1;
        Some([0x08, 0, 0x69, 9, 9, 9])
    };
    assert_eq!(first_machine(&mut [&mut a, &mut b]), Some(MACH));
    assert_eq!(later, 0, "a later source was read after an earlier one answered");
}

#[test]
fn first_machine_skips_a_source_with_no_or_a_bad_answer() {
    let mut none = || None;
    let mut bad = || Some([0xff; 6]);
    let mut good = || Some(MACH);
    assert_eq!(first_machine(&mut [&mut none, &mut bad, &mut good]), Some(MACH));
}

#[test]
fn first_machine_reports_the_first_bad_address_when_none_is_valid() {
    let mut bad = || Some([0xff; 6]);
    let mut zero = || Some([0; 6]);
    let mut none = || None;
    assert_eq!(first_machine(&mut [&mut none, &mut bad, &mut zero]), Some([0xff; 6]));
    assert_eq!(first_machine(&mut [&mut none]), None);
    assert_eq!(first_machine(&mut []), None);
}

#[test]
fn pick_reads_no_machine_source_when_the_registry_has_a_value() {
    let mut asked = 0;
    let mut src = || {
        asked += 1;
        Some(MACH)
    };
    assert_eq!(pick(Some(&REG), &mut [&mut src]), Ok((REG, Source::Registry)));
    assert_eq!(pick(Some(&REG[..5]), &mut [&mut src]), Err(Refusal::RegistryLength));
    assert_eq!(asked, 0);
}

#[test]
fn pick_falls_through_the_sources_then_refuses() {
    let mut none = || None;
    let mut good = || Some(MACH);
    assert_eq!(pick(None, &mut [&mut none, &mut good]), Ok((MACH, Source::Machine)));
    assert_eq!(pick(None, &mut [&mut none]), Err(Refusal::NoSource));
    let mut bad = || Some([0xff; 6]);
    assert_eq!(pick(None, &mut [&mut bad]), Err(Refusal::MachineInvalid(Invalid::Broadcast)));
}

/// A resource list: a memory range, then a device-specific block of `data`, then an interrupt.
fn list(data: &[u8]) -> std::vec::Vec<u8> {
    let mut v = std::vec![0u8; 8];
    v[4] = 3;
    let mut desc = |ty: u8, size: u32, body: &[u8]| {
        let mut d = [0u8; 16];
        d[0] = ty;
        d[4..8].copy_from_slice(&size.to_le_bytes());
        v.extend_from_slice(&d);
        v.extend_from_slice(body);
    };
    desc(3, 0x10, &[]);
    desc(5, data.len() as u32, data);
    desc(2, 0, &[]);
    v
}

#[test]
fn resource_list_gives_the_six_byte_block() {
    assert_eq!(from_resource_list(&list(&MACH)), Some(MACH));
}

#[test]
fn resource_list_ignores_blocks_of_other_sizes_and_short_lists() {
    assert_eq!(from_resource_list(&list(&MACH[..5])), None);
    assert_eq!(from_resource_list(&list(&[1; 8])), None);
    assert_eq!(from_resource_list(&list(&MACH)[..30]), None);
    assert_eq!(from_resource_list(&[]), None);
    // a block that claims more data than the list holds
    let mut l = list(&MACH);
    l[8 + 16 + 4] = 0xff;
    assert_eq!(from_resource_list(&l), None);
}

#[test]
fn registry_value_is_a_resource_list_behind_the_interface_type_and_bus_number() {
    let mut v = std::vec![0u8; 8];
    v.extend_from_slice(&list(&MACH));
    assert_eq!(from_registry_value(&v), Some(MACH));
    assert_eq!(from_registry_value(&list(&MACH)), None, "a bare list has no such header");
    assert_eq!(from_registry_value(&[0; 4]), None);
}
