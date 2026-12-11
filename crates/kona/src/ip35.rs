//! The InfiniteReality4 attach on an IP35 node (Onyx 350), as far as the pages give it (kona `platforms/ir/ip35-attach.md`,
//! `reset-and-interrupts.md` section 5; chips `platforms/ip35/graphics-widget-attach.md` sections 2 and 5): the window, the
//! crossbar credit rule, the widget-control fields and the Hub's request-buffer entry. [`plan`] gives a plan only when every input it
//! needs is known. The Hub entry's base address is not in any held file, so today every plan is refused, and a caller that writes
//! nothing on a refusal never touches the Hub.
use crate::hub;
use crate::xg;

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
    /// An input the pages leave unknown or the caller did not read: the crossbar's identity word, the Hub's local alias base.
    Missing { crossbar_word: bool, prb_base: bool },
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
}

impl Plan {
    pub const fn prb_value(old: u64) -> u64 {
        hub::prb_value(old, PRB_CREDITS, PRB_MODE)
    }
}

/// The attach for the pipe at `widget` of node `nasid`, whose interrupts the Hub widget `hub_widget` takes (11 on an Onyx 350: inferred). The
/// crossbar's identity word and the Hub's local alias base are the two inputs no held file gives; a plan without either is refused.
pub const fn plan(nasid: u64, widget: u32, hub_widget: u32, crossbar_word: Option<u32>, prb_base: Option<u64>) -> Result<Plan, Refusal> {
    let Some(window) = window(nasid, widget) else { return Err(Refusal::Place { nasid, widget }) };
    let (Some(xbar), Some(base)) = (crossbar_word, prb_base) else {
        return Err(Refusal::Missing { crossbar_word: crossbar_word.is_none(), prb_base: prb_base.is_none() });
    };
    let Some(prb) = hub::prb_address(base, widget) else { return Err(Refusal::Place { nasid, widget }) };
    let credits = crossbar_credits(xbar);
    Ok(Plan { window, ctrl_fields: xg::ctrl_fields(widget, hub_widget, credits), credits, prb })
}

impl Refusal {
    /// One line for the stage's console.
    pub const fn why(&self) -> &'static str {
        match self {
            Refusal::Place { .. } => "not a crossbar port or node an InfiniteReality4 pipe attaches at",
            Refusal::Missing { crossbar_word: true, prb_base: true } => "the crossbar's identity word is not read and the Hub's request-buffer base is not in any source",
            Refusal::Missing { crossbar_word: true, prb_base: false } => "the crossbar's identity word is not read",
            Refusal::Missing { crossbar_word: false, prb_base: _ } => "the Hub's request-buffer base is not in any source",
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
    fn a_plan_is_refused_while_the_hub_base_or_the_crossbar_word_is_unknown() {
        assert_eq!(plan(0, 10, 11, Some(0xd100 << 12), None), Err(Refusal::Missing { crossbar_word: false, prb_base: true }));
        assert_eq!(plan(0, 10, 11, None, Some(hub::II_LOCAL_ALIAS)), Err(Refusal::Missing { crossbar_word: true, prb_base: false }));
        assert_eq!(plan(0, 10, 11, None, None), Err(Refusal::Missing { crossbar_word: true, prb_base: true }));
        assert_eq!(plan(0, 16, 11, Some(0), Some(0)), Err(Refusal::Place { nasid: 0, widget: 16 }));
        assert_eq!(plan(0, 5, 11, Some(0), Some(0)), Err(Refusal::Place { nasid: 0, widget: 5 }), "widgets 1 to 7 have no entry");
    }

    #[test]
    fn a_plan_with_every_input_gives_the_window_the_fields_and_the_entry() {
        let p = plan(0, 10, 11, Some(0xd100 << 12 | 3 << 28), Some(0x9200_0000_0040_0000)).unwrap();
        assert_eq!(p.window, 0x9200_0000_0a00_0000);
        assert_eq!(p.credits, 4);
        assert_eq!(xg::XT_CTRL_RESET | p.ctrl_fields, 0x02e4_0200 | 4 << 12 | 10, "target 11, four credits, widget 10");
        assert_eq!(p.prb, 0x9200_0000_0040_0198 + 8 * 3);
        assert_eq!(Plan::prb_value(0xffff_ffff_ffff_ffff) & 0xff, 3);
    }

    #[test]
    fn the_refusal_says_what_is_missing() {
        assert!(Refusal::Missing { crossbar_word: true, prb_base: true }.why().contains("base"));
        assert!(Refusal::Missing { crossbar_word: true, prb_base: false }.why().contains("identity"));
    }
}
