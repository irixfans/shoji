//! `recomp-data` over synthetic facts.

mod common;

use common::{Facts, DATA, DATA_END, RODATA};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn writes_sgis_data_little_endian_with_its_regions_and_leaves_pointers_where_they_point() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("data");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let facts = Facts {
        // a typed word, a pointer to a routine, a pointer to data
        words: vec![(RODATA, 0x0102_0304), (DATA, 0x8100_0040), (DATA + 4, RODATA)],
        rows: vec![(RODATA, 4, "unsigned int")],
        functions: vec![(0x8100_0040, "leaf")],
        pointers: vec![(DATA, 0x8100_0040, true)],
        data_pointers: vec![(DATA + 4, RODATA, true)],
        ..Facts::default()
    };
    let o = Command::new(env!("CARGO_BIN_EXE_recomp-data"))
        .args(["--image", "o2"])
        .args(facts.write(&d))
        .arg(d.join("out"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));

    let (rodata, data) = ((DATA - RODATA) as usize, (DATA_END - DATA) as usize);
    let raw = fs::read(d.join("out/data.bin")).unwrap();
    assert_eq!(raw.len(), rodata + data);
    assert_eq!(raw[..4], 0x0102_0304u32.to_le_bytes());
    assert_eq!(raw[rodata..][..4], 0x8100_0040u32.to_le_bytes());
    assert_eq!(raw[rodata + 4..][..4], RODATA.to_le_bytes());
    let regions = fs::read_to_string(d.join("out/regions.toml")).unwrap();
    let region = |at: u32, offset: usize, size: usize| format!("[[region]]\naddress = \"{at:#010x}\"\noffset = {offset}\nsize = {size}\n");
    assert_eq!(regions, format!("{}\n{}", region(RODATA, 0, rodata), region(DATA, rodata, data)));
}

#[test]
fn an_arc_component_and_the_tune_voices_are_reversed_field_by_field() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("data-structs");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let voices = DATA + 0x24;
    let words: Vec<(u32, u32)> = (0..9 + 16).map(|i| (DATA + 4 * i, 0x0102_0304 + i)).collect();
    let facts = Facts {
        words: words.clone(),
        rows: vec![(DATA, 0x24, "COMPONENT"), (voices, 0x40, "struct tune_voice[2]")],
        ..Facts::default()
    };
    let o = Command::new(env!("CARGO_BIN_EXE_recomp-data"))
        .args(["--image", "o2"])
        .args(facts.write(&d))
        .arg(d.join("out"))
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let raw = fs::read(d.join("out/data.bin")).unwrap();
    for (at, value) in words {
        let mut want = value.to_le_bytes();
        // the component's version and revision are two halfwords
        if at == DATA + 0xc {
            want = [want[2], want[3], want[0], want[1]];
        }
        assert_eq!(raw[(at - RODATA) as usize..][..4], want, "{at:#x}");
    }
}
