//! The command layer of the FIFO boards: the writer that polls a board's flow status and then bursts at most
//! that many words, the accounting of the command left open if a bug check lands mid-burst, and the bounded
//! wait both use. Chip-free: a head supplies [`Flow`], [`Framer`] and a [`LaneRule`].
#![no_std]

#[cfg(test)]
extern crate std;

mod account;
mod lane;
mod wait;
mod writer;

#[cfg(test)]
mod tests;

pub use account::Accounting;
pub use lane::{AddrXor4, LaneRule, PassThrough};
pub use wait::{wait_reg, Stall, Timeout, Wait};
pub use writer::{Error, Flow, Framer, SyncPolicy, Writer};
