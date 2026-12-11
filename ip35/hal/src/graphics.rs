//! The VPro board the stage's display node names: which nodes the HAL accepts and where its wired pair puts the board's window.
use crate::platform::Platform;
use bridge::pci::{Big, PCI_BUS, SPACE_IO, SPACE_MEMORY};
use odsy::display::Config;

/// The node, unless its widget is one the platform already uses for a bridge, the second PIC or the Bedrock: wiring that
/// widget's window as a display would take it from the PCI heads.
pub fn accept(p: &Platform, c: Config) -> Option<Config> {
    let w = c.widget;
    let taken = [p.bridge_widget, p.io_widget, p.bedrock_widget, p.second_widget];
    (!taken.iter().any(|&t| t != 0 && u32::from(t) == w)).then_some(c)
}

/// The four 16 MiB pages of the HAL's wired range: the PCI heads' pair, then the display's and the page of a big BAR (see `pic::big`).
pub fn pages(p: &Platform, small: u64, vpro: Option<&Config>, big: Option<u64>) -> [Option<u64>; 4] {
    let heads = if p.board.is_pic() {
        bridge::pci::wired_pages(&p.pics())
    } else {
        [Some(small), Some(small + mips_cpu::wired::PAGE as u64)]
    };
    [heads[0], heads[1], vpro.map(|v| u64::from(v.base)), big]
}

/// A PCI memory address inside the big BAR's range as a pointer into the HAL's wired page for it (`g.va`), address space 1; `None` for any
/// other address, interface or space.
pub fn translate_big(g: &Big, interface: u32, addr: u64, space: u32) -> Option<(u64, u32)> {
    if interface != PCI_BUS || space == SPACE_IO || !(g.pci as u64..g.pci as u64 + g.size as u64).contains(&addr) {
        return None;
    }
    mips_cpu::wired::pointer(g.va, 0, g.io_page, g.io_page + (addr - g.pci as u64)).map(|p| (p as u64, SPACE_IO))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::Lane;

    const TEZRO: [u32; 13] = [6, 6, 15, 10, 0, 2, 0, 1, 0x1a, 0, 11, 0x06, 0x02];
    const ONYX350: [u32; 10] = [5, 6, 15, 11, 0, 1, 0, 1, 0x0c, 0x06];

    #[test]
    fn a_big_bar_is_a_pointer_into_its_own_wired_page_and_nothing_else_is() {
        let g = Big { slot: 3, va: 0xc600_0000, pci: 0x3000_0000, size: 4 << 20, window: 0, io_page: 0x3000_0000 };
        assert_eq!(translate_big(&g, 5, 0x3000_0040, SPACE_MEMORY), Some((0xc600_0040, SPACE_IO)));
        assert_eq!(translate_big(&g, 5, 0x303f_ffff, SPACE_MEMORY), Some((0xc63f_ffff, SPACE_IO)));
        assert_eq!(translate_big(&g, 5, 0x3040_0000, SPACE_MEMORY), None, "past the BAR");
        assert_eq!(translate_big(&g, 5, 0x3000_0040, SPACE_IO), None, "a port");
        assert_eq!(translate_big(&g, 1, 0x3000_0040, SPACE_MEMORY), None, "not a PCI bus");
    }

    #[test]
    fn a_tezros_vpro_on_widget_12_is_wired_after_both_pics() {
        let p = Platform::parse(&TEZRO).unwrap();
        let v = accept(&p, Config::on_node(12, Lane::Through)).unwrap();
        assert_eq!(v.base, 0x0c00_0000);
        assert_eq!(pages(&p, 0, Some(&v), None), [Some(0x0f00_0000), Some(0x0b00_0000), Some(0x0c00_0000), None]);
    }

    #[test]
    fn an_onyx_350s_single_pic_leaves_the_odd_page_empty() {
        let p = Platform::parse(&ONYX350).unwrap();
        let w = pages(&p, 0, Some(&Config::on_node(12, Lane::Reversed)), None);
        assert_eq!(w, [Some(0x0f00_0000), None, Some(0x0c00_0000), None]);
        assert!(accept(&p, Config::on_node(12, Lane::Reversed)).is_some());
    }

    #[test]
    fn a_node_on_a_widget_the_platform_uses_is_refused() {
        let tezro = Platform::parse(&TEZRO).unwrap();
        for w in [15, 11, 10] {
            assert_eq!(accept(&tezro, Config::on_node(w, Lane::Through)), None, "widget {w}");
        }
        let onyx = Platform::parse(&ONYX350).unwrap();
        assert_eq!(accept(&onyx, Config::on_node(11, Lane::Through)), None, "the Bedrock's own widget");
        assert!(accept(&onyx, Config::on_node(10, Lane::Through)).is_some(), "a free port");
        let fuel = Platform { board: crate::platform::Board::Fuel, ..Platform::ORIGIN300 };
        assert_eq!(accept(&fuel, Config::on_node(14, Lane::Through)), None, "a bridge head");
        assert!(accept(&fuel, Config::on_node(13, Lane::Through)).is_some());
    }

    #[test]
    fn an_xbridge_boards_pair_is_its_two_heads_small_windows() {
        let w = pages(&Platform::ORIGIN300, 0x0e00_0000, Some(&Config::on_node(13, Lane::Through)), None);
        assert_eq!(w, [Some(0x0e00_0000), Some(0x0f00_0000), Some(0x0d00_0000), None]);
        assert_eq!(pages(&Platform::ORIGIN300, 0x0e00_0000, None, None)[2], None);
    }

    #[test]
    fn a_big_bar_takes_the_fourth_page_whether_or_not_there_is_a_display() {
        let p = Platform::parse(&TEZRO).unwrap();
        assert_eq!(pages(&p, 0, None, Some(0x2000_0000))[3], Some(0x2000_0000));
        assert_eq!(pages(&p, 0, None, Some(0x2000_0000))[2], None);
        let v = accept(&p, Config::on_node(12, Lane::Through)).unwrap();
        assert_eq!(pages(&p, 0, Some(&v), Some(0x7000_0000))[2..], [Some(0x0c00_0000), Some(0x7000_0000)]);
    }
}
