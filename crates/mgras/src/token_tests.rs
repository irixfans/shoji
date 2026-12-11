//! The command words against what gr4 `gl-commands.md` and `icd-sequences.md` list the client storing, and the framing that walks them.
use crate::token::*;
use std::vec::Vec;

impl Emit for Vec<u32> {
    fn word(&mut self, w: u32) {
        self.push(w);
    }
}

fn words(f: impl FnOnce(&mut Vec<u32>)) -> Vec<u32> {
    let mut v = Vec::new();
    f(&mut v);
    v
}

#[test]
fn headers_match_the_words_the_page_lists() {
    // opcode and payload size give the header the client stores
    assert_eq!(words(|e| viewport(e, [1, 2, 3, 4]))[0], 0x3310);
    assert_eq!(words(|e| matrix_mode(e, MODELVIEW)), [0x2a04, 0x1700]);
    assert_eq!(words(|e| load_matrix(e, &[0.0; 16]))[0], 0x2b40);
    assert_eq!(words(load_identity), [0x2c00]);
    assert_eq!(words(|e| light_position(e, 0, [0.0; 4]))[0], 0x4f14);
    assert_eq!(words(|e| light_color(e, 0, LightColor::Ambient, [0.0; 4]))[0], 0x1214);
    assert_eq!(words(|e| light_color(e, 0, LightColor::Diffuse, [0.0; 4]))[0], 0x1314);
    assert_eq!(words(|e| light_color(e, 0, LightColor::Specular, [0.0; 4]))[0], 0x1414);
    assert_eq!(words(|e| light_attenuation(e, 3, [1.0, 0.0, 0.0])).iter().step_by(3).copied().collect::<Vec<_>>(), [0x5308, 0x5408, 0x5508]);
    assert_eq!(words(|e| light_model_ambient(e, [0.0; 3]))[0], 0x570c);
    assert_eq!(words(|e| material(e, FACE_BOTH, MATERIAL_SHININESS, [10.0, 0.0, 0.0, 0.0]))[..3], [0x1118, 0x408, 0x1601]);
    assert_eq!(words(|e| depth_range(e, 0.0, 1.0))[0], 0x4808);
    assert_eq!(words(|e| clear_color_value(e, [0.0; 4]))[0], 0xba10);
    assert_eq!(words(|e| format_values(e, FORMAT_RGBA8, FORMAT_RGBA8)), [0x9a08, 0x2200, 0x2200]);
    assert_eq!(words(rgba_setup), [0x900]);
    assert_eq!(words(flush), [0x3600]);
    assert_eq!(words(swap), [0x3700]);
    assert_eq!(words(clear_color), [0x1500]);
    assert_eq!(words(clear_depth), [0x4a00]);
    assert_eq!(words(|e| lighting(e, true)), [0xd00]);
    assert_eq!(words(|e| lighting(e, false)), [0xe00]);
    assert_eq!(words(|e| cull_enable(e, true)), [0x7200]);
    assert_eq!(words(|e| cull_enable(e, false)), [0x7300]);
    assert_eq!(words(|e| light_enable(e, 2, true)), [0x7104, 2]);
    assert_eq!(words(|e| light_enable(e, 2, false)), [0xa004, 2]);
}

#[test]
fn the_enable_tokens_take_one_or_zero() {
    assert_eq!(words(|e| depth_test(e, true)), [0x6604, 1]);
    assert_eq!(words(|e| depth_test(e, false)), [0x6604, 0]);
    assert_eq!(words(|e| scissor_test(e, true)), [0x6e04, 1]);
    assert_eq!(words(|e| blend_enable(e, false)), [0x6504, 0]);
    assert_eq!(words(|e| blend_enable(e, true)), [0x6504, 1]);
    assert_eq!(words(|e| normalize(e, true)), [0xa304, 1]);
}

#[test]
fn enumerants_the_board_takes_offset_are_offset() {
    // the depth function is the enumerant less 0x200; the front face is 0x900 for clockwise and 0x901 for counter-clockwise
    assert_eq!(words(|e| depth_func(e, 0x203)), [0x4304, 3]);
    assert_eq!(words(|e| front_face(e, true)), [0x5604, 0x901]);
    assert_eq!(words(|e| front_face(e, false)), [0x5604, 0x900]);
    assert_eq!(words(|e| shade_model(e, true)), [0x4704, 0x1d01]);
    assert_eq!(words(|e| shade_model(e, false)), [0x4704, 0x1d00]);
    assert_eq!(words(|e| cull_face(e, 0x405)), [0x7404, 0x405]);
}

#[test]
fn the_scissor_box_is_x_width_less_one_y_height_less_one_and_an_empty_box_is_refused() {
    assert_eq!(words(|e| assert!(scissor(e, [10, 20, 100, 50]).is_some())), [0x3910, 10, 99, 20, 49]);
    for empty in [[0, 0, 0, 5], [0, 0, 5, 0], [0, 0, -1, 5]] {
        assert!(words(|e| assert!(scissor(e, empty).is_none())).is_empty(), "no word for a box the encoding cannot say");
    }
}

#[test]
fn the_clear_depth_is_scaled_to_24_bits() {
    assert_eq!(words(|e| clear_depth_value(e, 0.0)), [0xbc04, 0]);
    assert_eq!(words(|e| clear_depth_value(e, 1.0)), [0xbc04, 0xff_ffff]);
    assert_eq!(words(|e| clear_depth_value(e, 0.5)), [0xbc04, 0x80_0000]);
    assert_eq!(words(|e| clear_depth_value(e, 2.0)), [0xbc04, 0xff_ffff], "clamped");
}

#[test]
fn begin_and_end_tokens_are_the_pages_table() {
    let table = [
        (0x1600, 0x2000),
        (0x1700, 0x2100),
        (0x1800, 0x2200),
        (0x1900, 0x2300),
        (0x1a00, 0x2400),
        (0x1b00, 0x2500),
        (0x1c00, 0x2600),
        (0x1d00, 0x2700),
        (0x1e00, 0x2800),
        (0x1f00, 0x2900),
    ];
    for (mode, want) in table.into_iter().enumerate() {
        assert_eq!(begin_end(mode as u32), Some(want));
    }
    assert_eq!(begin_end(10), None);
}

#[test]
fn a_vertex_takes_the_shortest_form_that_says_the_same() {
    assert_eq!(words(|e| vertex(e, [1.0, 2.0, 0.0, 1.0])), [0x4000_0008, 1.0f32.to_bits(), 2.0f32.to_bits()]);
    assert_eq!(words(|e| vertex(e, [1.0, 2.0, 3.0, 1.0]))[0], 0x2000_000c);
    assert_eq!(words(|e| vertex(e, [1.0, 2.0, 3.0, 2.0])).len(), 5);
    assert_eq!(words(|e| vertex(e, [1.0, 2.0, 3.0, 2.0]))[0], 0x0000_0010);
    // a position with w other than 1 and z of 0 is not the two-float form
    assert_eq!(words(|e| vertex(e, [1.0, 2.0, 0.0, 2.0]))[0], 0x0000_0010);
    assert_eq!(words(|e| color(e, [0.25, 0.5, 0.75, 1.0]))[0], 0x2000_020c);
    assert_eq!(words(|e| color(e, [0.25, 0.5, 0.75, 0.5])).len(), 5);
    assert_eq!(words(|e| normal(e, [0.0, 1.0, 0.0])), [0x0000_070c, 0, 1.0f32.to_bits(), 0]);
}

#[test]
fn the_context_opener_carries_the_engine_count_shifted_right_by_one() {
    assert_eq!(words(|e| context_open(e, 1)), [0x600, 0x8c04, 0]);
    assert_eq!(words(|e| context_open(e, 2)), [0x600, 0x8c04, 1]);
}

#[test]
fn the_buffer_words_are_the_librarys_for_the_deep_double_buffered_visual() {
    assert_eq!(words(|e| buffers(e, true)), [0x490c, 4, 1, 0, 0x440c, 2, 0, 0x405]);
    assert_eq!(words(|e| buffers(e, false)), [0x490c, 1, 4, 0, 0x440c, 0, 2, 0x404]);
}

#[test]
fn a_table_load_frames_as_the_clients_three_sizes_do() {
    // 128, 256 and 156 data words: size word words / 4, inline header 4 * (5 + words)
    for (n, size, inline) in [(128u32, 0x20, 0x8000_0214u32), (256, 0x40, 0x8000_0414), (156, 0x27, 0x8000_0284)] {
        let data: Vec<u32> = (0..n).collect();
        let w = words(|e| table_load(e, 0x308, &data));
        assert_eq!(w[..8], [0x8204, size, inline, 0, n * 4, 0x308, 0, n]);
        assert_eq!(w.len(), 2 + 1 + 5 + n as usize + 1);
        assert_eq!((w[8], *w.last().unwrap()), (0, 0), "data, then the zero word");
        assert_eq!(check(&w), Ok(()));
        // the zero word is a command of its own
        assert_eq!(frame_len(0), 1);
    }
}

#[test]
fn framing_counts_a_commands_words_from_its_header() {
    assert_eq!(frame_len(0x0000_3310), 5);
    assert_eq!(frame_len(0x2000_000c), 4);
    // a three-byte colour takes one word, a six-byte short vertex two
    assert_eq!(frame_len(0x3480_0203), 2);
    assert_eq!(frame_len(0x3900_0006), 3);
    assert_eq!(frame_len(0), 1);
    // inline: 532 bytes is 133 words; four bytes that start one byte in span two
    assert_eq!(frame_len(0x8000_0214), 1 + 133);
    assert_eq!(frame_len(inline_header(4, 1)), 1 + 2);
    assert_eq!(frame_len(inline_header(4, 0)), 1 + 1);
}

#[test]
fn a_stream_that_stops_inside_a_command_is_found() {
    assert_eq!(check(&[0x3310, 1, 2, 3, 4, 0x3600]), Ok(()));
    assert_eq!(check(&[0x3600, 0x3310, 1, 2, 3]), Err(Truncated { at: 1 }));
    assert_eq!(check(&[0x8000_0214, 0, 0]), Err(Truncated { at: 0 }));
    assert_eq!(check(&[]), Ok(()));
}

#[test]
fn a_color_material_enable_names_the_property_and_a_disable_is_one_word() {
    assert_eq!(words(|e| color_material(e, true, 0x1602)), [0xc104, 0x1602, 0xc200]);
    assert_eq!(words(|e| color_material(e, false, 0x1602)), [0xc300]);
}

#[test]
fn a_slice_sink_fills_from_the_front() {
    let mut buf = [0u32; 3];
    {
        let mut s: &mut [u32] = &mut buf;
        context_open(&mut s, 2);
    }
    assert_eq!(buf, [0x600, 0x8c04, 1]);
}

#[test]
fn the_texture_bracket_words_are_one_operand_each() {
    assert_eq!(words(|e| second_texmode(e, 0)), [0x5f04, 0]);
    assert_eq!(words(|e| second_texmode(e, 0xe0100)), [0x5f04, 0xe0100]);
    assert_eq!(words(|e| texture_base_write(e, 0)), [0xeb04, 0]);
    assert_eq!(check(&words(|e| texture_base_write(e, 0))), Ok(()));
}
