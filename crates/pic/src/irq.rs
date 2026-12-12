//! Interrupt routing. Pin *n* of a head raises a Bedrock level by an interrupt packet to the
//! node's pending-modify register, sent once when the pin goes active (OpenBSD's `xbridge.c`,
//! IRIX's `pcibr`). Software must re-post a pin still active after its handlers ran.
use crate::{
    force_pin, int_addr, Head, ADDR_MASK, INT_DEST_WIDGET, INT_DEVICE, INT_ENABLE, INT_MODE, INT_STATUS, PINS, PIN_KEEP,
    SLOT_BITS,
};
use mmio::Io;

/// The pin INTx of configuration device `device` (1 to 4) reaches: INTA and INTC the pin
/// `device - 1`, INTB and INTD that xor 4. `intx` is 0 for INTA to 3 for INTD.
pub const fn pin_of(device: u8, intx: u8) -> u8 {
    let slot = device - 1;
    if intx & 1 == 0 { slot } else { slot ^ 4 }
}

/// The Interrupt Line byte of a function of `device` whose Interrupt Pin register says `int_pin` (1 for INTA to 4 for INTD): the bus level
/// the HAL turns back into the pin's vector, which is the pin plus one because level 0 means "no interrupt" to stock miniports. `None` for a
/// function with no pin or a device the PIC does not answer.
pub const fn line_of(device: u8, int_pin: u8) -> Option<u8> {
    if !crate::cfg::answers(device) || int_pin == 0 || int_pin > 4 {
        return None;
    }
    Some(pin_of(device, int_pin - 1) + 1)
}

/// The slot behind a pin, for the interrupt-device word.
pub const fn slot_of_pin(pin: u8) -> u8 {
    pin & 3
}

/// The Bedrock level for a pin of the `ordinal`-th head of the machine (the first PIC's heads are
/// 0 and 1, a Tezro's second PIC's 2 and 3): 16 + 8 per head + pin.
pub const fn level(ordinal: u8, pin: u8) -> u8 {
    bedrock::pi::FIRST_PIN_LEVEL + ordinal * PINS + pin
}

/// The XIO address of the node's pending-modify register as seen by a processor on `interface`.
pub const fn packet_address(nasid: u8, interface: u8) -> u64 {
    bedrock::int_pend_mod_xio(nasid) + interface as u64 * bedrock::pi::PI1_OFFSET
}

/// A pin's destination word with `old`'s bits 63:56 kept (IRIX leaves them alone).
pub const fn pin_word(old: u64, level: u8, addr: u64) -> u64 {
    old & PIN_KEEP | (level as u64) << 48 | addr & ADDR_MASK
}

impl Head {
    /// Routes every pin of the head to its Bedrock level with the packets going to `addr`, the
    /// interrupt-device word naming each pin's slot, and a clear packet on the pin's falling edge
    /// (OpenBSD's mode) so the Bedrock bit drops with the pin. Enables stay as they were.
    pub fn route_pins<B: Io>(self, b: &mut B, bedrock_widget: u8, ordinal: u8, addr: u64) {
        let dest = self.read(b, INT_DEST_WIDGET);
        self.write(b, INT_DEST_WIDGET, dest & !(0xf << 48) | (bedrock_widget as u64 & 0xf) << 48);
        let mut devices = 0u64;
        for pin in 0..PINS {
            let old = self.read(b, int_addr(pin));
            self.write(b, int_addr(pin), pin_word(old, level(ordinal, pin), addr));
            devices |= (slot_of_pin(pin) as u64) << (SLOT_BITS * pin as u32);
        }
        self.write(b, INT_DEVICE, devices);
        self.write(b, INT_MODE, 0xff);
    }

    pub fn set_enable<B: Io>(self, b: &mut B, mask: u64) {
        self.write(b, INT_ENABLE, mask);
    }

    /// The pins currently driven active.
    pub fn status<B: Io>(self, b: &mut B) -> u64 {
        self.read(b, INT_STATUS) & 0xff
    }

    /// End of a dispatch: a pin still active got no new packet, so post one. Returns whether it did.
    pub fn repost<B: Io>(self, b: &mut B, pin: u8) -> bool {
        let active = self.status(b) & 1 << pin != 0;
        if active {
            self.write(b, force_pin(pin), 1);
        }
        active
    }
}
