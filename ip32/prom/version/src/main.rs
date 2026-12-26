//! Writes the O2 PROM's `version` segment: `version OUT`. The packer sets its two sums.

/// What the monitor's `version` command prints: SGI's 4.18 strings.
const TEXT: &[u8] = b"Tue Oct 22 10:58:00 PDT 2002 \nVERSION 4.18\nO2 R5K/R7K/R10K/R12K\nIRIX 6.5.x IP32prom IP32PROM-v4\n";

/// SGI's segment length, so nothing after this segment moves in the flash.
const LEN: usize = 0x388;

fn segment() -> Vec<u8> {
    // The finder scans the body for this marker and prints from 8 bytes past its start.
    let mut body = [b"VSEGOK\0\0", TEXT, b"\0"].concat();
    body.resize(LEN - 0x40, 0); // the last word takes the body sum
    let mut head = [0u8; 0x40];
    // A 32-bit big-endian ELF's first bytes and e_machine (MIPS); the segment header overlays the rest.
    head[..8].copy_from_slice(b"\x7fELF\x01\x02\x01\0");
    head[8..12].copy_from_slice(b"SHDR");
    head[12..16].copy_from_slice(&(LEN as u32).to_be_bytes());
    head[0x10..0x14].copy_from_slice(&[7, 4, 0, 8]); // name length, version length, type, e_machine
    head[0x14..0x1b].copy_from_slice(b"version");
    head[0x34..0x38].copy_from_slice(b"4.18");
    [&head[..], &body].concat()
}

fn main() {
    let out = std::env::args_os().nth(1).expect("usage: version OUT");
    std::fs::write(out, segment()).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_the_version_text_and_no_elf_sections() {
        let seg = segment();
        assert_eq!(seg.len(), LEN);
        assert_eq!(seg.len(), u32::from_be_bytes(seg[12..16].try_into().unwrap()) as usize);
        assert_eq!(&seg[0x40..0x48], b"VSEGOK\0\0");
        assert_eq!(&seg[0x48..0x48 + TEXT.len()], TEXT);
        assert_eq!(seg[0x48 + TEXT.len()], 0);
        // e_shoff and e_shnum sit under the name and are zero: the ELF has no section table.
        assert_eq!((&seg[0x20..0x24], &seg[0x30..0x32]), (&[0u8; 4][..], &[0u8; 2][..]));
        for mark in [&b".mdebug"[..], b".symtab", b"version.s"] {
            assert!(!seg.windows(mark.len()).any(|w| w == mark));
        }
    }
}
