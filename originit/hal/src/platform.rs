//! The platform configuration data (design 6.1): little-endian words on the ARC system node that
//! tell the HAL what the firmware stage found. The layout is a placeholder agreed with the
//! firmware stage; without the block (devarc today) the Origin 200 defaults apply.
use ip27hw::map::bridge;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Origin200,
    Origin2000,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub board: Board,
    pub bridge_widget: u8,
    pub hub_widget: u8,
    pub nasid: u8,
    pub cpu_slices: u8,
    /// Bridge pin of the IOC3 SuperIO interrupt: 3 on an Origin 200, 4 on a BaseIO.
    pub ioc3_pin: u8,
    pub ioc3_device: u8,
}

pub const VERSION: u32 = 1;
pub const WORDS: usize = 8;

impl Platform {
    pub const ORIGIN200: Platform = Platform {
        board: Board::Origin200,
        bridge_widget: bridge::WIDGET,
        hub_widget: 0,
        nasid: 0,
        cpu_slices: 1,
        ioc3_pin: 3,
        ioc3_device: ip27hw::map::ioc3::DEVICE,
    };

    /// Words: version, board kind (1 Origin 200, 2 Origin 2000), Bridge widget, Hub widget, nasid,
    /// CPU slice count, IOC3 pin, IOC3 device. `None` when the block is short, of another version
    /// or names a value out of range, so a bad block is not half used.
    pub fn parse(w: &[u32]) -> Option<Platform> {
        if w.len() < WORDS || w[0] != VERSION {
            return None;
        }
        let board = match w[1] {
            1 => Board::Origin200,
            2 => Board::Origin2000,
            _ => return None,
        };
        let small = |v: u32, max: u32| (v <= max).then_some(v as u8);
        Some(Platform {
            board,
            bridge_widget: small(w[2], 15).filter(|&v| v != 0)?,
            hub_widget: small(w[3], 15)?,
            nasid: small(w[4], 127)?,
            cpu_slices: small(w[5], 2).filter(|&v| v != 0)?,
            ioc3_pin: small(w[6], bridge::PINS as u32 - 1)?,
            ioc3_device: small(w[7], bridge::DEVICES as u32 - 1)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_parses_into_the_platform() {
        let p = Platform::parse(&[1, 2, 8, 0, 0, 2, 4, 2]).unwrap();
        assert_eq!((p.board, p.bridge_widget, p.cpu_slices, p.ioc3_pin), (Board::Origin2000, 8, 2, 4));
        assert_eq!(Platform::parse(&[1, 1, 8, 0, 0, 1, 3, 2]), Some(Platform::ORIGIN200));
    }

    #[test]
    fn a_bad_block_is_refused_whole() {
        assert_eq!(Platform::parse(&[1, 1, 8]), None);
        assert_eq!(Platform::parse(&[2, 1, 8, 0, 0, 1, 3, 2]), None);
        assert_eq!(Platform::parse(&[1, 3, 8, 0, 0, 1, 3, 2]), None);
        assert_eq!(Platform::parse(&[1, 1, 0, 0, 0, 1, 3, 2]), None);
        assert_eq!(Platform::parse(&[1, 1, 8, 0, 0, 3, 3, 2]), None);
        assert_eq!(Platform::parse(&[1, 1, 8, 0, 0, 1, 8, 2]), None);
    }
}
