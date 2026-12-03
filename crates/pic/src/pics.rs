//! The PICs of one board and the PCI bus number NT sees each head as.
use crate::{irq, Head, HEADS, PINS};

/// A Tezro's two- and four-processor board has two PICs; every other board one.
pub const MAX: usize = 2;

/// The board's PIC widgets, first PIC first. Bus *n* is head *n* % 2 of PIC *n* / 2, so the first PIC's heads are buses 0 and 1 and
/// the second's 2 and 3. Which head of widget 11 is bus 2 is unknown; the order is a choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pics {
    widgets: [u8; MAX],
    count: u8,
}

impl Pics {
    pub const fn new(first: u8, second: Option<u8>) -> Pics {
        match second {
            Some(w) => Pics { widgets: [first, w], count: 2 },
            None => Pics { widgets: [first, 0], count: 1 },
        }
    }

    pub const fn count(self) -> u8 {
        self.count
    }

    /// PCI buses, which is heads.
    pub const fn buses(self) -> u8 {
        self.count * HEADS
    }

    /// Which buses the ARC configuration tree needs a `PCI` node for, as a bit mask: bus 0, and each later bus with a card
    /// (`present[bus]` is its device mask). NT's `videoprt` calls a PCI display miniport only for the buses the tree names.
    pub fn described_buses(self, present: &[u32]) -> u8 {
        (0..self.buses()).filter(|&b| b == 0 || present.get(b as usize).is_some_and(|&m| m != 0)).fold(0, |m, b| m | 1 << b)
    }

    pub const fn widget(self, index: u8) -> Option<u8> {
        if index < self.count { Some(self.widgets[index as usize]) } else { None }
    }

    /// The head that is PCI bus `bus`.
    pub const fn head(self, bus: u8) -> Option<Head> {
        match self.widget(bus / HEADS) {
            Some(w) if bus < self.buses() => Some(Head::new(w, bus % HEADS)),
            _ => None,
        }
    }

    /// The bus number of `head`, if it is one of this board's.
    pub const fn bus_of(self, head: Head) -> Option<u8> {
        let mut index = 0;
        while index < self.count {
            if self.widgets[index as usize] == head.widget && head.head < HEADS {
                return Some(index * HEADS + head.head);
            }
            index += 1;
        }
        None
    }

    /// The Bedrock level of pin `pin` of bus `bus`'s head: 16 + pin on the first head, 8 more on each later one.
    pub const fn level(self, bus: u8, pin: u8) -> Option<u8> {
        if bus < self.buses() && pin < PINS { Some(irq::level(bus, pin)) } else { None }
    }
}
