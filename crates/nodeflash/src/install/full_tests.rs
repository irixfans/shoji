use super::*;
use crate::driver::{Part, Unit};
use crate::image::{put_be32, MODE_WORD, RECORD, SIGNATURE, SIGNATURE_AT};
use crate::install::tests::{cuts, ip35_flash, stock_flash};
use crate::install::{Layout, IP27, IP35};
use crate::model::{Cycle, Model};

/// A part of the IP27's shape with 1 KiB sectors, so a sweep over every sector of the code area stays fast.
const SMALL: Layout = Layout {
    part: Part { unit: Unit::Byte, unlock0: 0x5555, unlock1: 0x2aaa, sector_bytes: 0x400, sectors: 16 },
    payload_len: 13 * 0x400 + 0x230,
    code_sectors: 14,
    ..IP27
};

fn noise(seed: u32, n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_add(seed).wrapping_mul(2_654_435_761) >> 24) as u8 | 1).collect()
}

/// A record the way a board has it: signature, a mode word and clock bytes of the board's own.
fn put_record(s0: &mut [u8], mode: u32, clocks: u8) {
    s0[RECORD..RECORD + 0x50].fill(clocks);
    put_be32(s0, MODE_WORD, mode);
    s0[SIGNATURE_AT..SIGNATURE_AT + 8].copy_from_slice(SIGNATURE);
}

/// Makes the byte sum over `img` zero with the last byte.
fn zero_sum(img: &mut [u8]) {
    let last = img.len() - 1;
    img[last] = 0;
    img[last] = 0u8.wrapping_sub(image::byte_sum(img));
}

/// A stock flash: every code sector filled, the payload's sum zero, erased flash up to the log sectors, log data in the last two.
fn small_stock() -> Vec<u8> {
    let l = &SMALL;
    let mut f = vec![0xffu8; l.part.size() as usize];
    f[..l.payload_len as usize].copy_from_slice(&noise(1, l.payload_len as usize));
    put_record(&mut f[..0x400], 0x1211_a785, 0x11);
    // sector 0's balance byte settles the sum
    let rest = image::byte_sum(&f[0x400..l.payload_len as usize]);
    image::rebalance(&mut f[..0x400], 0u8.wrapping_sub(rest));
    f[14 * 0x400..].copy_from_slice(&noise(9, 2 * 0x400));
    assert_eq!(image::byte_sum(&f[..l.payload_len as usize]), 0);
    f
}

/// A new image that ends inside a sector and shares nothing with the stock one, with a record of another board.
fn small_image(len: usize) -> Vec<u8> {
    let mut i = noise(77, len);
    put_record(&mut i[..0x400], 0x0000_2000, 0x22);
    zero_sum(&mut i);
    i
}

fn small_model() -> Model {
    Model::with_contents(SMALL.part, small_stock())
}

fn erase_starts(m: &Model) -> Vec<u32> {
    m.cycles.iter().filter_map(|c| if let Cycle::EraseStart(s) = c { Some(*s) } else { None }).collect()
}

fn keep(saved: &mut Vec<u8>) -> impl FnMut(&[u8]) -> bool + '_ {
    |old| {
        *saved = old.to_vec();
        true
    }
}

#[test]
fn a_reflash_writes_every_sector_of_the_code_area_and_a_commit_then_needs_no_erase() {
    let mut m = small_model();
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut saved = Vec::new();
    let done = reflash(&mut m, &SMALL, &img, &mut keep(&mut saved)).unwrap();
    assert_eq!(saved, stock[..14 * 0x400]);
    // all fourteen sectors changed, sector 0 last, and no sector outside the code area was touched
    assert_eq!(done.programmed, (1..14).chain([0]).collect::<Vec<_>>());
    assert_eq!(erase_starts(&m), done.programmed);
    assert_eq!(m.mem[..14 * 0x400], armed_image(&SMALL, &stock[..0x400], &img).unwrap()[..]);
    assert_eq!(m.mem[14 * 0x400..], stock[14 * 0x400..]);
    // the board keeps its own record; the image's mode word and clocks are not taken
    assert_eq!(m.mem[RECORD..RECORD + 0x34], stock[RECORD..RECORD + 0x34]);
    assert!(m.mem[12 * 0x400 + 0x100..14 * 0x400].iter().all(|b| *b == 0xff));
    assert!(image::is_big_endian(&m.mem[..0x400]) && image::commit_ready(&m.mem[..0x400]));
    assert_eq!(image::byte_sum(&m.mem[..img.len()]), 0);
    let before = m.cycles.len();
    commit_image(&mut m, &SMALL, &img).unwrap();
    assert!(erase_starts(&m).len() == 14 && !m.cycles[before..].iter().any(|c| matches!(c, Cycle::EraseStart(_))));
    assert_eq!(image::mode_word(&m.mem[..0x400]), 0x1211_2785);
    assert_eq!(image::byte_sum(&m.mem[..img.len()]), 0);
}

#[test]
fn a_reflash_and_commit_in_one_run_leaves_the_flash_as_the_two_steps_do_with_no_reset_between() {
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut two = small_model();
    reflash(&mut two, &SMALL, &img, &mut |_| true).unwrap();
    commit_image(&mut two, &SMALL, &img).unwrap();
    let mut one = small_model();
    let mut saved = Vec::new();
    let done = reflash_commit(&mut one, &SMALL, &img, &mut keep(&mut saved)).unwrap();
    assert_eq!(one.mem, two.mem);
    assert_eq!(saved, stock[..14 * 0x400]);
    assert_eq!(done.programmed, (1..14).chain([0]).collect::<Vec<_>>());
    assert!(!image::is_big_endian(&one.mem[..0x400]) && image::byte_sum(&one.mem[..img.len()]) == 0);
}

#[test]
fn a_reflash_and_commit_that_refuses_changes_nothing_and_a_second_one_is_refused() {
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut m = small_model();
    assert_eq!(reflash_commit(&mut m, &SMALL, &img, &mut |_| false).unwrap_err(), Error::NotInstalled);
    assert!(untouched(&m, &stock));
    reflash_commit(&mut m, &SMALL, &img, &mut |_| true).unwrap();
    assert_eq!(reflash_commit(&mut m, &SMALL, &img, &mut |_| true).unwrap_err(), Error::AlreadyLittleEndian);
}

#[test]
fn a_sector_that_already_holds_its_bytes_is_left_alone() {
    let stock = small_stock();
    let mut img = small_image(12 * 0x400 + 0x100);
    img[5 * 0x400..6 * 0x400].copy_from_slice(&stock[5 * 0x400..6 * 0x400]);
    zero_sum(&mut img);
    let mut m = small_model();
    let done = reflash(&mut m, &SMALL, &img, &mut |_| true).unwrap();
    assert!(!done.programmed.contains(&5) && !erase_starts(&m).contains(&5));
    assert_eq!(done.programmed.len(), 13);
}

/// Every refusal comes before the first erase or program cycle.
fn untouched(m: &Model, stock: &[u8]) -> bool {
    m.mem == stock && !m.cycles.iter().any(|c| matches!(c, Cycle::EraseStart(_) | Cycle::ProgramData(..)))
}

#[test]
fn a_reflash_that_doubts_anything_refuses_before_the_first_erase() {
    let stock = small_stock();
    let img = small_image(12 * 0x400 + 0x100);
    let try_image = |img: &[u8], m: &mut Model| reflash(m, &SMALL, img, &mut |_| true);

    let mut m = small_model();
    let mut no_record = img.clone();
    no_record[SIGNATURE_AT] = 0;
    zero_sum(&mut no_record);
    assert_eq!(try_image(&no_record, &mut m).unwrap_err(), Error::BadImage);
    assert!(untouched(&m, &stock));

    let mut bad_sum = img.clone();
    bad_sum[0x500] ^= 1;
    assert_eq!(try_image(&bad_sum, &mut m).unwrap_err(), Error::BadImage);
    assert_eq!(try_image(&img[..0x300], &mut m).unwrap_err(), Error::BadImage);
    let too_long = {
        let mut i = noise(5, 14 * 0x400 + 8);
        put_record(&mut i[..0x400], 0, 0);
        zero_sum(&mut i);
        i
    };
    assert!(matches!(try_image(&too_long, &mut m).unwrap_err(), Error::NoRoom { .. }));
    assert!(untouched(&m, &stock));

    // the caller could not save the old area
    assert_eq!(reflash(&mut m, &SMALL, &img, &mut |_| false).unwrap_err(), Error::NotInstalled);
    assert!(untouched(&m, &stock));

    // a flash whose payload sum is not zero, or that is already little-endian, is not a stock image
    let mut bent = stock.clone();
    bent[0x2000] ^= 0x10;
    let mut mb = Model::with_contents(SMALL.part, bent.clone());
    assert_eq!(try_image(&img, &mut mb).unwrap_err(), Error::NotAStockImage);
    assert!(untouched(&mb, &bent));
    let mut le = stock.clone();
    le[MODE_WORD + 2] &= !0x80;
    let rest = image::byte_sum(&le[0x400..SMALL.payload_len as usize]);
    image::rebalance(&mut le[..0x400], 0u8.wrapping_sub(rest));
    let mut ml = Model::with_contents(SMALL.part, le.clone());
    assert_eq!(try_image(&img, &mut ml).unwrap_err(), Error::AlreadyLittleEndian);
    assert!(untouched(&ml, &le));
}

#[test]
fn a_commit_refuses_a_flash_that_is_not_the_reflashed_image() {
    let img = small_image(12 * 0x400 + 0x100);
    let mut m = small_model();
    assert_eq!(commit_image(&mut m, &SMALL, &img).unwrap_err(), Error::NotInstalled);
    reflash(&mut m, &SMALL, &img, &mut |_| true).unwrap();
    let mut other = small_image(12 * 0x400 + 0x100);
    other[0x1000] ^= 4;
    zero_sum(&mut other);
    assert!(matches!(commit_image(&mut m, &SMALL, &other), Err(Error::Flash(_))));
    assert!(image::is_big_endian(&m.mem[..0x400]));
    commit_image(&mut m, &SMALL, &img).unwrap();
    assert_eq!(commit_image(&mut m, &SMALL, &img).unwrap_err(), Error::AlreadyLittleEndian);
}

/// Power fails at cycles of the reflash. Sector 0 holds the stock reset code and record until its own rewrite begins, the
/// part is stock before the first erase, and the saved area puts the stock flash back from every state after it.
#[test]
fn power_loss_in_a_reflash_leaves_sector_zero_stock_until_its_own_rewrite_and_the_saved_area_restores_every_state() {
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut probe = small_model();
    let mut saved = Vec::new();
    reflash(&mut probe, &SMALL, &img, &mut keep(&mut saved)).unwrap();
    let total = probe.cycles.len();
    let first = probe.cycles.iter().position(|c| matches!(c, Cycle::EraseStart(_))).unwrap();
    let sector0_at = probe.cycles.iter().rposition(|c| matches!(c, Cycle::EraseStart(0))).unwrap();
    let last = probe.cycles.iter().rposition(|c| matches!(c, Cycle::ProgramData(..))).unwrap();
    let (mut before, mut inside) = (0, 0);
    for cut in cuts(0, total, first, last) {
        let mut m = small_model();
        m.power_loss_after = Some(cut);
        let r = reflash(&mut m, &SMALL, &img, &mut |_| true);
        if cut <= sector0_at {
            assert_eq!(m.mem[..0x400], stock[..0x400], "cut {cut}: sector 0 changed before its own rewrite");
        }
        if cut <= first {
            assert_eq!(m.mem, stock, "cut {cut}: the part changed before the first erase");
            before += 1;
        } else {
            assert!(r.is_err(), "cut {cut} was not noticed");
            inside += 1;
        }
        m.power_on();
        m.cycles.clear();
        restore_all(&mut m, &SMALL, &saved).unwrap();
        assert_eq!(m.mem, stock, "cut {cut}: the saved area did not put the stock flash back");
    }
    // the last program cycle ends the window: a cut before it leaves a part that is neither
    assert_eq!(last, total - 1);
    assert!(before > 5 && inside > 100, "{before} {inside}");
}

#[test]
fn a_restore_of_the_saved_area_writes_only_what_differs_and_refuses_a_foreign_area() {
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut m = small_model();
    reflash(&mut m, &SMALL, &img, &mut |_| true).unwrap();
    commit_image(&mut m, &SMALL, &img).unwrap();
    let area = &stock[..14 * 0x400];
    assert_eq!(restore_all(&mut m, &SMALL, &area[..0x400]).unwrap_err(), Error::BadRestoreImage);
    let mut bent = area.to_vec();
    bent[0x1000] ^= 1;
    assert_eq!(restore_all(&mut m, &SMALL, &bent).unwrap_err(), Error::BadRestoreImage);
    let n = m.cycles.len();
    let done = restore_all(&mut m, &SMALL, area).unwrap();
    assert_eq!(m.mem, stock);
    assert_eq!(done.programmed, (1..14).chain([0]).collect::<Vec<_>>());
    assert!(m.cycles.len() > n);
    // a second restore finds nothing to write
    let n = m.cycles.len();
    assert!(restore_all(&mut m, &SMALL, area).unwrap().programmed.is_empty());
    assert!(!m.cycles[n..].iter().any(|c| matches!(c, Cycle::EraseStart(_) | Cycle::ProgramData(..))));
}

#[test]
fn a_part_that_never_finishes_an_erase_stops_the_reflash_with_sector_zero_still_stock() {
    let (stock, img) = (small_stock(), small_image(12 * 0x400 + 0x100));
    let mut m = small_model();
    m.stuck_at = Some(3 * 0x400);
    assert!(matches!(reflash(&mut m, &SMALL, &img, &mut |_| true), Err(Error::Flash(_))));
    assert_eq!(m.mem[..0x400], stock[..0x400]);
}

/// The real geometries, no sweep: an Origin 200 and an Origin 300 flash taken from a stock payload to an image that
/// differs in every code sector, then committed.
fn real_image(len: usize) -> Vec<u8> {
    let mut i = noise(31, len);
    put_record(&mut i[..0x1_0000], 0, 0x33);
    zero_sum(&mut i);
    i
}

#[test]
fn the_origin_200_reflash_writes_all_fourteen_sectors() {
    let mut m = Model::with_contents(IP27.part, stock_flash());
    let img = real_image(0xd_0000 + 0x4000);
    let done = reflash(&mut m, &IP27, &img, &mut |_| true).unwrap();
    assert_eq!(done.programmed, (1..14).chain([0]).collect::<Vec<_>>());
    assert_eq!(erase_starts(&m).len(), 14);
    commit_image(&mut m, &IP27, &img).unwrap();
    assert!(!image::is_big_endian(&m.mem[..0x1_0000]));
    assert_eq!(image::byte_sum(&m.mem[..img.len()]), 0);
    assert_eq!(m.mem[img.len()..14 * 0x1_0000].iter().filter(|b| **b != 0xff).count(), 0);
}

#[test]
fn the_origin_300_reflash_writes_the_whole_two_mebibytes() {
    let mut m = Model::with_contents(IP35.part, ip35_flash());
    let img = real_image(0x1c_0000 + 0x1234);
    let done = reflash(&mut m, &IP35, &img, &mut |_| true).unwrap();
    // sectors 29 to 31 read erased and the image ends in sector 28; the stock payload's zeros need an erase, flash past it does not
    assert_eq!(done.programmed, (1..29).chain([0]).collect::<Vec<_>>());
    assert!(done.erased.contains(&0) && done.erased.contains(&5) && done.erased.contains(&22) && !done.erased.contains(&27));
    commit_image(&mut m, &IP35, &img).unwrap();
    assert!(!image::is_big_endian(&m.mem[..0x1_0000]));
    assert!(m.mem[img.len()..0x20_0000].iter().all(|b| *b == 0xff));
}
