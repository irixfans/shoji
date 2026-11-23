//! Load, Invoke and Execute: run a little-endian ECOFF program at its link
//! address, as the Jazz firmware does for NT's loaders.
use super::status::*;
use super::{files, memdesc};
use crate::coff::{self, Image};
use crate::{cpu, p};

pub fn load(path: &[u8]) -> Result<Image, u32> {
    let id = files::open(path, 0)?;
    let r = coff::load(&mut |off, buf| files::read_at(id, off, buf));
    files::close(id);
    let img = r?;
    // The loaded range joins the descriptor list; a program loaded earlier drops out.
    memdesc::rebuild(Some(((img.low & 0x1fff_ffff) >> 12, ((img.high & 0x1fff_ffff) + 0xfff) >> 12)));
    Ok(img)
}

pub fn execute(path: &[u8], argc: u32, argv: u32, envp: u32) -> u32 {
    let img = match load(path) {
        Ok(i) => i,
        Err(e) => return e,
    };
    // ARC start-up: stack just below the load address, a0..a2 = argc, argv, envp.
    p!("[arc] Invoke: entry {:#x} stack {:#x}\n", img.entry, img.low - 16);
    let r = unsafe { cpu::invoke(img.entry, img.low - 16, argc, argv, envp) };
    p!("[arc] program returned {}\n", r);
    if r == ESUCCESS { ESUCCESS } else { r }
}
