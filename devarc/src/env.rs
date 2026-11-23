//! ARC environment: NAME=VALUE strings in a RAM buffer, names case-insensitive.
//! Nothing persists across a reset; this is a development loader.
use crate::cpu::Global;
use crate::mem;

const SIZE: usize = 2048;
static BUF: Global<[u8; SIZE]> = Global::new([0; SIZE]);

fn buf() -> &'static mut [u8; SIZE] {
    BUF.m()
}

pub fn clear() {
    buf().fill(0);
}

/// The (offset, length) of each entry, excluding the NUL.
fn entries() -> impl Iterator<Item = (usize, usize)> {
    let b = buf();
    let mut off = 0;
    core::iter::from_fn(move || {
        if off >= SIZE || b[off] == 0 {
            return None;
        }
        let len = b[off..].iter().position(|&c| c == 0)?;
        let e = (off, len);
        off += len + 1;
        Some(e)
    })
}

pub fn get(name: &[u8]) -> Option<u32> {
    let b = buf();
    entries().find_map(|(o, l)| {
        let e = &b[o..o + l];
        let eq = e.iter().position(|&c| c == b'=')?;
        mem::eq_nocase(&e[..eq], name).then(|| b.as_ptr() as u32 + (o + eq + 1) as u32)
    })
}

pub fn set(name: &[u8], value: &[u8]) -> bool {
    let b = buf();
    if let Some((o, l)) = entries().find(|&(o, l)| {
        let e = &b[o..o + l];
        e.iter().position(|&c| c == b'=').is_some_and(|eq| mem::eq_nocase(&e[..eq], name))
    }) {
        b.copy_within(o + l + 1.., o); // drop the old entry
    }
    let end = entries().last().map_or(0, |(o, l)| o + l + 1);
    let need = name.len() + 1 + value.len() + 2;
    if end + need > SIZE {
        return false;
    }
    b[end..end + name.len()].copy_from_slice(name);
    b[end + name.len()] = b'=';
    b[end + name.len() + 1..end + name.len() + 1 + value.len()].copy_from_slice(value);
    let tail = end + name.len() + 1 + value.len();
    b[tail] = 0;
    b[tail + 1] = 0;
    true
}

/// Addresses of every entry, for envp.
pub fn each(mut f: impl FnMut(u32)) {
    let base = buf().as_ptr() as u32;
    for (o, _) in entries() {
        f(base + o as u32);
    }
}

/// The entries as NAME=VALUE strings, each NUL-terminated and the list ended by
/// a second NUL, copied to `dst`; returns the length.
pub fn copy_to(dst: &mut [u8]) -> usize {
    let n = entries().last().map_or(0, |(o, l)| o + l + 1) + 1;
    dst[..n].copy_from_slice(&buf()[..n]);
    n
}
