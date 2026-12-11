use std::vec::Vec;

use super::*;

const MIB: u32 = 1 << 20;

/// QEMU's DISPI registers as `vbe_fixup_regs` treats them (hw/display/vga.c of sgi-origami e0d843e71cdb): clamping on
/// enable and on each write while enabled, and the maxima while GETCAPS is set.
struct Card {
    memory: u32,
    regs: [u16; 11],
    qext: bool,
    ar: Vec<u8>,
    dac: Vec<(u32, u8)>,
    /// Every store, as (offset, value).
    log: Vec<(u32, u32)>,
}

impl Card {
    fn new(memory: u32) -> Card {
        let mut c = Card { memory, regs: [0; 11], qext: true, ar: Vec::new(), dac: Vec::new(), log: Vec::new() };
        c.regs[dispi::ID as usize] = dispi::ID5;
        c
    }

    fn enabled(&self) -> bool {
        self.regs[dispi::ENABLE as usize] & dispi::ENABLED != 0
    }

    fn fixup(&mut self) {
        if !self.enabled() {
            return;
        }
        let r = &mut self.regs;
        let bits = match r[dispi::BPP as usize] {
            b @ (4 | 8 | 16 | 24 | 32) => u32::from(b),
            15 => 16,
            _ => {
                r[dispi::BPP as usize] = 8;
                8
            }
        };
        r[dispi::XRES as usize] &= !7;
        r[dispi::XRES as usize] = r[dispi::XRES as usize].clamp(8, 16000);
        r[dispi::VIRT_WIDTH as usize] = (r[dispi::VIRT_WIDTH as usize] & !7).clamp(r[dispi::XRES as usize], 16000);
        let line = u32::from(r[dispi::VIRT_WIDTH as usize]) * bits / 8;
        let maxy = self.memory / line;
        r[dispi::YRES as usize] = r[dispi::YRES as usize].clamp(1, 12000).min(maxy as u16);
    }

    fn reg(&mut self, n: u32) -> u16 {
        if n == dispi::VIDEO_MEMORY_64K {
            return (self.memory >> 16) as u16;
        }
        if self.regs[dispi::ENABLE as usize] & dispi::GETCAPS != 0 {
            match n {
                dispi::XRES => return 16000,
                dispi::YRES => return 12000,
                dispi::BPP => return 32,
                _ => {}
            }
        }
        self.regs[n as usize]
    }
}

impl Bus for Card {
    fn read8(&mut self, _: u32) -> u8 {
        0
    }
    fn write8(&mut self, off: u32, v: u8) {
        self.log.push((off, v.into()));
        match off {
            bar2::VGA_AR => self.ar.push(v),
            bar2::DAC_WRITE_INDEX | bar2::DAC_DATA => self.dac.push((off, v)),
            _ => {}
        }
    }
    fn read16(&mut self, off: u32) -> u16 {
        assert!(off >= bar2::DISPI && off % 2 == 0, "{off:#x}");
        self.reg((off - bar2::DISPI) / 2)
    }
    fn write16(&mut self, off: u32, v: u16) {
        self.log.push((off, v.into()));
        let n = (off - bar2::DISPI) / 2;
        match n {
            dispi::ID => self.regs[0] = v,
            dispi::ENABLE => {
                if v & dispi::ENABLED != 0 && !self.enabled() {
                    self.regs[dispi::VIRT_WIDTH as usize] = 0;
                    self.regs[dispi::ENABLE as usize] |= dispi::ENABLED;
                    self.fixup();
                }
                self.regs[dispi::ENABLE as usize] = v;
            }
            dispi::XRES | dispi::YRES | dispi::BPP | dispi::VIRT_WIDTH => {
                self.regs[n as usize] = v;
                self.fixup();
            }
            _ => panic!("write to DISPI register {n}"),
        }
    }
    fn read32(&mut self, off: u32) -> u32 {
        assert_eq!(off, bar2::QEXT_SIZE);
        if self.qext { QEXT_SIZE } else { 0 }
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.log.push((off, v));
    }
}

fn caps(memory: u32) -> Caps {
    Caps { id: dispi::ID5, memory, max_width: 16000, max_height: 12000, max_bpp: 32 }
}

#[test]
fn probe_reads_the_memory_and_the_maxima_and_leaves_the_card_disabled() {
    let mut c = Card::new(16 * MIB);
    assert_eq!(probe(&mut c), Ok(caps(16 * MIB)));
    assert_eq!(c.regs[dispi::ENABLE as usize], 0);
}

#[test]
fn probe_refuses_a_card_whose_id_is_not_a_dispi_version() {
    let mut c = Card::new(16 * MIB);
    c.regs[dispi::ID as usize] = 0x1234;
    assert_eq!(probe(&mut c), Err(Error::NotDispi));
    assert!(c.log.is_empty(), "nothing is written to a card that is not ours");
}

#[test]
fn the_default_mode_is_first_and_is_what_the_answer_files_ask_for() {
    let t = Table::new(&caps(16 * MIB), 16 * MIB);
    assert_eq!(t.get(0), Some(Mode { width: 800, height: 600, depth: Depth::Bits16 }));
    assert_eq!((DEFAULT_MODE.stride(), DEFAULT_MODE.bytes()), (1600, 960_000));
    assert_eq!(t.iter().filter(|&m| m == DEFAULT_MODE).count(), 1);
}

#[test]
fn a_16_mib_card_offers_every_resolution_at_every_depth_that_fits() {
    let t = Table::new(&caps(16 * MIB), 16 * MIB);
    let want = RESOLUTIONS.iter().flat_map(|&(w, h)| Depth::ALL.iter().map(move |&d| Mode { width: w, height: h, depth: d })).filter(|m| m.bytes() <= 16 * MIB).count();
    assert_eq!(t.len(), want);
    // 2560 x 1600 at 32 bits is 16 384 000 bytes, which fits; nothing needs more
    assert!(t.iter().any(|m| m == Mode { width: 2560, height: 1600, depth: Depth::Bits32 }));
    assert_eq!(t.len(), RESOLUTIONS.len() * Depth::ALL.len());
}

#[test]
fn every_mode_fits_the_memory_and_the_window_and_is_offered_once() {
    for (memory, window) in [(16 * MIB, 16 * MIB), (16 * MIB, MIB), (4 * MIB, 16 * MIB), (MIB, MIB)] {
        let t = Table::new(&caps(memory), window);
        let modes: Vec<Mode> = t.iter().collect();
        for (i, m) in modes.iter().enumerate() {
            assert!(m.bytes() <= memory.min(window), "{m:?} in {memory} and {window}");
            assert_eq!(m.width % 8, 0);
            assert_eq!(modes.iter().position(|x| x == m), Some(i));
            assert_eq!(t.get(i), Some(*m));
        }
        assert_eq!(t.get(modes.len()), None);
    }
}

#[test]
fn a_one_megabyte_window_offers_the_modes_that_fit_it() {
    let t = Table::new(&caps(16 * MIB), MIB);
    let modes: Vec<Mode> = t.iter().collect();
    assert_eq!(modes[0], DEFAULT_MODE, "800 x 600 at 16 bits is 960 000 bytes");
    assert!(modes.contains(&Mode { width: 1024, height: 768, depth: Depth::Bits8 }));
    assert!(!modes.contains(&Mode { width: 1024, height: 768, depth: Depth::Bits16 }));
    assert!(!modes.contains(&Mode { width: 640, height: 480, depth: Depth::Bits32 }));
}

#[test]
fn a_window_too_small_for_the_default_offers_the_rest_in_order() {
    let t = Table::new(&caps(16 * MIB), 600_000);
    assert_eq!(t.get(0), Some(Mode { width: 640, height: 480, depth: Depth::Bits8 }));
    assert!(t.iter().all(|m| m != DEFAULT_MODE));
    assert_eq!(FB_MIN, 307_200);
    assert!(Table::new(&caps(16 * MIB), FB_MIN - 1).is_empty());
}

#[test]
fn the_maxima_the_card_reports_limit_the_table() {
    let small = Caps { max_width: 1024, max_height: 768, max_bpp: 16, ..caps(16 * MIB) };
    let t = Table::new(&small, 16 * MIB);
    assert!(t.iter().all(|m| m.width <= 1024 && m.height <= 768 && m.depth.bits() <= 16));
    assert!(t.iter().any(|m| m == Mode { width: 1024, height: 768, depth: Depth::Bits16 }));
}

#[test]
fn colour_fields_follow_the_pixel_layout_qemu_draws() {
    assert_eq!(Depth::Bits16.fields(), Fields { red: 0xf800, green: 0x07e0, blue: 0x001f, bits: [5, 6, 5] });
    assert_eq!(Depth::Bits24.fields(), Depth::Bits32.fields());
    assert_eq!(Depth::Bits32.fields().red, 0x00ff_0000);
    assert_eq!(Depth::Bits8.fields().red, 0, "a palette mode has no masks");
}

#[test]
fn a_mode_is_programmed_while_disabled_then_enabled_last_with_the_frame_buffer_on() {
    let mut c = Card::new(16 * MIB);
    set_mode(&mut c, DEFAULT_MODE, false).unwrap();
    let at = |reg: u32| bar2::DISPI + 2 * reg;
    let order: Vec<(u32, u32)> = c.log.clone();
    assert_eq!(order, [
        (at(dispi::ENABLE), 0),
        (bar2::QEXT_BYTE_ORDER, QEXT_LITTLE_ENDIAN),
        (at(dispi::XRES), 800),
        (at(dispi::YRES), 600),
        (at(dispi::BPP), 16),
        (at(dispi::ENABLE), u32::from(dispi::ENABLED | dispi::LFB)),
        (bar2::VGA_AR, u32::from(AR_VIDEO_ON)),
    ]);
}

#[test]
fn the_pixels_are_declared_little_endian_only_when_the_card_has_the_register() {
    let mut c = Card::new(16 * MIB);
    c.qext = false;
    set_mode(&mut c, DEFAULT_MODE, false).unwrap();
    assert!(c.log.iter().all(|&(off, _)| off != bar2::QEXT_BYTE_ORDER));
}

#[test]
fn an_eight_bit_mode_asks_for_the_eight_bit_dac_and_other_modes_do_not() {
    let mut c = Card::new(16 * MIB);
    set_mode(&mut c, Mode { width: 1024, height: 768, depth: Depth::Bits8 }, false).unwrap();
    assert_eq!(c.regs[dispi::ENABLE as usize], dispi::ENABLED | dispi::LFB | dispi::DAC_8BIT);
    set_mode(&mut c, Mode { width: 1024, height: 768, depth: Depth::Bits24 }, false).unwrap();
    assert_eq!(c.regs[dispi::ENABLE as usize], dispi::ENABLED | dispi::LFB);
}

#[test]
fn keeping_the_contents_sets_the_no_clear_bit() {
    let mut c = Card::new(16 * MIB);
    set_mode(&mut c, DEFAULT_MODE, true).unwrap();
    assert_eq!(c.regs[dispi::ENABLE as usize], dispi::ENABLED | dispi::LFB | dispi::NOCLEARMEM);
}

#[test]
fn a_second_mode_set_starts_from_a_disabled_card_so_the_stride_is_the_new_width() {
    let mut c = Card::new(16 * MIB);
    set_mode(&mut c, Mode { width: 1920, height: 1080, depth: Depth::Bits32 }, false).unwrap();
    set_mode(&mut c, DEFAULT_MODE, false).unwrap();
    assert_eq!((c.regs[dispi::VIRT_WIDTH as usize], c.regs[dispi::XRES as usize], c.regs[dispi::YRES as usize]), (800, 800, 600));
}

#[test]
fn every_offered_mode_is_taken_by_the_card_as_asked() {
    let mut c = Card::new(16 * MIB);
    let t = Table::new(&probe(&mut c).unwrap(), 16 * MIB);
    for m in t.iter() {
        assert_eq!(set_mode(&mut c, m, false), Ok(()), "{m:?}");
    }
}

#[test]
fn a_mode_the_card_clamps_is_refused_and_leaves_the_card_disabled() {
    // the table was built for a larger card than this one
    let mut c = Card::new(MIB);
    let r = set_mode(&mut c, Mode { width: 1280, height: 1024, depth: Depth::Bits32 }, false);
    assert_eq!(r, Err(Error::Rejected));
    assert_eq!(c.regs[dispi::ENABLE as usize], 0);
    assert!(c.ar.is_empty(), "no video-on for a mode that was not taken");
}

#[test]
fn reset_disables_the_card() {
    let mut c = Card::new(16 * MIB);
    set_mode(&mut c, DEFAULT_MODE, false).unwrap();
    reset(&mut c);
    assert!(!c.enabled());
}

#[test]
fn a_palette_load_writes_the_first_index_then_red_green_blue_for_each_entry() {
    let mut c = Card::new(16 * MIB);
    load_palette(&mut c, 3, [[1, 2, 3], [250, 251, 252]].into_iter());
    assert_eq!(c.dac, [
        (bar2::DAC_WRITE_INDEX, 3),
        (bar2::DAC_DATA, 1), (bar2::DAC_DATA, 2), (bar2::DAC_DATA, 3),
        (bar2::DAC_DATA, 250), (bar2::DAC_DATA, 251), (bar2::DAC_DATA, 252),
    ]);
}
