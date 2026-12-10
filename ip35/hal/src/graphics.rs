//! The VPro board the stage's display node names: which nodes the HAL accepts and where its wired pair puts the board's window.
use crate::platform::Platform;
use odsy::display::Config;

/// The node, unless its widget is one the platform already uses for a bridge, the second PIC or the Bedrock: wiring that
/// widget's window as a display would take it from the PCI heads.
pub fn accept(p: &Platform, c: Config) -> Option<Config> {
    let w = c.widget;
    let taken = [p.bridge_widget, p.io_widget, p.bedrock_widget, p.second_widget];
    (!taken.iter().any(|&t| t != 0 && u32::from(t) == w)).then_some(c)
}

/// The four 16 MiB pages of the HAL's wired range: the PCI heads' pair, then the display's.
pub fn pages(p: &Platform, small: u64, vpro: Option<&Config>) -> [Option<u64>; 4] {
    let heads = if p.board.is_pic() {
        bridge::pci::wired_pages(&p.pics())
    } else {
        [Some(small), Some(small + mips_cpu::wired::PAGE as u64)]
    };
    [heads[0], heads[1], vpro.map(|v| u64::from(v.base)), None]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::Lane;

    const TEZRO: [u32; 13] = [6, 6, 15, 10, 0, 2, 0, 1, 0x1a, 0, 11, 0x06, 0x02];
    const ONYX350: [u32; 10] = [5, 6, 15, 11, 0, 1, 0, 1, 0x0c, 0x06];

    #[test]
    fn a_tezros_vpro_on_widget_12_is_wired_after_both_pics() {
        let p = Platform::parse(&TEZRO).unwrap();
        let v = accept(&p, Config::on_node(12, Lane::Through)).unwrap();
        assert_eq!(v.base, 0x0c00_0000);
        assert_eq!(pages(&p, 0, Some(&v)), [Some(0x0f00_0000), Some(0x0b00_0000), Some(0x0c00_0000), None]);
    }

    #[test]
    fn an_onyx_350s_single_pic_leaves_the_odd_page_empty() {
        let p = Platform::parse(&ONYX350).unwrap();
        let w = pages(&p, 0, Some(&Config::on_node(12, Lane::Reversed)));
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
        let w = pages(&Platform::ORIGIN300, 0x0e00_0000, Some(&Config::on_node(13, Lane::Through)));
        assert_eq!(w, [Some(0x0e00_0000), Some(0x0f00_0000), Some(0x0d00_0000), None]);
        assert_eq!(pages(&Platform::ORIGIN300, 0x0e00_0000, None)[2], None);
    }
}
