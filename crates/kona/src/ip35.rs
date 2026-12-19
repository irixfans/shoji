//! The InfiniteReality4 attach on an IP35 node (Onyx 350), as far as the pages give it (kona `platforms/ir/ip35-attach.md`,
//! `reset-and-interrupts.md` section 5; chips `platforms/ip35/graphics-widget-attach.md` sections 2 and 5): the window, the
//! crossbar credit rule, the widget-control fields and the Hub's request-buffer entry. [`plan`] gives a plan only when every input it
//! needs is known; [`attach`] reads the crossbar's identity word from widget 0's own window (the kernels reach the same register through a big
//! window whose translation entry nobody has read, so that it is the same word is inferred) and refuses without it, writing nothing.
use crate::attach::{self, Error, Pipe};
use crate::hub;
use crate::xg;
use cmd_core::{Stall, Wait};
use mmio::{Io, Lane};

/// Bedrock nodes put the node number in address bits 39:33 (IP27's Hub: 32). 7 bits wide.
pub const NODE_SHIFT: u32 = 33;
pub const NODES: u64 = 128;
/// The pipe's window: 16 MiB per widget in the uncached I/O space (software expectation, `kona_attach` 0xf2c-0xf5c).
const IO_WINDOW: u64 = 0x9200_0000_0000_0000;
/// The values `hub_setup_prb(nasid, widget, 3, 2)` is called with for a pipe.
pub const PRB_CREDITS: u8 = 3;
pub const PRB_MODE: u32 = 2;

/// The widget's register window. None for a widget above 15 or a node above 127.
pub const fn window(nasid: u64, widget: u32) -> Option<u64> {
    if nasid >= NODES || widget > 15 {
        return None;
    }
    Some(IO_WINDOW + (nasid << NODE_SHIFT) + ((widget as u64) << 24))
}

/// The crossbar credits the attach writes into the widget control register: 4 when the crossbar's identity word has a part number, else 3
/// below revision 3 and 4 from it (`kona_reset_adaptor`; that the word is the crossbar's own WIDGET_ID is inferred).
pub const fn crossbar_credits(xbar_id: u32) -> u32 {
    let part = (xbar_id >> 12) & 0xffff;
    let rev = xbar_id >> 28;
    if part != 0 || rev >= 3 { 4 } else { 3 }
}

/// Whether a board record for `(widget, node)` is the one a pipe seen from `node` belongs to: the same widget and the same node, or the
/// record's node being this node's crossbar peer (a Bedrock pair shares a crossbar, so either reaches the pipe; inferred).
pub const fn same_pipe(record_widget: u32, record_node: u64, widget: u32, node: u64, record_node_peer: u64) -> bool {
    record_widget == widget && (record_node == node || record_node_peer == node)
}

/// What a caller could not supply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Not a crossbar port a pipe uses, or not a node.
    Place { nasid: u64, widget: u32 },
    /// The crossbar's identity word, which the caller did not read.
    Missing,
}

/// The attach as data: where the pipe is, the fields for its widget control register, and the Hub entry to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub window: u64,
    /// For `xg::XT_CTRL_RESET |`: the Hub widget as the interrupt target, the credits, the widget.
    pub ctrl_fields: u32,
    pub credits: u32,
    /// The entry's address; its new value is `hub::prb_value(old, PRB_CREDITS, PRB_MODE)`.
    pub prb: u64,
    /// The same entry through the node's local alias, for the firmware stage writing its own node's Hub (inferred: the page gives both forms).
    pub prb_local: u64,
}

impl Plan {
    pub const fn prb_value(old: u64) -> u64 {
        hub::prb_value(old, PRB_CREDITS, PRB_MODE)
    }
}

/// The attach for the pipe at `widget` of node `nasid`, whose interrupts the Hub widget `hub_widget` takes (11 on an Onyx 350: inferred). The
/// crossbar's identity word is the one input the caller has to read; a plan without it is refused. The Hub entry is the kernels' node-addressed
/// alias of the II block plus `nasid << 33`.
pub const fn plan(nasid: u64, widget: u32, hub_widget: u32, crossbar_word: Option<u32>) -> Result<Plan, Refusal> {
    let Some(window) = window(nasid, widget) else { return Err(Refusal::Place { nasid, widget }) };
    let Some(xbar) = crossbar_word else { return Err(Refusal::Missing) };
    let Some(prb) = hub::prb_address(hub::II_NODE_ALIAS + (nasid << NODE_SHIFT), widget) else { return Err(Refusal::Place { nasid, widget }) };
    let Some(prb_local) = hub::prb_address(hub::II_LOCAL_ALIAS, widget) else { return Err(Refusal::Place { nasid, widget }) };
    let credits = crossbar_credits(xbar);
    Ok(Plan { window, ctrl_fields: xg::ctrl_fields(widget, hub_widget, credits), credits, prb, prb_local })
}

/// Why an attach did not happen. `Refused` and `NotPipe` leave the pipe, the crossbar and the Hub untouched; `Attach` is `bring_up`'s own failure
/// after the Hub entry was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Refused(Refusal),
    /// The widget's identity word is not the pipe's under any lane rule.
    NotPipe(u32),
    Attach(Error),
}

/// A pipe attached on an IP35 node, with what the attach used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attached {
    pub pipe: Pipe,
    pub plan: Plan,
    /// The crossbar's identity word the credits came from.
    pub crossbar: u32,
}

/// The physical I/O address `Io` takes for an address in the uncached I/O window: the window's own bits removed.
const fn io_pa(window_addr: u64) -> u64 {
    window_addr - IO_WINDOW
}

/// Attaches the pipe at `widget` of node `nasid` as IRIX does: read the crossbar's identity word (widget 0, offset 4, under the lane rule the
/// pipe's own identity reads under: inferred to be the one rule of this processor's view of XIO widgets), plan, write the Hub's request-buffer
/// entry through `hub_lane`, then `bring_up` with the planned widget-control fields. Nothing is written until the pipe has answered as one and
/// the crossbar word is read, so a refusal leaves every register as the PROM had it.
pub fn attach<B: Io + Stall>(b: &mut B, nasid: u64, widget: u32, hub_widget: u32, hub_lane: Lane, wait: Wait, map_test: u32) -> Result<Attached, Failure> {
    // a port with no Hub entry is no pipe port: refuse before reading anything
    let (Some(window), Some(_)) = (window(nasid, widget), hub::prb_index(widget)) else { return Err(Failure::Refused(Refusal::Place { nasid, widget })) };
    let base = io_pa(window);
    let Some(lane) = attach::identity_lanes(b, base).next() else { return Err(Failure::NotPipe(b.read32(base + xg::WIDGET_ID))) };
    let word = lane.read32(b, io_pa(window_zero(nasid)) + xg::WIDGET_ID);
    let crossbar = (word & 1 != 0 && word != u32::MAX).then_some(word);
    let plan = plan(nasid, widget, hub_widget, crossbar).map_err(Failure::Refused)?;
    let entry = io_pa(plan.prb_local);
    let old = hub_lane.read64(b, entry);
    hub_lane.write64(b, entry, Plan::prb_value(old));
    b.sync();
    let pipe = attach::bring_up(b, base, wait, plan.ctrl_fields, map_test).map_err(Failure::Attach)?;
    Ok(Attached { pipe, plan, crossbar: word })
}

/// Widget 0's window of node `nasid`: the crossbar's own registers.
const fn window_zero(nasid: u64) -> u64 {
    IO_WINDOW + (nasid << NODE_SHIFT)
}

impl Refusal {
    /// One line for the stage's console.
    pub const fn why(&self) -> &'static str {
        match self {
            Refusal::Place { .. } => "not a crossbar port or node an InfiniteReality4 pipe attaches at",
            Refusal::Missing => "the crossbar's identity word is not read",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_has_a_33_bit_node_shift_and_16_mib_a_widget() {
        assert_eq!(window(0, 10), Some(0x9200_0000_0a00_0000));
        assert_eq!(window(3, 10), Some(0x9200_0000_0000_0000 + (3 << 33) + 0x0a00_0000));
        assert_eq!(window(127, 0), Some(0x9200_0000_0000_0000 + (127 << 33)));
        assert_eq!([window(128, 10), window(0, 16)], [None, None]);
    }

    #[test]
    fn a_crossbar_with_a_part_number_or_revision_3_or_more_gets_four_credits() {
        assert_eq!(crossbar_credits(0xd100 << 12), 4);
        assert_eq!(crossbar_credits(2 << 28 | 0xd000 << 12), 4, "a part number wins over an old revision");
        assert_eq!([crossbar_credits(0), crossbar_credits(2 << 28)], [3, 3]);
        assert_eq!([crossbar_credits(3 << 28), crossbar_credits(0xf << 28)], [4, 4]);
    }

    #[test]
    fn a_pipe_keys_on_widget_and_node_or_the_nodes_crossbar_peer() {
        assert!(same_pipe(10, 0, 10, 0, 1));
        assert!(same_pipe(10, 1, 10, 0, 0), "the peer's record is this pipe's");
        assert!(!same_pipe(11, 0, 10, 0, 0), "another widget");
        assert!(!same_pipe(10, 4, 10, 0, 5), "the same widget number under another brick");
    }

    #[test]
    fn a_plan_is_refused_while_the_crossbar_word_is_unread_or_the_place_is_no_pipe_port() {
        assert_eq!(plan(0, 10, 11, None), Err(Refusal::Missing));
        assert_eq!(plan(0, 16, 11, Some(0)), Err(Refusal::Place { nasid: 0, widget: 16 }));
        assert_eq!(plan(0, 5, 11, Some(0)), Err(Refusal::Place { nasid: 0, widget: 5 }), "widgets 1 to 7 have no entry");
    }

    #[test]
    fn a_plan_with_every_input_gives_the_window_the_fields_and_the_entry() {
        let p = plan(2, 10, 11, Some(0xd100 << 12 | 3 << 28)).unwrap();
        assert_eq!(p.window, 0x9200_0000_0a00_0000 + (2 << 33));
        assert_eq!(p.credits, 4);
        assert_eq!(xg::XT_CTRL_RESET | p.ctrl_fields, 0x02e4_0200 | 4 << 12 | 10, "target 11, four credits, widget 10");
        assert_eq!(p.prb, 0x9200_0000_01c0_0198 + (2 << 33) + 8 * 3, "the node's alias plus the entry of widget 10");
        assert_eq!(p.prb_local, 0x9200_0000_0140_0198 + 8 * 3, "the same entry through the node's own alias, whatever the node");
        assert_eq!(Plan::prb_value(0xffff_ffff_ffff_ffff) & 0xff, 3);
    }

    #[test]
    fn the_refusal_says_what_is_missing() {
        assert!(Refusal::Missing.why().contains("identity"));
    }
}
