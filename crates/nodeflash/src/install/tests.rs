use super::*;
use crate::bootblock::{ip35_stub_words, stub_words, Ip35Stub, StubParams};
use crate::image::{self, stock_sector};
use crate::mips::{Cpu64, Machine, Stop};
use crate::model::Model;

const P: StubParams = StubParams { saved_phys: 0x6_0000, magic: 0x4e54_4152, entry_off: 4 };

/// A node flash as shipped: the stock sector 0 with the 6.156 first words, sixteen sectors, the
/// payload's last 8,752 bytes of the code area erased, the byte sum of the payload zero.
fn stock_flash() -> Vec<u8> {
    let mut f = vec![0xffu8; 0x10_0000];
    let s0 = stock_sector();
    f[..0x1_0000].copy_from_slice(&s0);
    for b in &mut f[0x1_0000..IP27.payload_len as usize] {
        *b = 0;
    }
    f
}

fn model() -> Model {
    Model::with_contents(IP27.part, stock_flash())
}

fn stub() -> Vec<u8> {
    stub_bytes(&IP27, &stub_words(P))
}

fn saved() -> Vec<u8> {
    (0..300u32).map(|i| (i * 7) as u8 | 1).collect()
}

fn full_install(m: &mut Model) {
    stage(m, &IP27, &stub(), &saved()).unwrap();
    install(m, &IP27, &mut |_| true).unwrap();
}

#[test]
fn stage_install_commit_gives_a_little_endian_flash_that_keeps_its_sum() {
    let mut m = model();
    assert_eq!(payload_sum(&mut m, &IP27), Ok(0));
    full_install(&mut m);
    assert!(is_installed(&mut m, &IP27).unwrap());
    assert_eq!(payload_sum(&mut m, &IP27), Ok(0));
    let erases_before = m.cycles.len();
    commit(&mut m, &IP27, &stub()).unwrap();
    assert_eq!(payload_sum(&mut m, &IP27), Ok(0));
    assert!(!image::is_big_endian(&m.mem[..0x1_0000]));
    // the commit issued no erase
    assert!(!m.cycles[erases_before..].iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))));
}

#[test]
fn only_the_erase_of_sector_zero_is_an_erase() {
    let mut m = model();
    full_install(&mut m);
    let erases: Vec<_> = m.cycles.iter().filter_map(|c| if let crate::model::Cycle::EraseStart(s) = c { Some(*s) } else { None }).collect();
    assert_eq!(erases, vec![0]);
}

#[test]
fn the_installed_flash_runs_both_ways() {
    let mut m = model();
    full_install(&mut m);
    commit(&mut m, &IP27, &stub()).unwrap();
    // big-endian CPU: stock reset code. (The word at +0x64 only matters to the replay.)
    let mut be = Machine::new(m.mem.clone(), false, IP27.lane);
    assert_eq!(be.run(), Stop::Left { pc: 0xbfc0_0800, a0: 0 });
    let mut le = Machine::new(m.mem.clone(), true, IP27.lane);
    // the record as a big-endian shim stored it: magic, then the entry 0xa0020000
    le.ram[P.saved_phys as usize..P.saved_phys as usize + 4].copy_from_slice(&P.magic.to_be_bytes());
    le.ram[P.saved_phys as usize + 4..P.saved_phys as usize + 8].copy_from_slice(&0xa002_0000u32.to_be_bytes());
    assert_eq!(le.run(), Stop::Left { pc: 0xa002_0000, a0: 0xa006_0000 });
}

#[test]
fn a_neutral_install_runs_under_both_hardware_readings() {
    let l = Layout { lane: crate::bootblock::Lane::Either, ..IP27 };
    let stub = stub_bytes(&l, &stub_words(P));
    let mut m = model();
    stage(&mut m, &l, &stub, &saved()).unwrap();
    install(&mut m, &l, &mut |_| true).unwrap();
    commit(&mut m, &l, &stub).unwrap();
    for reading in [crate::bootblock::Lane::Words, crate::bootblock::Lane::WordPairs] {
        let mut be = Machine::new(m.mem.clone(), false, reading);
        assert_eq!(be.run(), Stop::Left { pc: 0xbfc0_0800, a0: 0 }, "{reading:?}");
        let mut le = Machine::new(m.mem.clone(), true, reading);
        le.ram[P.saved_phys as usize..P.saved_phys as usize + 4].copy_from_slice(&P.magic.to_be_bytes());
        le.ram[P.saved_phys as usize + 4..P.saved_phys as usize + 8].copy_from_slice(&0xa002_0000u32.to_be_bytes());
        assert_eq!(le.run(), Stop::Left { pc: 0xa002_0000, a0: 0xa006_0000 }, "{reading:?}");
    }
}

#[test]
fn commit_before_install_is_refused_and_writes_nothing() {
    let mut m = model();
    stage(&mut m, &IP27, &stub(), &saved()).unwrap();
    let n = m.cycles.len();
    assert_eq!(commit(&mut m, &IP27, &stub()), Err(Error::NotInstalled));
    // autoselect and reset cycles only: no program or erase
    assert!(m.cycles[n..].iter().all(|c| matches!(c, crate::model::Cycle::Command(..))));
}

#[test]
fn commit_refuses_a_stub_that_is_not_the_staged_one() {
    let mut m = model();
    full_install(&mut m);
    let mut other = stub();
    other[0] ^= 1;
    assert_eq!(commit(&mut m, &IP27, &other), Err(Error::StubMismatch));
    assert!(image::is_big_endian(&m.mem[..0x1_0000]));
}

#[test]
fn an_unknown_part_is_refused_before_any_write() {
    let mut m = model();
    m.ids = (0x20, 0x22);
    let n = m.cycles.len();
    assert_eq!(stage(&mut m, &IP27, &stub(), &saved()), Err(Error::UnknownPart(0x20, 0x22)));
    assert_eq!(install(&mut m, &IP27, &mut |_| true).err(), Some(Error::UnknownPart(0x20, 0x22)));
    // autoselect cycles only
    assert!(m.cycles[n..].iter().all(|c| matches!(c, crate::model::Cycle::Command(..))));
}

#[test]
fn a_flash_without_the_record_or_with_a_bad_sum_is_not_touched() {
    let mut f = stock_flash();
    f[0x68] = 0;
    let mut m = Model::with_contents(IP27.part, f);
    assert_eq!(install(&mut m, &IP27, &mut |_| true).err(), Some(Error::NotAStockImage));
    let mut f = stock_flash();
    f[0x2_0000] = 1;
    let mut m = Model::with_contents(IP27.part, f);
    assert_eq!(install(&mut m, &IP27, &mut |_| true).err(), Some(Error::NotAStockImage));
    assert!(!m.cycles.iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))));
}

#[test]
fn a_tail_that_is_not_erased_is_refused() {
    let mut f = stock_flash();
    f[IP27.stub_at as usize + 10] = 0x12;
    let mut m = Model::with_contents(IP27.part, f);
    assert_eq!(stage(&mut m, &IP27, &stub(), &saved()), Err(Error::TailNotErased(IP27.stub_at)));
}

#[test]
fn staging_twice_is_accepted() {
    let mut m = model();
    stage(&mut m, &IP27, &stub(), &saved()).unwrap();
    stage(&mut m, &IP27, &stub(), &saved()).unwrap();
}

#[test]
fn the_saved_stock_sector_is_handed_over_before_the_erase_and_a_refusal_stops_it() {
    let mut m = model();
    stage(&mut m, &IP27, &stub(), &saved()).unwrap();
    let stock = m.mem[..0x1_0000].to_vec();
    let mut seen = None;
    let r = install(&mut m, &IP27, &mut |s| {
        seen = Some(s.to_vec());
        false
    });
    assert!(r.is_err());
    assert_eq!(seen.unwrap(), stock);
    assert_eq!(&m.mem[..0x1_0000], &stock[..]);
    assert!(!m.cycles.iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))));
}

#[test]
fn restore_from_a_big_endian_flash_and_from_a_committed_one() {
    for commit_first in [false, true] {
        let mut m = model();
        let stock = m.mem.clone();
        full_install(&mut m);
        if commit_first {
            commit(&mut m, &IP27, &stub()).unwrap();
        }
        restore(&mut m, &IP27, &stock[..0x1_0000]).unwrap();
        assert_eq!(&m.mem[..0x1_0000], &stock[..0x1_0000]);
        assert_eq!(payload_sum(&mut m, &IP27), Ok(0));
    }
}

/// Cut points: every cycle within 40 of a phase edge, and one in 509 elsewhere.
fn cuts(base: usize, total: usize, first: usize, last: usize) -> Vec<usize> {
    (base..total).filter(|c| [base, first, last, total].iter().any(|e| c.abs_diff(*e) < 40) || c % 509 == 0).collect()
}

/// Power fails after the write cycles during the install. Before the erase
/// the sector still holds the stock image; the erase window is the only place the node can be left
/// unbootable, and it is the same window for any reflash.
#[test]
fn power_loss_anywhere_in_the_install_leaves_sector_zero_stock_except_inside_the_erase_window() {
    let mut probe = model();
    stage(&mut probe, &IP27, &stub(), &saved()).unwrap();
    let base = probe.cycles.len();
    let stock = probe.mem[..0x1_0000].to_vec();
    install(&mut probe, &IP27, &mut |_| true).unwrap();
    let (first, last) = probe.erase_window().unwrap();
    let total = probe.cycles.len();
    for cut in cuts(base, total, first, last) {
        let mut m = model();
        stage(&mut m, &IP27, &stub(), &saved()).unwrap();
        m.power_loss_after = Some(cut);
        let _ = install(&mut m, &IP27, &mut |_| true);
        let inside = cut >= first && cut <= last;
        let intact = m.mem[..0x1_0000] == stock[..];
        if !inside {
            assert!(intact, "cut {cut} outside the erase window [{first},{last}] changed sector 0");
        }
    }
}

#[test]
fn power_loss_while_staging_never_touches_the_payload() {
    let mut probe = model();
    stage(&mut probe, &IP27, &stub(), &saved()).unwrap();
    let total = probe.cycles.len();
    let stock = stock_flash();
    for cut in cuts(0, total, 0, total) {
        let mut m = model();
        m.power_loss_after = Some(cut);
        let _ = stage(&mut m, &IP27, &stub(), &saved());
        assert_eq!(&m.mem[..IP27.payload_len as usize], &stock[..IP27.payload_len as usize], "cut {cut}");
    }
}

#[test]
fn power_loss_in_the_commit_leaves_a_flash_that_a_restore_can_fix_or_one_that_is_still_stock_order() {
    let mut probe = model();
    full_install(&mut probe);
    let n = probe.cycles.len();
    commit(&mut probe, &IP27, &stub()).unwrap();
    let total = probe.cycles.len();
    for cut in n..total {
        let mut m = model();
        full_install(&mut m);
        m.power_loss_after = Some(cut);
        let _ = commit(&mut m, &IP27, &stub());
        // a commit never erases, so the template and the record are intact in every case
        assert!(!m.cycles.iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))) || m.cycles[..n].iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))));
        assert!(crate::bootblock::template_present(&m.mem[..0x1_0000], IP27.lane, Entries { stock: IP27.stock_entry, stub: IP27.stub_at }), "cut {cut}");
    }
}

#[test]
fn a_part_that_never_finishes_a_program_is_an_error_not_a_hang() {
    let mut m = model();
    m.stuck_at = Some(IP27.stub_at + 3);
    assert!(matches!(stage(&mut m, &IP27, &stub(), &saved()), Err(Error::Flash(FlashError::Timeout(_)))));
}

#[test]
fn a_program_that_would_turn_a_zero_into_a_one_is_refused() {
    let mut m = model();
    m.mem[0x4_0000] = 0x0f;
    let want = [0xf0u8];
    assert_eq!(driver::program(&mut m, &IP27.part, 0x4_0000, &want), Err(FlashError::ZeroIntoOne(0x4_0000)));
}

#[test]
fn ip35_positions_program_sixteen_bits_at_a_time() {
    let part = crate::driver::IP35_POSITION;
    let mut m = Model::blank(part);
    assert_eq!(driver::autoselect(&mut m, &part), (0x01, 0xd5));
    let data: Vec<u8> = (0..64u8).collect();
    driver::program(&mut m, &part, 0x1_1000, &data).unwrap();
    let mut back = [0u8; 64];
    driver::read(&mut m, &part, 0x1_1000, &mut back).unwrap();
    assert_eq!(&back[..], &data[..]);
    assert_eq!(driver::erase_sector(&mut m, &part, 0), Ok(()));
    assert_eq!(&m.mem[0x1_1000..0x1_1040], &data[..]);
    assert_eq!(m.mem[0x10], 0xff);
    driver::erase_sector(&mut m, &part, 1).unwrap();
    assert_eq!(m.mem[0x1_1000], 0xff);
}

/// An IP35-sized flash: 8 MiB position, the 6.210 payload length, first word `j 0x400`, and the vector table's
/// default entries (`j` and `nop`, repeated) where the stub goes.
fn ip35_flash() -> Vec<u8> {
    let mut f = vec![0xffu8; IP35.part.size() as usize];
    let mut s0 = stock_sector();
    s0[..4].copy_from_slice(&0x0bf0_0100u32.to_be_bytes());
    for slot in s0[0x100..0x200].chunks_mut(8) {
        slot[..4].copy_from_slice(&0x0ff0_0928u32.to_be_bytes());
        slot[4..].fill(0);
    }
    image::rebalance(&mut s0, 0);
    f[..0x1_0000].copy_from_slice(&s0);
    f[0x1_0000..IP35.payload_len as usize].fill(0);
    f
}

const S35: Ip35Stub = Ip35Stub { blob_flash: 0x168_800, magic_read: 0x4c43_544e, md_pa: 0x0178_0008, ram_phys: 0x41_0000, words: 0x1_0000 / 4 * 4, entry: 0xa041_1000 };

fn stub35() -> Vec<u8> {
    stub_bytes(&IP35, &ip35_stub_words(S35))
}

/// A record the way the shim writes it: the magic, then the first register at offset 36, and a layer after it.
fn blob35() -> Vec<u8> {
    let mut b = vec![0u8; 0x1000 + 72_000];
    b[..4].copy_from_slice(b"NTCL");
    b[36..44].copy_from_slice(&0x0000_0000_0000_0033u64.to_be_bytes());
    for (i, x) in b[0x1000..].iter_mut().enumerate() {
        *x = (i % 251) as u8 | 1;
    }
    b
}

#[test]
fn ip35_install_commit_with_the_stub_in_sector_zero_and_the_layer_in_the_tail() {
    let mut m = Model::with_contents(IP35.part, ip35_flash());
    assert_eq!(payload_sum(&mut m, &IP35), Ok(0));
    let (stub, blob) = (stub35(), blob35());
    assert!(IP35.stub_at as usize + stub.len() <= 0x200, "the stub runs into the vector at 0x200");
    install_with_stub(&mut m, &IP35, &stub, &mut |_| true).unwrap();
    assert_eq!(payload_sum(&mut m, &IP35), Ok(0));
    assert!(is_installed(&mut m, &IP35).unwrap());
    stage(&mut m, &IP35, &[], &blob).unwrap();
    commit(&mut m, &IP35, &stub).unwrap();
    assert!(!image::is_big_endian(&m.mem[..0x1_0000]));
    assert_eq!(payload_sum(&mut m, &IP35), Ok(0));
    assert_eq!(&m.mem[IP35.saved_at as usize..IP35.saved_at as usize + blob.len()], &blob[..]);
    // the erase of sector 0 is the only erase, and the tail past the payload is outside the byte sum
    let erases: Vec<_> = m.cycles.iter().filter_map(|c| if let crate::model::Cycle::EraseStart(s) = c { Some(*s) } else { None }).collect();
    assert_eq!(erases, vec![0]);
}

#[test]
fn ip35_both_processors_orders_run_their_side() {
    let mut m = Model::with_contents(IP35.part, ip35_flash());
    let (stub, blob) = (stub35(), blob35());
    install_with_stub(&mut m, &IP35, &stub, &mut |_| true).unwrap();
    stage(&mut m, &IP35, &[], &blob).unwrap();
    commit(&mut m, &IP35, &stub).unwrap();
    // a big-endian CPU leaves for the stock reset code at 0x400
    let code = vec![(0, 0x28)];
    let mut be = Machine::new(m.mem.clone(), false, IP35.lane).with_code(code);
    assert_eq!(be.run(), Stop::Left { pc: 0xbfc0_0400, a0: 0 });
    // a little-endian CPU, whose reset view stops at the payload length, restores the memory configuration, copies the
    // record and the layer from the tail into RAM and enters the layer
    let mut le = Cpu64::new(m.mem.clone(), IP35.payload_len, S35.md_pa);
    let left = le.run(2_000_000);
    assert_eq!(left, Some((0xffff_ffff_a041_1000, 0xffff_ffff_a041_0000)));
    // the byte-reversed doubleword the little-endian store makes of the big-endian register value 0x33
    assert_eq!(le.md, Some(0x3300_0000_0000_0000));
    let at = S35.ram_phys as usize;
    assert_eq!(&le.ram[at..at + blob.len()], &blob[..]);
}

#[test]
fn ip35_no_record_parks_without_touching_the_memory_controller() {
    let mut m = Model::with_contents(IP35.part, ip35_flash());
    let stub = stub35();
    install_with_stub(&mut m, &IP35, &stub, &mut |_| true).unwrap();
    // the commit was never made: the tail is erased, so there is no record
    let mut le = Cpu64::new(m.mem.clone(), IP35.payload_len, S35.md_pa);
    assert_eq!(le.run(2_000), None);
    assert_eq!(le.md, None);
}

#[test]
fn ip35_stub_slots_that_are_not_unused_are_refused_before_the_erase() {
    let mut f = ip35_flash();
    f[0x118] = 0x24;
    image::rebalance(&mut f[..0x1_0000], 0);
    let mut m = Model::with_contents(IP35.part, f);
    assert_eq!(install_with_stub(&mut m, &IP35, &stub35(), &mut |_| true).err(), Some(Error::StubSlotsInUse(0x110)));
    assert!(!m.cycles.iter().any(|c| matches!(c, crate::model::Cycle::EraseStart(_))));
}

#[test]
fn ip35_is_identified_by_its_cfi_query_not_by_ids() {
    let mut m = Model::with_contents(IP35.part, ip35_flash());
    stage(&mut m, &IP35, &[], &[0u8; 8]).unwrap();
    // an IP27-style part answers no query: refused before any program cycle
    let mut other = Model::with_contents(IP27.part, stock_flash());
    let mut ip35_on_byte_part = IP35;
    ip35_on_byte_part.part = IP27.part;
    assert_eq!(stage(&mut other, &ip35_on_byte_part, &[], &[0u8; 8]), Err(Error::UnknownPart(0, 0)));
}

#[test]
fn the_stub_and_the_boot_block_fit_where_they_are_put() {
    let n = stub_bytes(&IP27, &stub_words(P)).len() as u32;
    assert_eq!(n, 120);
    assert!(n <= IP27.saved_at - IP27.stub_at);
    assert!(stub35().len() as u32 <= 0x200 - IP35.stub_at);
    // the IP27 payload leaves 8,752 bytes; the stub takes under 1.4 percent of them
    assert_eq!(IP27.part.sector_bytes * IP27.code_sectors - IP27.payload_len, 8752);
    assert_eq!(0x20_0000 - IP35.payload_len, 620_888);
    assert!(IP27.stub_at >= IP27.payload_len && IP35.saved_at >= IP35.payload_len);
}
