//! The boot disk of the chain loader, a port of tools/vhdisk/vhdisk's `build`: an SGI volume header carrying named files, which the stock PROM boots by name
//! (`boot -f dksc(0,ID,8)NAME`). The header is block 0, big-endian, with a checksum that makes its 128 words add up to zero; files follow at 512-byte blocks.
const MAGIC: u32 = 0x0BE5_A941;
const SECTOR: usize = 512;
const FILES: usize = 15;
const NAME_LEN: usize = 8;
const VD_AT: usize = 0x48;
const PT_AT: usize = 0x138;
const CSUM_AT: usize = 0x1F8;

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

pub fn checksum_ok(vh: &[u8]) -> bool {
    vh.len() >= SECTOR && vh[..SECTOR].chunks(4).fold(0u32, |a, w| a.wrapping_add(u32::from_be_bytes(w.try_into().unwrap()))) == 0
}

/// A disk image of at least SIZE bytes holding FILES (1 to 15 names of up to 8 bytes). Partition 8 covers the header and the files, partition 10 the whole disk.
pub fn build(files: &[(String, Vec<u8>)], size: usize) -> Result<Vec<u8>, String> {
    if files.is_empty() || files.len() > FILES {
        return Err(format!("a volume header holds 1 to {FILES} files, not {}", files.len()));
    }
    for (i, (n, _)) in files.iter().enumerate() {
        if n.is_empty() || n.len() > NAME_LEN {
            return Err(format!("file name {n:?} is empty or over {NAME_LEN} bytes"));
        }
        if files[..i].iter().any(|(m, _)| m == n) {
            return Err("duplicate file name".into());
        }
    }
    let mut vh = vec![0u8; SECTOR];
    put32(&mut vh, 0, MAGIC);
    let mut block = 1u32;
    let mut body = vec![];
    for i in 0..FILES {
        let at = VD_AT + 16 * i;
        match files.get(i) {
            Some((name, data)) => {
                vh[at..at + name.len()].copy_from_slice(name.as_bytes());
                put32(&mut vh, at + 8, block);
                put32(&mut vh, at + 12, data.len() as u32);
                body.extend(data);
                body.resize(body.len().div_ceil(SECTOR) * SECTOR, 0);
                block += data.len().div_ceil(SECTOR) as u32;
            }
            None => put32(&mut vh, at + 8, u32::MAX),
        }
    }
    let used = 1 + body.len() / SECTOR;
    let total = used.max(size.div_ceil(SECTOR));
    for (slot, blocks, kind) in [(8usize, used, 0u32), (10, total, 6)] {
        let at = PT_AT + 12 * slot;
        put32(&mut vh, at, blocks as u32);
        put32(&mut vh, at + 4, 0);
        put32(&mut vh, at + 8, kind);
    }
    let sum = vh.chunks(4).fold(0u32, |a, w| a.wrapping_add(u32::from_be_bytes(w.try_into().unwrap())));
    put32(&mut vh, CSUM_AT, sum.wrapping_neg());
    vh.extend(body);
    vh.resize(total * SECTOR, 0);
    Ok(vh)
}

/// (name, first block, length) of every used file entry.
pub fn entries(image: &[u8]) -> Result<Vec<(String, u32, u32)>, String> {
    if image.len() < SECTOR || u32::from_be_bytes(image[..4].try_into().unwrap()) != MAGIC || !checksum_ok(image) {
        return Err("not a volume header, or its checksum is wrong".into());
    }
    let mut out = vec![];
    for i in 0..FILES {
        let at = VD_AT + 16 * i;
        let block = u32::from_be_bytes(image[at + 8..at + 12].try_into().unwrap());
        let len = u32::from_be_bytes(image[at + 12..at + 16].try_into().unwrap());
        if block != u32::MAX && len != 0 {
            let name = image[at..at + NAME_LEN].iter().take_while(|&&c| c != 0).map(|&c| c as char).collect();
            out.push((name, block, len));
        }
    }
    Ok(out)
}
