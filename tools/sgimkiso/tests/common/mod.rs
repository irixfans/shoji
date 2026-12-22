//! Helpers the host tests share: synthetic stand-ins for the NT CD's cabinet and registry template. They hold the shapes of Microsoft's files and none of their bytes.
#![allow(dead_code)]
use sgimkiso::hive::{self, Key, Val};

/// A one-file cabinet whose single folder is the given blocks, each (compressed bytes, uncompressed length); `mszip` puts the `CK` signature before each block's data.
pub fn cabinet(name: &str, blocks: &[(Vec<u8>, usize)], mszip: bool) -> Vec<u8> {
    let total: usize = blocks.iter().map(|b| b.1).sum();
    let files_at = 36 + 8;
    let file_len = 16 + name.len() + 1;
    let _ = file_len;
    let data_at = files_at + file_len;
    let mut data = vec![];
    for (c, u) in blocks {
        let body = if mszip { [b"CK".to_vec(), c.clone()].concat() } else { c.clone() };
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&(body.len() as u16).to_le_bytes());
        data.extend_from_slice(&(*u as u16).to_le_bytes());
        data.extend_from_slice(&body);
    }
    let mut v = b"MSCF".to_vec();
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&((data_at + data.len()) as u32).to_le_bytes());
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&(files_at as u32).to_le_bytes());
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&[3, 1]);
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&[0; 6]);
    v.extend_from_slice(&(data_at as u32).to_le_bytes());
    v.extend_from_slice(&(blocks.len() as u16).to_le_bytes());
    v.extend_from_slice(&(if mszip { 1u16 } else { 0 }).to_le_bytes());
    v.extend_from_slice(&(total as u32).to_le_bytes());
    v.extend_from_slice(&[0; 4]);
    v.extend_from_slice(&[0; 8]);
    v.extend_from_slice(name.as_bytes());
    v.push(0);
    v.extend_from_slice(&data);
    v
}

/// A cabinet of one stored block.
pub fn stored_cabinet(name: &str, data: &[u8]) -> Vec<u8> {
    cabinet(name, &[(data.to_vec(), data.len())], false)
}

pub fn unhex(h: &str) -> Vec<u8> {
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect()
}

/// The text the two compressed blocks below hold: twenty made-up sections for each block.
pub fn text_part(k: usize) -> String {
    (0..20)
        .map(|i| {
            let n = k * 20 + i;
            format!("[Section{n}]\r\nkey{n} = value{},{},{}\r\nHKR,, Name{n}, %REG_SZ%, text{}\r\n\r\n", n % 7, n * 3, n % 11, n % 5)
        })
        .collect()
}

/// Raw DEFLATE (zlib level 9) of `text_part(0)`, and of `text_part(1)` with the first as its dictionary, as an MSZIP folder's blocks are.
pub fn mszip_blocks() -> Vec<(Vec<u8>, usize)> {
    let a = unhex(concat!(
        "85d2bb4a04411085e17c61df6192cd2a98d3d5d7c050140483ddcc45446402f196aca26fef427753d583944cd6c397d4f98f",
        "87e5e9f4fcf13edf6f372fcbcf3c5d4c5f8faf9fcb4ce76fbbb9bed9134db78f6fe78769b7bfbc7a38dced683a2ddfa7f3df",
        "ede6d8382a47e72026688e3587e6ae72d7b9a3484e73b7e64e73ae9c3b672ac49af39ab3e6be72dfb92738f2dafbb5f7da87",
        "ea43f7811028681fcce3c5ea63f79190296a1fcdeba5ea936ce74049fb649e2f579f653ce7296b9fcdfb95ea8bace71215ed",
        "8b793fb4f830cb803c1386fef04f80bd40c88acc63c2b02344ab104e86e4b8cad80e11ad44b06cc9654c19768c6835c2cb9c",
        "de8d39c3ee112d480459d487b168d849a2358928a3fa3c460dbb4ab42c9164d580b16bd861a295892ca3063fa60dbb4db438",
        "5164d490c6baf1779ebf",
    ));
    let b = unhex(concat!(
        "85d6db0dc3300c43d1956c32f163ffc59a0fb68c828299e11e88fa1d27f14473d4d12a70649d904e74471d7c08c7cb8dfc1e",
        "49b8ea185538324f8827783bb4bb0a47e609f1c4e1aa138f639d79423c71baea3cab70649e104f0c579dab0a47e609f1c474",
        "d5d5ab70649e104f2c575d47158ecc13e289eda86b56e1c83c299e6c8eba5b15cecc93e2c97e5b5056e1cc3a299d84a3eef1",
        "10ce9719ffee385d75ef2a9c9927c593c76d4c1b2a71669f944f9ecedadb598d3303a58072b86b6febf19564a194504e87ed",
        "d78615e5cc4429a25c2edbaff928cc998d5246b96f0fd275b98b73fe47fa01",
    ));
    vec![(a, text_part(0).len()), (b, text_part(1).len())]
}

/// A hive shaped like the NT template, with a `ControlSet001\Services` of a few services, made by the writer under test.
pub fn template_hive() -> Vec<u8> {
    let mut h = hive::empty("ROOT");
    let svc = |n: &str, start: u32| Key::new(n, vec![("Type", Val::Dword(1)), ("Start", Val::Dword(start)), ("Group", Val::Sz("Video".into()))], vec![]);
    let tree = Key::new("ControlSet001", vec![], vec![Key::new("Services", vec![], vec![svc("Beep", 1), svc("jazzg364", 1), svc("Atdisk", 4)]), Key::new("Control", vec![("CurrentUser", Val::Sz("USERNAME".into()))], vec![])]);
    h.add_keys("", &[tree]).unwrap();
    h.bytes().to_vec()
}
