//! Files and board words here are synthetic: SGI's microcode is never committed.
use crate::ucode::*;
use mmio::rec::Recorder;
use mmio::Lane;
use std::vec;
use std::vec::Vec;

/// A version word the way the board reports it: product in 30:29, GE count in 25:24.
fn bdvers2(product: u32, ge: u32) -> u32 {
    (product << 29) | (ge << 24)
}

fn info(product: u32, ge: u32) -> BoardInfo {
    info_from(bdvers2(product, ge)).unwrap()
}

#[test]
fn the_board_word_gives_product_engine_count_and_the_raster_count_that_follows() {
    assert_eq!(info(3, 2), BoardInfo { product: 3, ge_count: 2, re_count: 2 });
    assert_eq!(info(2, 1), BoardInfo { product: 2, ge_count: 1, re_count: 1 });
    assert_eq!(info(1, 2), BoardInfo { product: 1, ge_count: 2, re_count: 1 });
}

#[test]
fn a_gio_board_no_engine_and_more_than_two_are_refused() {
    assert_eq!(info_from(bdvers2(0, 1)), Err(Outcome::GioBoard));
    assert_eq!(info_from(bdvers2(3, 0)), Err(Outcome::NoGeometryEngine));
    assert_eq!(info_from(bdvers2(3, 3)), Err(Outcome::TooManyEngines));
}

#[test]
fn reading_the_board_takes_the_one_word_and_writes_nothing() {
    let base = 0x1_0000_0000u64;
    let mut r = Recorder::new();
    r.regs.insert(base + 0x72488, bdvers2(3, 2) as u64);
    assert_eq!(read_info(&mut r, Lane::Through, base), Ok(BoardInfo { product: 3, ge_count: 2, re_count: 2 }));
    assert_eq!(r.io_reads(), vec![(base + 0x72488, 4)]);
    assert!(r.io_writes().is_empty());
    // a byte-reversed bus gives the same answer from the reversed word
    let mut r = Recorder::new();
    r.regs.insert(base + 0x72488, bdvers2(2, 1).swap_bytes() as u64);
    assert_eq!(read_info(&mut r, Lane::Reversed, base).unwrap().product, 2);
}

#[test]
fn product_2_and_3_take_the_hq4_files_whatever_the_engine_revision() {
    for (p, ge) in [(2, 1), (3, 2)] {
        for rev in [0, 1, 2, 3] {
            let n = select(&info(p, ge), rev);
            assert_eq!((n.ge11, n.hq, n.listing), ("ge11_revB_HQ4.bin", "hq3_revB_HQ4.bin", "MGRAS/hq3_revB_HQ4.u"));
        }
    }
}

#[test]
fn other_products_pick_rev_b_from_engine_revision_2_unless_two_engines_share_one_raster_engine() {
    let one = info(1, 1);
    assert_eq!(select(&one, 1).ge11, "ge11.bin");
    assert_eq!(select(&one, 2).ge11, "ge11_revB.bin");
    assert_eq!(select(&one, 3).hq, "hq3_revB.bin");
    assert_eq!(select(&one, 2).listing, "MGRAS/hq3_revB.u");
    let first = select(&one, 0);
    assert_eq!((first.ge11, first.hq, first.listing), ("ge11.bin", "hq3.bin", "MGRAS/hq3.u"));
    // product 1 with two engines has one raster engine
    assert_eq!(select(&info(1, 2), 3).ge11, "ge11.bin");
}

#[test]
fn an_unknown_engine_revision_is_not_a_number_and_the_trim_word_follows_the_revision() {
    assert_eq!(known_revision(0xff), None);
    assert_eq!(known_revision(u32::MAX), None);
    assert_eq!(known_revision(2), Some(2));
    assert_eq!(ge_trim(2), 0x9b61);
    assert_eq!(ge_trim(3), 0x493);
}

fn hq_file() -> Vec<u8> {
    let mut v = vec![0u8; HQ_IMAGE_BYTES];
    v[..8].copy_from_slice(&[0x00, 0x83, 0x82, 0x68, 0, 0, 0, 0]);
    v
}

#[test]
fn a_host_interface_image_is_whole_words_in_file_order_and_exactly_the_shipped_size() {
    let f = hq_file();
    let img = HqImage::parse(&f).unwrap();
    let w: Vec<u32> = img.words().collect();
    assert_eq!(w.len(), 5120);
    assert_eq!((w[0], w[1]), (0x0083_8268, 0));
    assert_eq!(HqImage::parse(&f[..f.len() - 4]).unwrap_err(), Outcome::HqImageSize);
    let mut long = f.clone();
    long.push(0);
    assert_eq!(HqImage::parse(&long).unwrap_err(), Outcome::HqImageSize);
    assert_eq!(HqImage::parse(&[]).unwrap_err(), Outcome::HqImageSize);
    assert_eq!(HqImage::parse(&vec![0u8; HQ_IMAGE_BYTES]).unwrap_err(), Outcome::HqImageBlank);
}

#[test]
fn a_ge_image_is_0xe800_lines_of_three_words_in_file_order() {
    let mut f = vec![0u8; GE_IMAGE_BYTES];
    f[..12].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 9]);
    let img = GeImage::parse(&f).unwrap();
    assert_eq!(img.lines().count(), 0xE800);
    assert_eq!(img.lines().next().unwrap(), [0x0102_0304, 0x0506_0708, 9]);
    assert_eq!(GeImage::parse(&f[..GE_IMAGE_BYTES - 12]).unwrap_err(), Outcome::GeImageSize);
    assert_eq!(GeImage::parse(&f[..GE_IMAGE_BYTES - 1]).unwrap_err(), Outcome::GeImageSize);
    assert_eq!(GeImage::parse(&vec![0u8; GE_IMAGE_BYTES]).unwrap_err(), Outcome::GeImageBlank);
}

fn listing(base: u32, size: u32) -> Vec<u8> {
    let mut v = vec![0u8; LISTING_HEADER_BYTES];
    v[..4].copy_from_slice(&0x0003_0003u32.to_be_bytes());
    v[896..900].copy_from_slice(&base.to_be_bytes());
    v[900..904].copy_from_slice(&size.to_be_bytes());
    v
}

#[test]
fn the_listing_header_gives_the_context_area_gr4_records_for_the_hq4_and_debug_builds() {
    // gr4 microcode-download.md: 0xb27 and 0x1833 give 7 contexts, 0xc31 and 0x1a58 give 6
    assert_eq!(Listing::parse(&listing(0xb27, 0x1833)), Ok(Listing { context_base: 0xb27, context_size: 0x1833, contexts: 7, tables: [0; 5] }));
    assert_eq!(Listing::parse(&listing(0xc31, 0x1a58)).unwrap().contexts, 6);
}

#[test]
fn the_listing_gives_the_five_table_destinations_from_its_entries_194_195_245_246_and_247() {
    // gr4 microcode-files.md, hq3_revB_HQ4.u row
    let mut l = listing(0xb27, 0x1833);
    for (at, v) in [(820, 0x6c0u32), (824, 0x740), (1024, 0x943), (1028, 0x9df), (1032, 0xa7b)] {
        l[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
    assert_eq!(Listing::parse(&l).unwrap().tables, [0x6c0, 0x740, 0x943, 0x9df, 0xa7b]);
}

#[test]
fn a_listing_that_is_short_untagged_or_cannot_hold_a_context_is_refused() {
    let ok = listing(0xb27, 0x1833);
    assert_eq!(Listing::parse(&ok[..LISTING_HEADER_BYTES - 1]), Err(Outcome::ListingShort));
    let mut bad = ok.clone();
    bad[3] = 4;
    assert_eq!(Listing::parse(&bad), Err(Outcome::ListingTag));
    assert_eq!(Listing::parse(&listing(0xb27, 0)), Err(Outcome::ListingContext));
    assert_eq!(Listing::parse(&listing(0xc000, 0x100)), Err(Outcome::ListingContext));
    assert_eq!(Listing::parse(&listing(0xb27, 0xffff)), Err(Outcome::ListingContext));
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

#[test]
fn a_path_is_the_directory_a_backslash_and_the_name_with_its_slashes_turned() {
    let mut out = [0u16; 64];
    let n = join_path(&utf16("\\SystemRoot\\system32\\ucode"), "MGRAS/hq3.u", &mut out).unwrap();
    assert_eq!(out[..n], utf16("\\SystemRoot\\system32\\ucode\\MGRAS\\hq3.u")[..]);
    let n = join_path(&utf16("\\SystemRoot\\ucode\\"), "ge11.bin", &mut out).unwrap();
    assert_eq!(out[..n], utf16("\\SystemRoot\\ucode\\ge11.bin")[..]);
}

#[test]
fn a_path_that_does_not_fit_or_has_no_directory_is_refused_and_writes_nothing_past_the_end() {
    let mut out = [0xffffu16; 8];
    assert_eq!(join_path(&utf16("\\abcdef"), "x.bin", &mut out), None);
    assert_eq!(join_path(&[], "x.bin", &mut out), None);
    assert_eq!(join_path(&utf16("\\"), "x.bin", &mut out), None);
    assert!(out.iter().all(|&c| c == 0xffff));
}
