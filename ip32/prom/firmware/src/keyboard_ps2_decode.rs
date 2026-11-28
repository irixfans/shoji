//! Translation of PS/2 scancode set 3 to characters: the key tables' flags and strings, the
//! modifier and lock state, and the layout the keybd variable picks.

use crate::keyboard_ps2_layouts::{DEFAULT_MAP, KEYS, Key, LAYOUTS, SPECIAL_KEYS};

/// A scancode of this value announces that the next one is a key release.
pub const BREAK_PREFIX: u32 = 0xf0;
/// Scancodes at or above this are not keys.
const SCANCODE_LIMIT: u32 = 0x8e;
/// Slots the scancode map has: two layouts name scancodes just past the 142 keys.
pub const MAP_SLOTS: usize = 149;
/// The longest string a key types, with its NUL.
pub const OUT_LEN: usize = 16;

// `Key::flags`.
const KEY_KEYPAD: u16 = 0x01;
const KEY_LETTER: u16 = 0x02;
const KEY_MODIFIER: u16 = 0x04;
const KEY_LOCK: u16 = 0x08;
/// With caps lock the plain (or shifted) character is typed 0x20 lower, as its capital.
const KEY_CAPS_PLAIN: u16 = 0x10;
const KEY_CAPS_SHIFTED: u16 = 0x20;

// Bits of the modifier word.
const MOD_NUM_LOCK: u32 = 0x01;
const MOD_CAPS_LOCK: u32 = 0x02;
const MOD_ALT: u32 = 0x18;
const MOD_SHIFT: u32 = 0x60;
const MOD_CTRL: u32 = 0x180;

// Offsets of a key's four strings in `Key::text`.
const TEXT_PLAIN: usize = 0;
const TEXT_SHIFTED: usize = 2;
const TEXT_CTRL: usize = 4;
const TEXT_ALT: usize = 6;
/// A plain string starting with this names `SPECIAL_KEYS[text[1]]`.
const TEXT_SPECIAL: u8 = 0xff;

/// The keyboard's translation state: the last scancode, the modifier word and the LED bits.
pub struct Decoder {
    pub prev: u32,
    pub mods: u32,
    pub leds: u32,
}

/// What one scancode did: how many characters it typed (in the buffer) and, for a lock key, the
/// LED bits to send to the keyboard.
pub struct Decoded {
    pub len: usize,
    pub leds: Option<u32>,
}

/// The string at `offset` in the key's text, up to its NUL.
fn string_at(key: &Key, offset: usize) -> &[u8] {
    let t = &key.text[offset..];
    &t[..t.iter().position(|&c| c == 0).unwrap_or(t.len())]
}

/// `byte` less 0x20 as a one-character string (none for 0), kept in `scratch`.
fn recased(scratch: &mut [u8; 2], byte: u8) -> &[u8] {
    *scratch = [byte.wrapping_sub(0x20), 0];
    &scratch[..usize::from(scratch[0] != 0)]
}

impl Decoder {
    pub const fn new() -> Self {
        Self { prev: 0, mods: 0, leds: 0 }
    }

    /// The string `key` types under the current modifiers.
    fn typed<'a>(&self, key: &'a Key, scratch: &'a mut [u8; 2]) -> &'a [u8] {
        let m = self.mods;
        if m & MOD_ALT != 0 {
            return string_at(key, TEXT_ALT);
        }
        if m & MOD_CTRL != 0 {
            return string_at(key, TEXT_CTRL);
        }
        let plain = if key.text[0] == TEXT_SPECIAL {
            SPECIAL_KEYS.get(usize::from(key.text[1])).map_or(&[][..], |s| &s[..s.len() - 1])
        } else {
            string_at(key, TEXT_PLAIN)
        };
        let shift = m & MOD_SHIFT != 0;
        let shifted = string_at(key, TEXT_SHIFTED);
        if key.flags & KEY_KEYPAD != 0 {
            if shift != (m & MOD_NUM_LOCK != 0) { shifted } else { plain }
        } else if m & MOD_CAPS_LOCK == 0 {
            if shift { shifted } else { plain }
        } else if key.flags & KEY_LETTER != 0 {
            shifted
        } else if !shift {
            if key.flags & KEY_CAPS_PLAIN != 0 { recased(scratch, key.text[TEXT_PLAIN]) } else { plain }
        } else if key.flags & KEY_CAPS_SHIFTED == 0 {
            shifted
        } else {
            recased(scratch, key.text[TEXT_SHIFTED])
        }
    }

    /// Take one scancode: track the modifiers and locks, and on a press type the key's string into
    /// `out`, NUL-ended.
    pub fn decode(&mut self, map: &[i16], keys: &[Key], code: u32, out: &mut [u8; OUT_LEN]) -> Decoded {
        let mut result = Decoded { len: 0, leds: None };
        if code == BREAK_PREFIX {
            self.prev = code;
            return result;
        }
        if code as i32 >= SCANCODE_LIMIT as i32 {
            return result;
        }
        let key = &keys[map[(code & 0xff) as usize] as usize];
        let released = self.prev == BREAK_PREFIX;
        if key.flags & KEY_LOCK != 0 {
            if !released {
                self.leds ^= u32::from(key.text[2]);
                self.mods ^= u32::from(key.text[0]);
                result.leds = Some(self.leds);
            }
        } else if key.flags & KEY_MODIFIER != 0 {
            if released {
                self.mods &= !u32::from(key.text[0]);
            } else {
                self.mods |= u32::from(key.text[0]);
            }
        } else if !released {
            let mut scratch = [0u8; 2];
            let text = self.typed(key, &mut scratch);
            out[..text.len()].copy_from_slice(text);
            out[text.len()] = 0;
            result.len = text.len();
        }
        self.prev = code;
        result
    }
}

/// Start the scancode map from the default and, when `layout` names one, lay that layout's keys over
/// it. An unknown name leaves the default.
pub fn apply_layout(map: &mut [i16; MAP_SLOTS], layout: Option<&[u8]>) {
    map[..DEFAULT_MAP.len()].copy_from_slice(&DEFAULT_MAP);
    let Some(name) = layout else { return };
    let Some(entry) = LAYOUTS.iter().find(|entry| entry.name == name) else { return };
    let Some((first, last)) = entry.range else { return };
    for index in first..=last {
        if let Some(slot) = map.get_mut(KEYS[index as usize].scancode as usize) {
            *slot = index;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What SGI's routines answered under emulation: the layout maps, the keys each modifier state
    /// types, and scripted key sequences with the state after each scancode.
    const STOCK: &str = include_str!("../tests/keyboard_stock.txt");

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn layout_for(name: &str) -> [i16; MAP_SLOTS] {
        let mut map = [0; MAP_SLOTS];
        apply_layout(&mut map, (name != "-").then_some(name.as_bytes()));
        map
    }

    #[test]
    fn layouts_build_the_stock_scancode_maps() {
        let mut seen = 0;
        for line in STOCK.lines().filter_map(|l| l.strip_prefix("layout ")) {
            let (name, values) = line.split_once(": ").unwrap();
            let want: Vec<i16> = values.split(' ').map(|v| v.parse().unwrap()).collect();
            assert_eq!(layout_for(name).to_vec(), want, "layout {name}");
            seen += 1;
        }
        assert_eq!(seen, 21);
    }

    #[test]
    fn keys_type_what_stock_types_in_every_modifier_state() {
        let mut seen = 0;
        for line in STOCK.lines().filter_map(|l| l.strip_prefix("keys ")) {
            let (head, cells) = line.split_once(": ").unwrap_or((line.trim_end_matches(':'), ""));
            let (name, mods) = head.split_once(' ').unwrap();
            let map = layout_for(name);
            let mut got = Vec::new();
            for code in 0..0x90u32 {
                let mut decoder = Decoder { prev: 0, mods: u32::from_str_radix(mods, 16).unwrap(), leds: 0 };
                let mut out = [0; OUT_LEN];
                let n = decoder.decode(&map, &KEYS, code, &mut out).len;
                if n != 0 {
                    got.push(format!("{code:x}={}", hex(&out[..n])));
                }
            }
            assert_eq!(got.join(" "), cells, "{name} modifiers {mods}");
            seen += 1;
        }
        assert_eq!(seen, 24);
    }

    #[test]
    fn scripted_sequences_track_modifiers_locks_and_leds_like_stock() {
        let mut seen = 0;
        for line in STOCK.lines().filter_map(|l| l.strip_prefix("seq ")) {
            let (head, steps) = line.split_once(": ").unwrap();
            let name = head.split(' ').next().unwrap();
            let map = layout_for(name);
            let mut decoder = Decoder::new();
            for step in steps.split(' ') {
                let f: Vec<&str> = step.split(':').collect();
                let code = u32::from_str_radix(f[0], 16).unwrap();
                let mut out = [0; OUT_LEN];
                let done = decoder.decode(&map, &KEYS, code, &mut out);
                let text = if done.len == 0 { "-".into() } else { hex(&out[..done.len]) };
                let led = done.leds.map_or("-".into(), |l| format!("{l:x}"));
                let got = format!("{code:x}:{text}:{:x}:{:x}:{:x}:{led}", decoder.mods, decoder.leds, decoder.prev);
                assert_eq!(got, step, "{head}");
            }
            seen += 1;
        }
        assert_eq!(seen, 18);
    }

    #[test]
    fn unknown_layout_names_and_a_missing_variable_leave_the_default_map() {
        assert_eq!(layout_for("XX"), layout_for("-"));
        assert_eq!(layout_for("US"), layout_for("-"));
        assert_ne!(layout_for("DE"), layout_for("-"));
    }
}
