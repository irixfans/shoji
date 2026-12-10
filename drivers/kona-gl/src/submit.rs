//! Cuts a context's words into `SUBMIT` escape bodies: at command boundaries, each within the display driver's word limit.
use alloc::vec::Vec;
use kona::glsub::{FLAG_FINISH, MAX_WORDS};
use kona::glwire::{self, Bad};

/// The bodies for `words` of context `ctx`, in order. `finish` marks the last one. A command longer than a body, or a word that starts no
/// command of the table, is an error and nothing is sent.
pub fn bodies(ctx: u32, mut words: &[u32], finish: bool) -> Result<Vec<Vec<u8>>, Bad> {
    glwire::check(words)?;
    let mut out = Vec::new();
    while !words.is_empty() {
        let n = glwire::boundary(words, MAX_WORDS)?;
        let (run, rest) = words.split_at(n);
        let flags = if finish && rest.is_empty() { FLAG_FINISH } else { 0 };
        let mut b = Vec::with_capacity(12 + 4 * n);
        for w in [ctx, flags, n as u32].iter().chain(run) {
            b.extend_from_slice(&w.to_le_bytes());
        }
        out.push(b);
        words = rest;
    }
    Ok(out)
}
