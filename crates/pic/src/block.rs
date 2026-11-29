//! The PIC boards' platform block, the words the firmware stage puts on the ARC system node for the HAL. Version 5 names one PIC and
//! version 6 adds a second (a Tezro's two- and four-processor board, widget 11). Both sides use this one encoder and decoder.
use crate::{PINS, SLOTS};

/// The board kind word of every PIC board.
pub const KIND: u32 = 6;
/// Version, kind, PIC widget, Bedrock widget, nasid, CPU slice count, IOC4 pin, IOC4 device, then the occupied-device masks of head 0 and 1.
pub const VERSION: u32 = 5;
pub const WORDS: usize = 10;
/// Version 5's words, then the second PIC's widget (0: none) and the occupied-device masks of its two heads.
pub const VERSION_2: u32 = 6;
pub const WORDS_2: usize = 13;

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
}

impl Block {
    /// The block's words and how many are used: version 5 without a second PIC, version 6 with one.
    pub fn words(&self) -> ([u32; WORDS_2], usize) {
        let mut w = [0u32; WORDS_2];
        let first = [
            if self.second.is_some() { VERSION_2 } else { VERSION },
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
        let Some(s) = self.second else { return (w, WORDS) };
        w[WORDS..].copy_from_slice(&[s.widget as u32, s.present[0] as u32, s.present[1] as u32]);
        (w, WORDS_2)
    }

    /// `None` for a short block, another version or kind, or a value out of range, so a bad block is not half used.
    pub fn decode(w: &[u32]) -> Option<Block> {
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        let mask = |v: u32| small(v, MASK).filter(|v| v & 1 == 0);
        let second = match w.first()? {
            &VERSION if w.len() >= WORDS => None,
            &VERSION_2 if w.len() >= WORDS_2 => Some(w),
            _ => return None,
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
        Some(Block {
            widget,
            bedrock_widget,
            nasid: small(w[4], 127)?,
            cpu_slices: small(w[5], 2).filter(|&v| v != 0)?,
            ioc4_pin: small(w[6], PINS as u32 - 1)?,
            ioc4_device: small(w[7], SLOTS as u32).filter(|&v| v != 0)?,
            present: [mask(w[8])?, mask(w[9])?],
            second,
        })
    }
}
