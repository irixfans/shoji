//! What the HAL reads from the loader block: the OEM font and the display controller's identifier
//! and configuration data. `mem` reads one byte of the loader's memory at a KSEG0 address.

/// `LOADER_PARAMETER_BLOCK.ConfigurationRoot` and `.OemFontFile` (MIPS o32).
const CONFIGURATION_ROOT: u32 = 0x30;
const OEM_FONT_FILE: u32 = 0x50;
/// `CONFIGURATION_COMPONENT_DATA`: Parent, Child, Sibling, then the component and the data pointer.
const CHILD: u32 = 4;
const SIBLING: u32 = 8;
const CLASS: u32 = 0xc;
const TYPE: u32 = 0x10;
const DATA_LENGTH: u32 = 0x24;
const IDENTIFIER_LENGTH: u32 = 0x28;
const IDENTIFIER: u32 = 0x2c;
const DATA: u32 = 0x30;
const CONTROLLER_CLASS: u32 = 4;
const DISPLAY_CONTROLLER: u32 = 19;
/// A walk longer than any real tree is a loop.
const MAX_NODES: u32 = 256;

fn word(mem: &impl Fn(u32) -> u8, a: u32) -> u32 {
    u32::from_le_bytes([mem(a), mem(a + 1), mem(a + 2), mem(a + 3)])
}

pub fn font_address(mem: &impl Fn(u32) -> u8, block: u32) -> u32 {
    word(mem, block + OEM_FONT_FILE)
}

/// Component `n`'s configuration data, copied into `out`; returns its length.
fn data_of(mem: &impl Fn(u32) -> u8, n: u32, out: &mut [u8]) -> Option<usize> {
    let (len, data) = (word(mem, n + DATA_LENGTH) as usize, word(mem, n + DATA));
    if data == 0 || len > out.len() {
        return None;
    }
    for (i, b) in out[..len].iter_mut().enumerate() {
        *b = mem(data + i as u32);
    }
    Some(len)
}

/// The system node's configuration data (the ARC stage's platform words), copied into `out`.
pub fn system_data(mem: &impl Fn(u32) -> u8, block: u32, out: &mut [u8]) -> Option<usize> {
    match word(mem, block + CONFIGURATION_ROOT) {
        0 => None,
        n => data_of(mem, n, out),
    }
}

/// A component's identifier, copied into `out` without a trailing NUL; returns its length.
fn identifier_of(mem: &impl Fn(u32) -> u8, n: u32, out: &mut [u8]) -> usize {
    let (len, at) = (word(mem, n + IDENTIFIER_LENGTH) as usize, word(mem, n + IDENTIFIER));
    if at == 0 {
        return 0;
    }
    let len = (0..len.min(out.len())).find(|&i| mem(at + i as u32) == 0).unwrap_or(len.min(out.len()));
    for (i, b) in out[..len].iter_mut().enumerate() {
        *b = mem(at + i as u32);
    }
    len
}

/// The first display controller node `pred` accepts, in tree order.
fn find_display(mem: &impl Fn(u32) -> u8, block: u32, pred: impl Fn(u32) -> bool) -> Option<u32> {
    let mut n = word(mem, block + CONFIGURATION_ROOT);
    for _ in 0..MAX_NODES {
        if n == 0 {
            return None;
        }
        if word(mem, n + CLASS) == CONTROLLER_CLASS && word(mem, n + TYPE) == DISPLAY_CONTROLLER && pred(n) {
            return Some(n);
        }
        // pre-order: down if there is a child, else across, else up to the next sibling
        let mut next = word(mem, n + CHILD);
        let mut up = n;
        while next == 0 && up != 0 {
            next = word(mem, up + SIBLING);
            up = word(mem, up);
        }
        n = next;
    }
    None
}

/// The first display controller: its identifier into `ident` and its configuration data into `data`;
/// returns their lengths. A node with no data gives none.
pub fn display_node(mem: &impl Fn(u32) -> u8, block: u32, ident: &mut [u8], data: &mut [u8]) -> Option<(usize, usize)> {
    let n = find_display(mem, block, |_| true)?;
    let d = data_of(mem, n, data)?;
    Some((identifier_of(mem, n, ident), d))
}

/// The display controller whose identifier is `name`: its configuration data into `data`; returns the length. For a tree
/// with a second display node ahead of it, which another reader (Setup) takes as the first.
pub fn display_node_named(mem: &impl Fn(u32) -> u8, block: u32, name: &[u8], data: &mut [u8]) -> Option<usize> {
    let n = find_display(mem, block, |n| {
        let mut id = [0u8; 32];
        let len = identifier_of(mem, n, &mut id);
        &id[..len] == name
    })?;
    data_of(mem, n, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    const BASE: u32 = 0x8000_0000;

    fn put(m: &mut [u8], a: u32, v: u32) {
        let o = (a - BASE) as usize;
        m[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// root (0x100) -> child cpu (0x200, sibling video 0x300); video holds `data` at 0x400.
    fn tree() -> Tree {
        let mut m = vec![0u8; 0x1000];
        put(&mut m, BASE + CONFIGURATION_ROOT, BASE + 0x100);
        put(&mut m, BASE + 0x100 + CHILD, BASE + 0x200);
        put(&mut m, BASE + 0x200, BASE + 0x100);
        put(&mut m, BASE + 0x200 + SIBLING, BASE + 0x300);
        put(&mut m, BASE + 0x300, BASE + 0x100);
        put(&mut m, BASE + 0x300 + CLASS, CONTROLLER_CLASS);
        put(&mut m, BASE + 0x300 + TYPE, DISPLAY_CONTROLLER);
        put(&mut m, BASE + 0x300 + DATA_LENGTH, 4);
        put(&mut m, BASE + 0x300 + DATA, BASE + 0x400);
        put(&mut m, BASE + 0x400, 0x1234_5678);
        put(&mut m, BASE + 0x300 + IDENTIFIER_LENGTH, 9);
        put(&mut m, BASE + 0x300 + IDENTIFIER, BASE + 0x500);
        m[0x500..0x509].copy_from_slice(b"SGI-RAD4\0");
        put(&mut m, BASE + OEM_FONT_FILE, BASE + 0x800);
        Tree(m)
    }

    struct Tree(std::vec::Vec<u8>);

    #[test]
    fn the_display_node_is_found_past_its_sibling_with_its_identifier_and_data_copied() {
        let m = tree();
        let mem = |a: u32| m.0[(a - BASE) as usize];
        let (mut id, mut out) = ([0u8; 16], [0u8; 16]);
        assert_eq!(display_node(&mem, BASE, &mut id, &mut out), Some((8, 4)));
        assert_eq!(&id[..8], b"SGI-RAD4");
        assert_eq!(out[..4], 0x1234_5678u32.to_le_bytes());
        assert_eq!(font_address(&mem, BASE), BASE + 0x800);
    }

    #[test]
    fn a_display_node_is_found_by_name_past_another_one() {
        let mut m = tree();
        // root -> cpu 0x200 -> display "G364" 0x600 (with data too) -> display "SGI-RAD4" 0x300
        put(&mut m.0, BASE + 0x200 + SIBLING, BASE + 0x600);
        put(&mut m.0, BASE + 0x600, BASE + 0x100);
        put(&mut m.0, BASE + 0x600 + CLASS, CONTROLLER_CLASS);
        put(&mut m.0, BASE + 0x600 + TYPE, DISPLAY_CONTROLLER);
        put(&mut m.0, BASE + 0x600 + SIBLING, BASE + 0x300);
        put(&mut m.0, BASE + 0x600 + DATA_LENGTH, 4);
        put(&mut m.0, BASE + 0x600 + DATA, BASE + 0x700);
        put(&mut m.0, BASE + 0x700, 0x9abc_def0);
        put(&mut m.0, BASE + 0x600 + IDENTIFIER_LENGTH, 5);
        put(&mut m.0, BASE + 0x600 + IDENTIFIER, BASE + 0x720);
        m.0[0x720..0x725].copy_from_slice(b"G364\0");
        let mem = |a: u32| m.0[(a - BASE) as usize];
        let mut out = [0u8; 16];
        assert_eq!(display_node_named(&mem, BASE, b"SGI-RAD4", &mut out), Some(4));
        assert_eq!(out[..4], 0x1234_5678u32.to_le_bytes());
        assert_eq!(display_node_named(&mem, BASE, b"G364", &mut out), Some(4));
        assert_eq!(out[..4], 0x9abc_def0u32.to_le_bytes());
        assert_eq!(display_node_named(&mem, BASE, b"SGI-RAD", &mut out), None);
        // the unnamed lookup still takes the first
        let mut id = [0u8; 16];
        assert_eq!(display_node(&mem, BASE, &mut id, &mut out), Some((4, 4)));
        assert_eq!(&id[..4], b"G364");
    }

    #[test]
    fn an_identifier_longer_than_the_buffer_is_cut() {
        let m = tree();
        let mem = |a: u32| m.0[(a - BASE) as usize];
        let (mut id, mut out) = ([0u8; 4], [0u8; 16]);
        assert_eq!(display_node(&mem, BASE, &mut id, &mut out), Some((4, 4)));
        assert_eq!(&id, b"SGI-");
    }

    #[test]
    fn the_system_node_data_is_copied_and_a_node_without_data_gives_none() {
        let mut m = tree();
        put(&mut m.0, BASE + 0x100 + DATA_LENGTH, 4);
        put(&mut m.0, BASE + 0x100 + DATA, BASE + 0x400);
        let mem = |a: u32| m.0[(a - BASE) as usize];
        let mut out = [0u8; 16];
        assert_eq!(system_data(&mem, BASE, &mut out), Some(4));
        assert_eq!(out[..4], 0x1234_5678u32.to_le_bytes());
        assert_eq!(system_data(&mem, BASE, &mut [0u8; 2]), None);
        let m = tree();
        let mem = |a: u32| m.0[(a - BASE) as usize];
        assert_eq!(system_data(&mem, BASE, &mut out), None);
    }

    #[test]
    fn no_display_node_or_a_loop_gives_none() {
        let mut m = tree();
        put(&mut m.0, BASE + 0x300 + TYPE, 21);
        let mem = |a: u32| m.0[(a - BASE) as usize];
        assert_eq!(display_node(&mem, BASE, &mut [0u8; 16], &mut [0u8; 16]), None);
        let mut l = tree();
        put(&mut l.0, BASE + 0x300 + TYPE, 21);
        put(&mut l.0, BASE + 0x300 + SIBLING, BASE + 0x200);
        let mem = |a: u32| l.0[(a - BASE) as usize];
        assert_eq!(display_node(&mem, BASE, &mut [0u8; 16], &mut [0u8; 16]), None);
    }
}
