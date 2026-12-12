//! The pipe's hand-back at a bug check (`HwResetHw`): the display driver keeps the writer's `Accounting` in the STOP block's
//! tail and the miniport finishes the command it left open (kona `platforms/ir/command-cut-short.md`, sections 2 and 4).
use crate::attach::Pipe;
use crate::wire::owed_fits;
use crate::xg;
use cmd_core::{Accounting, Error, LaneRule, Stall};
use gdi_core::stopblock::{StopBlock, STATE_DEAD, STATE_TAKEN_BACK, STATE_UNSET};
use kona_defs::token::CONTEXT_CLEAN_UP_EVENT_CODE;
use mmio::Io;

/// Tail words the accounting takes: its memory layout, `sent` low word first.
pub const ACCT_WORDS: usize = 6;
/// The event code IRIX's kernel sends with the mop-up token (`KONAdestroyddrn`; kona `command-cut-short.md` section 2).
pub const MOPUP_EVENT: u32 = 0x103;

/// The accounting as the tail's words.
pub fn pack(a: &Accounting) -> [u32; ACCT_WORDS] {
    [a.sent as u32, (a.sent >> 32) as u32, a.first, a.owed, a.burst_open, a.dead]
}

pub fn unpack(w: &[u32; ACCT_WORDS]) -> Accounting {
    Accounting { sent: u64::from(w[1]) << 32 | u64::from(w[0]), first: w[2], owed: w[3], burst_open: w[4], dead: w[5] }
}

/// The accounting the display driver published, `None` when it never did.
pub fn published(b: &StopBlock) -> Option<Accounting> {
    // SAFETY: plain reads of fields the block owns; a frozen CPU's last stores are what is wanted
    let len = unsafe { core::ptr::addr_of!(b.tail_len).read_volatile() };
    if len as usize != ACCT_WORDS {
        return None;
    }
    let mut w = [0u32; ACCT_WORDS];
    for (i, v) in w.iter_mut().enumerate() {
        // SAFETY: as above
        *v = unsafe { core::ptr::addr_of!(b.tail[i]).read_volatile() };
    }
    Some(unpack(&w))
}

/// Why the accounting could not be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The display driver never published one.
    Unpublished,
    /// A poll on the full command FIFO ran out, so the writer stopped counting.
    Dead,
    /// The open command is no command of the wire table, or owes more than it has.
    Inconsistent,
}

/// What the take-back did to the pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    /// No display driver ran, so the pipe is as the miniport left it between whole commands.
    NotStarted,
    /// Already taken back; nothing sent.
    Done,
    /// No command was open.
    Closed,
    /// The open command was finished with this many zero words.
    Padded(u32),
    /// The accounting was lost, so the privileged mop-up packet went out.
    MoppedUp(Lost),
}

/// Whether `a` names a command the wire table can finish, and so a pad is safe.
fn consistent(a: &Accounting) -> bool {
    owed_fits(a.first, a.owed)
}

/// IRIX's privileged mop-up packet: kick `PRIV|FORCE`, the token, kick `PRIV`, the event code, kick 0. That it works from
/// inside a half command is inferred; if not, the interface reads it as payload.
fn mop_up<B: Io + Stall>(io: &mut B, pipe: &Pipe, bound_us: u64) -> Result<(), Error> {
    let mut w = pipe.writer();
    w.bound_us = bound_us;
    // a timeout marks this scratch accounting dead, not the block's
    w.poll(io, &mut Accounting::new(), 2)?;
    let kick = |io: &mut B, v: u32| {
        pipe.lanes.wr(io, pipe.base + xg::KICK, v);
        io.sync();
    };
    kick(io, xg::KICK_PRIV | xg::KICK_FORCE);
    w.lane.store32(io, w.port, CONTEXT_CLEAN_UP_EVENT_CODE);
    io.sync();
    kick(io, xg::KICK_PRIV);
    w.lane.store32(io, w.port, MOPUP_EVENT);
    io.sync();
    kick(io, 0);
    Ok(())
}

/// Finishes or abandons the command the display driver left open so the HAL can draw X tokens, with every wait bounded by
/// `bound_us`. On a timeout the block says dead and the HAL keeps the serial console.
pub fn take_back<B: Io + Stall>(io: &mut B, pipe: &Pipe, block: &mut StopBlock, bound_us: u64) -> Result<Recovery, Error> {
    // SAFETY: the block is ours; a frozen CPU's last stores are what is wanted
    let state = unsafe { core::ptr::addr_of!(block.state).read_volatile() };
    match state {
        STATE_TAKEN_BACK => return Ok(Recovery::Done),
        STATE_UNSET => return Ok(Recovery::NotStarted),
        _ => {}
    }
    let acct = published(block);
    let a = acct.unwrap_or_default();
    (block.open_first, block.open_owed, block.open_burst, block.open_sent) = (a.first, a.owed, a.burst_open, a.sent as u32);

    let lost = match acct {
        None => Some(Lost::Unpublished),
        Some(a) if a.is_dead() => Some(Lost::Dead),
        Some(a) if !consistent(&a) => Some(Lost::Inconsistent),
        Some(_) => None,
    };
    let mut a = a;
    let done = match lost {
        Some(why) => mop_up(io, pipe, bound_us).map(|()| {
            a.sent += 2;
            Recovery::MoppedUp(why)
        }),
        None => {
            let mut w = pipe.writer();
            w.bound_us = bound_us;
            let owed = a.owed;
            w.pad(io, &mut a).map(|()| if owed != 0 { Recovery::Padded(owed) } else { Recovery::Closed })
        }
    };
    let ok = done.is_ok();
    if ok {
        // between whole commands now and the HAL's: the display driver's writer must not draw over the STOP screen when
        // win32k, which keeps running after a hard error, paints again
        a.owed = 0;
        a.burst_open = 0;
        a.dead = 1;
        for (i, v) in pack(&a).into_iter().enumerate() {
            // SAFETY: as above
            unsafe { core::ptr::addr_of_mut!(block.tail[i]).write_volatile(v) }
        }
        block.tail_len = ACCT_WORDS as u32;
        block.takeovers += 1;
    }
    block.state = if ok { STATE_TAKEN_BACK } else { STATE_DEAD };
    done
}
