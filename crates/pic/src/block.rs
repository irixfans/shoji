//! The PIC boards' platform block, the words the firmware stage puts on the ARC system node for the HAL. Version 5 names one PIC and
//! version 6 adds a second (a Tezro's two- and four-processor board, widget 11), version 7 a PCI-to-PCI bridge on head 0 (a
//! Tezro's PCI2050) and version 8 the functions of multi-function devices that answered. Both sides use this one encoder and decoder.
use crate::behind::Behind;
use crate::{PINS, SLOTS};

/// The board kind word of every PIC board.
pub const KIND: u32 = 6;
/// Version, kind, PIC widget, Bedrock widget, nasid, CPU slice count, IOC4 pin, IOC4 device, then the occupied-device masks of head 0 and 1.
pub const VERSION: u32 = 5;
pub const WORDS: usize = 10;
/// Version 5's words, then the second PIC's widget (0: none) and the occupied-device masks of its two heads.
pub const VERSION_2: u32 = 6;
pub const WORDS_2: usize = 13;
/// Version 6's words, then the bridge's device on head 0, the bus behind it and the mask of secondary devices that answered.
pub const VERSION_3: u32 = 7;
pub const WORDS_3: usize = 16;
/// Version 7's words (the three bridge words all zero for no bridge), then one word per head, heads 0 to 3: byte n holds the
/// functions 1 to 7 that answered on device n + 1 (bit f for function f). The HAL never reads a function the stage did not
/// record: an absent one takes a bus error.
pub const VERSION_4: u32 = 8;
pub const WORDS_4: usize = 20;

/// Devices 1 to 4 answer; bit 0 is the PIC itself.
const MASK: u32 = 0x1e;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Second {
    pub widget: u8,
    pub present: [u8; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub widget: u8,
    pub bedrock_widget: u8,
    pub nasid: u8,
    pub cpu_slices: u8,
    pub ioc4_pin: u8,
    pub ioc4_device: u8,
    pub present: [u8; 2],
    pub second: Option<Second>,
    pub behind: Option<Behind>,
    pub functions: [u32; 4],
}

impl Block {
    /// The block's words and how many are used: version 5 without a second PIC, version 6 with one, version 7 with a bridge.
    pub fn words(&self) -> ([u32; WORDS_4], usize) {
        let mut w = [0u32; WORDS_4];
        let first = [
            match (self.functions != [0; 4], self.behind, self.second) {
                (true, _, _) => VERSION_4,
                (false, Some(_), _) => VERSION_3,
                (false, None, Some(_)) => VERSION_2,
                (false, None, None) => VERSION,
            },
            KIND,
            self.widget as u32,
            self.bedrock_widget as u32,
            self.nasid as u32,
            self.cpu_slices as u32,
            self.ioc4_pin as u32,
            self.ioc4_device as u32,
            self.present[0] as u32,
            self.present[1] as u32,
        ];
        w[..WORDS].copy_from_slice(&first);
        let (second, tail) = match self.second {
            Some(s) => ([s.widget as u32, s.present[0] as u32, s.present[1] as u32], WORDS_2),
            None => ([0; 3], WORDS),
        };
        w[WORDS..WORDS_2].copy_from_slice(&second);
        if self.functions != [0; 4] {
            if let Some(x) = self.behind {
                w[WORDS_2..WORDS_3].copy_from_slice(&[x.bridge as u32, x.bus as u32, x.present as u32]);
            }
            w[WORDS_3..].copy_from_slice(&self.functions);
            return (w, WORDS_4);
        }
        let Some(x) = self.behind else { return (w, tail) };
        w[WORDS_2..WORDS_3].copy_from_slice(&[x.bridge as u32, x.bus as u32, x.present as u32]);
        (w, WORDS_3)
    }

    /// `None` for a short block, another version or kind, or a value out of range, so a bad block is not half used.
    pub fn decode(w: &[u32]) -> Option<Block> {
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        let mask = |v: u32| small(v, MASK).filter(|v| v & 1 == 0);
        let second = match w.first()? {
            &VERSION if w.len() >= WORDS => None,
            &VERSION_2 if w.len() >= WORDS_2 => Some(w),
            &VERSION_3 if w.len() >= WORDS_3 => Some(w),
            &VERSION_4 if w.len() >= WORDS_4 => Some(w),
            _ => return None,
        };
        let behind = match w[0] {
            VERSION_3 => Some(Behind::new(small(w[13], 15)?, small(w[14], 255)?, u16::try_from(w[15]).ok()?)?),
            VERSION_4 if w[13..16] != [0; 3] => Some(Behind::new(small(w[13], 15)?, small(w[14], 255)?, u16::try_from(w[15]).ok()?)?),
            _ => None,
        };
        if w[1] != KIND {
            return None;
        }
        let widget = small(w[2], 15).filter(|&v| v != 0 && v != w[3] as u8)?;
        let bedrock_widget = small(w[3], 15)?;
        let second = match second {
            None => None,
            Some(w) => match small(w[10], 15)? {
                0 => (w[11] == 0 && w[12] == 0).then_some(None)?,
                v if v == widget || v == bedrock_widget => return None,
                v => Some(Second { widget: v, present: [mask(w[11])?, mask(w[12])?] }),
            },
        };
        let present = [mask(w[8])?, mask(w[9])?];
        let functions = match w[0] {
            VERSION_4 => {
                let f = [w[16], w[17], w[18], w[19]];
                let heads = [Some(present[0]), Some(present[1]), second.map(|s| s.present[0]), second.map(|s| s.present[1])];
                // each device's byte: function 0 is `present`'s, and a device that did not answer has no functions
                let ok = |head: usize, byte_no: u32| {
                    let byte = f[head] >> (8 * byte_no) & 0xff;
                    byte == 0 || (byte & 1 == 0 && heads[head].is_some_and(|p| p >> (byte_no + 1) & 1 != 0))
                };
                (0..4).all(|h| (0..4).all(|n| ok(h, n))).then_some(f)?
            }
            _ => [0; 4],
        };
        Some(Block {
            widget,
            bedrock_widget,
            nasid: small(w[4], 127)?,
            cpu_slices: small(w[5], 2).filter(|&v| v != 0)?,
            ioc4_pin: small(w[6], PINS as u32 - 1)?,
            ioc4_device: small(w[7], SLOTS as u32).filter(|&v| v != 0)?,
            present,
            second,
            behind,
            functions,
        })
    }
}
