//! Where each NT processor sits: the node (Hub nasid) and slice of its restart block's ProcessorId. The table is read from
//! the stage's chain, so nothing downstream assumes nodes of equal size or a processor's number.
use crate::irq::MAX_CPUS;
use arcfw::restart::{block_address, SIGNATURE, SPB_KSEG0};
use core::ops::Range;
use mmio::Backend;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub nasid: u8,
    pub slice: u8,
}

/// NT processors by number, in restart-block order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cpus {
    at: [Place; MAX_CPUS as usize],
    n: u8,
}

/// The KSEG0 form of a KSEG1 address: slice B's KSEG1 reaches the first 128 KiB with bit 16 flipped.
pub fn cached(block: u32) -> u32 {
    block & !(1 << 29)
}

/// The place the stage gives ProcessorId `id`: it numbers a node's slices, then the next node's, and node k is nasid k.
/// This is the one place that encoding is read; a stage that names nasids in the id changes only this.
fn place_of_id(id: u32, slices: u8) -> Option<Place> {
    let slices = u32::from(slices.clamp(1, 2));
    Some(Place { nasid: u8::try_from(id / slices).ok()?, slice: (id % slices) as u8 })
}

impl Cpus {
    /// The boot processor alone: node 0, slice A.
    pub const fn boot() -> Cpus {
        Cpus { at: [Place { nasid: 0, slice: 0 }; MAX_CPUS as usize], n: 1 }
    }

    /// The table for ProcessorIds in chain order. The list ends at the first id that is not the next slice of its node
    /// or slice A of a higher one, so a node's processors stay together, in slice order, which `node` relies on.
    /// Processor 0 is always the boot processor's.
    pub fn from_ids(ids: &[u32], slices: u8) -> Cpus {
        let mut t = Cpus::boot();
        t.n = 0;
        for &id in ids.iter().take(MAX_CPUS as usize) {
            let Some(p) = place_of_id(id, slices) else { break };
            let next = match t.n.checked_sub(1).map(|i| t.at[i as usize]) {
                None => p == Place { nasid: 0, slice: 0 },
                Some(last) => (p.nasid == last.nasid && p.slice == last.slice + 1) || (p.nasid > last.nasid && p.slice == 0),
            };
            if !next {
                break;
            }
            t.at[t.n as usize] = p;
            t.n += 1;
        }
        if t.n == 0 {
            return Cpus::boot();
        }
        t
    }

    /// The table of the restart blocks the stage chained from the SPB. A block that fails the signature or address check
    /// ends the chain.
    pub fn from_blocks<B: Backend>(b: &mut B, slices: u8) -> Cpus {
        let mut ids = [0u32; MAX_CPUS as usize];
        let mut n = 0;
        let mut at = b.ram_load32(SPB_KSEG0 + 12);
        while n < ids.len() && block_address(at) && b.ram_load32(at) == SIGNATURE {
            ids[n] = b.ram_load32(at + 24);
            n += 1;
            at = b.ram_load32(at + 12);
        }
        Cpus::from_ids(&ids[..n], slices)
    }

    pub fn len(&self) -> u8 {
        self.n
    }

    pub fn place(&self, cpu: u8) -> Option<Place> {
        (cpu < self.n).then(|| self.at[cpu as usize])
    }

    /// The NT processor on `slice` of node `nasid`.
    pub fn cpu_at(&self, nasid: u8, slice: u8) -> Option<u8> {
        (0..self.n).find(|&c| self.at[c as usize] == Place { nasid, slice })
    }

    /// The nodes that have a processor, each once, and how many.
    pub fn nodes(&self) -> ([u8; MAX_CPUS as usize], usize) {
        let mut out = [0u8; MAX_CPUS as usize];
        let mut n = 0;
        for place in &self.at[..self.n as usize] {
            if !out[..n].contains(&place.nasid) {
                out[n] = place.nasid;
                n += 1;
            }
        }
        (out, n)
    }

    /// The processors of node `nasid`: consecutive numbers, the slice number being the offset in the range.
    pub fn node(&self, nasid: u8) -> Range<usize> {
        let mut on = (0..self.n).filter(|&c| self.at[c as usize].nasid == nasid);
        let Some(first) = on.next() else { return 0..0 };
        first as usize..on.last().unwrap_or(first) as usize + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    fn p(nasid: u8, slice: u8) -> Place {
        Place { nasid, slice }
    }

    fn places(t: &Cpus) -> std::vec::Vec<Place> {
        (0..t.len()).map(|c| t.place(c).unwrap()).collect()
    }

    #[test]
    fn two_nodes_of_two_fill_a_node_before_the_next() {
        let t = Cpus::from_ids(&[0, 1, 2, 3], 2);
        assert_eq!(places(&t), [p(0, 0), p(0, 1), p(1, 0), p(1, 1)]);
        assert_eq!(Cpus::from_ids(&[0, 1], 1).place(1), Some(p(1, 0)), "one slice per node: processor 1 is node 1's");
    }

    #[test]
    fn up_to_eight_processors_are_placed_and_a_ninth_is_not() {
        let ids: std::vec::Vec<u32> = (0..9).collect();
        let t = Cpus::from_ids(&ids, 2);
        assert_eq!(t.len(), 8);
        assert_eq!(t.place(7), Some(p(3, 1)));
        assert_eq!(t.place(8), None);
        assert!(arcfw::restart::MAX_CPUS as u8 <= MAX_CPUS, "the HAL holds every block the stage can chain");
    }

    #[test]
    fn a_processor_is_found_by_its_node_and_slice_and_a_node_by_its_range() {
        let t = Cpus::from_ids(&[0, 1, 2, 3, 4], 2);
        assert_eq!((t.cpu_at(0, 1), t.cpu_at(1, 0), t.cpu_at(2, 0), t.cpu_at(2, 1)), (Some(1), Some(2), Some(4), None));
        assert_eq!((t.node(0), t.node(1), t.node(2), t.node(3)), (0..2, 2..4, 4..5, 0..0));
    }

    #[test]
    fn a_node_is_listed_once_however_many_processors_it_has() {
        let (nodes, n) = Cpus::from_ids(&[0, 1, 2, 3, 4], 2).nodes();
        assert_eq!(&nodes[..n], [0, 1, 2]);
        let (nodes, n) = Cpus::boot().nodes();
        assert_eq!(&nodes[..n], [0]);
    }

    #[test]
    fn a_chain_out_of_node_order_ends_the_table_rather_than_being_guessed() {
        // 0, 1 then node 1's slice B before its slice A: nothing after the break is placed
        assert_eq!(Cpus::from_ids(&[0, 1, 3, 2], 2).len(), 2);
        assert_eq!(Cpus::from_ids(&[0, 2, 3], 2).node(1), 1..3, "a node of one processor beside a node of two is placed");
        assert_eq!(Cpus::from_ids(&[0, 3], 2).len(), 1, "slice B of node 1 without its slice A");
        assert_eq!(Cpus::from_ids(&[1, 2], 2).len(), 1, "the boot processor is slice A of node 0");
        assert_eq!(Cpus::from_ids(&[0, 0], 2).len(), 1, "a repeated id");
    }

    #[test]
    fn no_blocks_leave_the_boot_processor_alone() {
        let t = Cpus::from_ids(&[], 2);
        assert_eq!((t.len(), t.place(0), t.place(1)), (1, Some(p(0, 0)), None));
    }

    const BLOCKS: u32 = 0xa000_2000;

    fn chained(r: &mut Recorder, ids: &[u32]) {
        r.ram.insert(SPB_KSEG0 + 12, BLOCKS);
        for (i, id) in ids.iter().enumerate() {
            let at = BLOCKS + 64 * i as u32;
            r.ram.insert(at, SIGNATURE);
            r.ram.insert(at + 12, if i + 1 < ids.len() { at + 64 } else { 0 });
            r.ram.insert(at + 24, *id);
        }
    }

    #[test]
    fn the_table_is_read_from_the_chained_restart_blocks() {
        let mut r = Recorder::new();
        chained(&mut r, &[0, 1, 2, 3, 4, 5, 6, 7]);
        let t = Cpus::from_blocks(&mut r, 2);
        assert_eq!((t.len(), t.place(5)), (8, Some(p(2, 1))));
        let mut r = Recorder::new();
        chained(&mut r, &[0, 1, 2]);
        r.ram.insert(BLOCKS + 64, 0);
        assert_eq!(Cpus::from_blocks(&mut r, 2).len(), 1, "a block without the signature ends the chain");
        assert_eq!(Cpus::from_blocks(&mut Recorder::new(), 2).len(), 1, "no SPB: the boot processor alone");
    }
}
