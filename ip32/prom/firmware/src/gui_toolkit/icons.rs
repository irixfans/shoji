//! Button pictures: layered 1-bit icons held in the user's image. An icon is named by its stock
//! address and read through `crate::assets`.

use super::device::Pen;
use super::text::plain_blit;
use crate::assets;

/// The icon of each menu item, in menu order (Start System, Install, Diagnostics, Recover,
/// Command Monitor, Keyboard).
use super::regs::MENU_ICONS;

/// Icon object words: width, height, x and y offsets, the first layer.
const ICON_X_OFFSET: u32 = 8;
const ICON_Y_OFFSET: u32 = 0xc;
const ICON_LAYERS: u32 = 0x10;
/// Layer words: colour, x, y, width, height, bitmap; six words each, ended by a layer without a bitmap.
const LAYER_SIZE: u32 = 24;

/// The picture of menu item `item` (an icon's stock address), or 0 for an item past the six.
pub fn button_image(item: u32) -> u32 {
    MENU_ICONS.get(item as usize).copied().unwrap_or(0)
}

/// Width and height of an icon.
pub fn icon_size(icon: u32) -> (i32, i32) {
    (assets::word(icon) as i32, assets::word(icon + 4) as i32)
}

/// Paint an icon with its lower left corner at `(x, y)`: each layer in its colour, in order.
pub fn draw_icon(p: &mut impl Pen, icon: u32, x: i32, y: i32) {
    let x_offset = assets::word(icon + ICON_X_OFFSET) as i32;
    let y_offset = assets::word(icon + ICON_Y_OFFSET) as i32;
    let mut layer = assets::word(icon + ICON_LAYERS);
    if assets::word(layer + 20) == 0 {
        return;
    }
    loop {
        let layer_x = assets::word(layer + 4) as i32;
        let layer_y = assets::word(layer + 8) as i32;
        p.move_to(layer_x + x + x_offset, layer_y + y + y_offset);
        p.colour(assets::word(layer));
        plain_blit(p, assets::at(assets::word(layer + 20)) as usize, assets::word(layer + 12) as i32, assets::word(layer + 16) as i32);
        if assets::word(layer + LAYER_SIZE + 20) == 0 {
            break;
        }
        layer += LAYER_SIZE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_toolkit::device::Recorder;

    #[test]
    fn menu_pictures_are_the_six_icons() {
        assert_eq!(button_image(0), 0x8105_7498);
        assert_eq!(button_image(5), 0x8105_8630);
        assert_eq!(button_image(6), 0);
    }

    #[test]
    fn an_icon_paints_its_layers_in_order() {
        if !assets::PRESENT {
            return;
        }
        let mut r = Recorder::default();
        draw_icon(&mut r, 0x8105_7498, 150, 129);
        assert_eq!(r.0.len() % 3, 0);
        assert!(r.0[0].starts_with("m "));
        assert!(r.0[1].starts_with("c "));
        assert!(r.0[2].starts_with("b "));
    }
}
