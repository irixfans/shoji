use super::*;
use std::collections::VecDeque;
use std::vec;
use std::string::{String, ToString};
use std::vec::Vec;

/// A UART with a controller behind it: whole request frames written to it are answered by `reply(code, args)`.
struct Wire {
    tx: Vec<u8>,
    rx: VecDeque<u8>,
    now: u64,
    seen: Vec<(u16, Vec<u32>)>,
    /// Send an event and a frame with a bad check before each reply.
    noise: bool,
    texts: Vec<(u16, String)>,
    tasks: Vec<u8>,
    reply: fn(u16, &[u32]) -> Option<Vec<u8>>,
}

impl Wire {
    fn new(reply: fn(u16, &[u32]) -> Option<Vec<u8>>) -> Wire {
        Wire { tx: Vec::new(), rx: VecDeque::new(), now: 0, seen: Vec::new(), noise: false, texts: Vec::new(), tasks: Vec::new(), reply }
    }

    fn push_frame(&mut self, header: u8, body: &[u8]) {
        let mut out = [0u8; 2 * MAX_BODY + 8];
        let n = frame(header, body, &mut out);
        self.rx.extend(&out[..n]);
    }

    fn decode(&mut self) {
        let mut raw = Vec::new();
        let mut esc = false;
        for &b in &self.tx[1..self.tx.len() - 1] {
            match (b, esc) {
                (ESC, _) => esc = true,
                (b, true) => {
                    raw.push(b ^ 0x20);
                    esc = false;
                }
                (b, false) => raw.push(b),
            }
        }
        self.tx.clear();
        assert_eq!(raw.iter().fold(0xffffu16, |c, &b| crc16(c, b)), 0xf0b8, "the check bytes make the residue");
        assert_eq!(raw[0], 0x10, "a request on the first command subchannel");
        let body = &raw[1..raw.len() - 2];
        assert_eq!(body[..3], [0x0f, 0xff, 0xf0], "the local brick");
        self.tasks.push(body[3]);
        let code = u16::from_be_bytes([body[4], body[5]]);
        let mut args: Vec<u32> = Vec::new();
        if body.len() > 6 {
            let mut at = 7;
            for _ in 0..body[6] {
                match body[at] {
                    0 => {
                        args.push(u32::from_be_bytes(body[at + 1..at + 5].try_into().unwrap()));
                        at += 5;
                    }
                    1 => {
                        let end = at + 1 + body[at + 1..].iter().position(|&b| b == 0).unwrap();
                        self.texts.push((code, String::from_utf8(body[at + 1..end].to_vec()).unwrap()));
                        at = end + 1;
                    }
                    t => panic!("argument tag {t}"),
                }
            }
            assert_eq!(at, body.len());
        }
        self.seen.push((code, args.clone()));
        if let Some(reply) = (self.reply)(code, &args) {
            if self.noise {
                self.push_frame(0x40 | 31, &[0, 0, 0, 0, 0]);
                let at = self.rx.len();
                self.push_frame(0x30, &reply);
                self.rx[at + 2] ^= 0x55;
            }
            self.push_frame(0x30, &reply);
        }
    }
}

impl Uart for Wire {
    fn read(&mut self, reg: u8) -> u8 {
        match reg {
            REG_LSR => LSR_TX_EMPTY | u8::from(!self.rx.is_empty()),
            REG_DATA => self.rx.pop_front().unwrap_or(0),
            _ => 0,
        }
    }
    fn write(&mut self, reg: u8, v: u8) {
        assert_eq!(reg, REG_DATA);
        self.tx.push(v);
        if v == FLAG && self.tx.len() > 1 {
            self.decode();
        }
    }
    fn ticks(&mut self) -> u64 {
        self.now += 1000;
        self.now
    }
}

fn ok(fields: &[u8]) -> Vec<u8> {
    let mut v = vec![0, 0, 0, 0, 1];
    v.extend(fields);
    v
}

fn text_reply(t: &str) -> Option<Vec<u8>> {
    let mut f = vec![1];
    f.extend(t.as_bytes());
    f.push(0);
    Some(ok(&f))
}

/// An IO8 board area as the Origin 300 guide prints it: the text fields, three four-byte binary fields, the address, the end mark.
fn io8_area(part: &str, mac: &str) -> Vec<u8> {
    let mut a = vec![0, 0, 0, 0, 0, 0];
    let text = |a: &mut Vec<u8>, s: &str| {
        a.push(0xc0 | s.len() as u8);
        a.extend(s.as_bytes());
    };
    text(&mut a, "SGI");
    text(&mut a, "IO8");
    text(&mut a, "EMUI00");
    text(&mut a, part);
    a.push(0);
    text(&mut a, "01");
    a.extend([0x01, 0]);
    text(&mut a, "00");
    for _ in 0..3 {
        a.extend([0x04, 0, 0, 0, 0]);
    }
    text(&mut a, mac);
    a.push(0xc1);
    while (a.len() + 1) % 8 != 0 {
        a.push(0);
    }
    a[1] = ((a.len() + 1) / 8) as u8;
    let sum = a.iter().fold(0u8, |s, &b| s.wrapping_add(b));
    a.push(sum.wrapping_neg());
    a
}

#[test]
fn the_check_follows_the_links_table_and_frames_escape_the_flag_and_the_escape() {
    assert_eq!([1, 2, 3].map(|b| crc16(0, b)), [0x1189, 0x2312, 0x329b]);
    let mut out = [0u8; 32];
    let n = frame(0x10, &[0x7e, 0x7d, 1], &mut out);
    assert_eq!(&out[..7], &[0x7e, 0x10, 0x7d, 0x5e, 0x7d, 0x5d, 1]);
    assert_eq!((out[0], out[n - 1]), (0x7e, 0x7e));
}

#[test]
fn a_request_with_no_arguments_has_no_count_byte_and_one_with_arguments_has_a_count_and_tagged_integers() {
    let mut b = [0u8; MAX_BODY];
    assert_eq!(request_body(8, &[], &mut b), Ok(6));
    assert_eq!(b[..6], [0x0f, 0xff, 0xf0, 0x06, 0, 8]);
    assert_eq!(request_body(6, &[Arg::Int(1), Arg::Int(2)], &mut b), Ok(17));
    assert_eq!(b[6..17], [2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 2]);
    assert_eq!(request_body(6, &[Arg::Int(0); 30], &mut b), Err(Error::TooLong));
    assert_eq!(request_body(0x1004, &[Arg::Text(b"AB")], &mut b), Ok(11));
    assert_eq!(b[6..11], [1, 1, b'A', b'B', 0]);
}

#[test]
fn the_fuels_address_is_the_twelve_digits_request_8_returns() {
    let mut w = Wire::new(|c, _| (c == 8).then(|| text_reply("08006911AB0C")).flatten());
    assert_eq!(fuel_station_address(&mut w), Ok([0x08, 0x00, 0x69, 0x11, 0xab, 0x0c]));
    assert_eq!(w.seen, [(8, vec![])]);
}

#[test]
fn an_unprogrammed_eeprom_text_or_a_short_one_is_no_address() {
    let mut w = Wire::new(|_, _| text_reply("123456789ABC"));
    assert_eq!(fuel_station_address(&mut w), Err(Error::Unprogrammed));
    let mut w = Wire::new(|_, _| text_reply("08:00:69:11:ab:0c"));
    assert_eq!(fuel_station_address(&mut w), Err(Error::Malformed), "only the twelve-digit form, which request 8 sends");
    let mut w = Wire::new(|_, _| text_reply("0800691"));
    assert_eq!(fuel_station_address(&mut w), Err(Error::Malformed));
}

#[test]
fn a_negative_status_is_returned_and_a_silent_controller_times_out() {
    let mut w = Wire::new(|_, _| Some(vec![0xff, 0xff, 0xff, 0x98]));
    assert_eq!(fuel_station_address(&mut w), Err(Error::Status(-104)));
    let mut w = Wire::new(|_, _| None);
    assert_eq!(fuel_station_address(&mut w), Err(Error::Timeout));
}

#[test]
fn bytes_left_from_before_are_dropped_and_events_and_damaged_frames_are_not_taken_for_the_reply() {
    let mut w = Wire::new(|_, _| text_reply("08006911AB0C"));
    w.rx.extend([0x55, 0x66, 0x7e, 0x7e]);
    w.noise = true;
    assert_eq!(fuel_station_address(&mut w), Ok([0x08, 0x00, 0x69, 0x11, 0xab, 0x0c]));
    assert!(w.rx.is_empty());
}

#[test]
fn the_brick_type_is_request_3s_second_integer() {
    // rack 1 and bay 1 packed as 65, then the letter
    let mut w = Wire::new(|c, _| {
        assert_eq!(c, 3);
        let mut r = ok(&[0, 0, 0, 0, 0x41, 0, 0, 0, 0, 0x41]);
        r[4] = 2;
        Some(r)
    });
    assert_eq!(brick_type(&mut w), Ok(b'A'));
}

fn serve_area(c: u16, a: &[u32]) -> Option<Vec<u8>> {
    assert_eq!((c, a[0], a[1], a[3]), (6, 1, 2, 64), "the IO8's board information area in 64-byte chunks");
    let area = io8_area("030-1780-001", "08006911AB0C");
    let at = a[2] as usize;
    let chunk = &area[at..area.len().min(at + 64)];
    let mut f = vec![0];
    f.extend(((area.len() - at - chunk.len()) as u32).to_be_bytes());
    f.push(0x80 | chunk.len() as u8);
    f.extend(chunk);
    let mut r = ok(&f);
    r[4] = 2;
    Some(r)
}

#[test]
fn the_io8_board_area_is_read_in_chunks_and_names_the_address_after_its_three_binary_fields() {
    let mut w = Wire::new(serve_area);
    let mut area = [0u8; AREA_MAX];
    let n = read_io8_board_area(&mut w, &mut area).unwrap();
    assert_eq!(n, io8_area("030-1780-001", "08006911AB0C").len());
    assert!(w.seen.len() >= 2, "an area over 64 bytes takes more than one request");
    assert_eq!(bia_station_address(&area[..n]), Ok([0x08, 0x00, 0x69, 0x11, 0xab, 0x0c]));
}

#[test]
fn a_twelve_character_part_number_is_not_taken_for_the_address() {
    // the part number is also an 0xcc field, with no binary fields before it
    let a = io8_area("030-1780-001", "08006911AB0C");
    assert_eq!(bia_station_address(&a), Ok([0x08, 0x00, 0x69, 0x11, 0xab, 0x0c]));
    let mut cut = a.clone();
    let net = cut.windows(13).rposition(|w| w[0] == 0xcc && w[1] == b'0').unwrap();
    cut[net] = 0xc1;
    assert_eq!(bia_station_address(&cut), Err(Bia::NoNetworkField), "the end mark comes before any address");
}

#[test]
fn an_area_that_is_tagged_not_hex_or_unprogrammed_names_no_address() {
    let mut v2 = io8_area("030-1780-001", "08006911AB0C");
    v2[0] = 2;
    assert_eq!(bia_station_address(&v2), Err(Bia::Version(2)));
    assert_eq!(bia_station_address(&io8_area("030-1780-001", "0800691ZAB0C")), Err(Bia::NotHex));
    assert_eq!(bia_station_address(&io8_area("030-1780-001", "123456789ABC")), Err(Bia::Unprogrammed));
    assert_eq!(bia_station_address(&[]), Err(Bia::Short));
    assert_eq!(bia_station_address(&[0, 1, 0, 0, 0, 0, 0xcf]), Err(Bia::Short), "a field that runs past the area");
}

#[test]
fn an_address_prints_as_the_prom_writes_eaddr() {
    assert_eq!(&colon_form(&[0x08, 0x00, 0x69, 0x11, 0xab, 0x0c]), b"08:00:69:11:ab:0c");
}

#[test]
fn the_io_uart_names_special_space_and_the_nodes_window_and_reverses_the_lane() {
    let mut r = mmio::rec::Recorder::new();
    IoUart { io: &mut r, nasid: 1 }.write(REG_DATA, 0x41);
    let (pa, bytes, v) = r.io_writes()[0];
    assert_eq!((pa, bytes), (mmio::SPECIAL_SPACE | (1 << 33) | 0x3000_0080, 8));
    assert_eq!(v, if crate::REG_SWAP { 0x4100_0000_0000_0000 } else { 0x41 });
    IoUart { io: &mut r, nasid: 0 }.write(REG_LSR, 1);
    assert_eq!(r.io_writes()[1].0, mmio::SPECIAL_SPACE | 0x3000_00a8, "register 5 is 0x28 further on");
}

fn tower_or_not(c: u16, _: &[u32]) -> Option<Vec<u8>> {
    let mut r = ok(&[0, 0, 0, 0, 0x41, 0, 0, 0, 0, 0x39]);
    r[4] = 2;
    (c == 3).then_some(r).or_else(|| Some(ok(&[])))
}

#[test]
fn a_stop_is_two_display_lines_of_twelve_and_only_a_tower_tezro_shows_it() {
    let mut w = Wire::new(tower_or_not);
    assert_eq!(show_stop(&mut w, b"\n*** STOP: 0x0000007B (0xF2, 0, 0, 0)\n"), Ok(true));
    assert_eq!(w.texts, [(0x1004, "NT STOP     ".to_string()), (0x1005, "0000007B    ".to_string())]);
    // the Origin 350's letter is 7: nothing is sent past the type request
    let mut w = Wire::new(|_, _| {
        let mut r = ok(&[0, 0, 0, 0, 0x41, 0, 0, 0, 0, 0x37]);
        r[4] = 2;
        Some(r)
    });
    assert_eq!(show_stop(&mut w, b"*** STOP: 0x0000007B"), Ok(false));
    assert_eq!(w.seen.len(), 1);
}

#[test]
fn a_hard_errors_stop_line_shows_its_code_too() {
    assert_eq!(stop_lines(b"STOP: c000021a {Fatal System Error}\n"), [*b"NT STOP     ", *b"c000021a    "]);
}

#[test]
fn text_with_no_stop_code_shows_its_first_24_printable_characters_and_a_silent_l1_is_an_error() {
    assert_eq!(&stop_lines(b"\n\nA surprise\x01 happened here"), &[*b"A surprise? ", *b"happened her"]);
    let mut w = Wire::new(|_, _| None);
    assert_eq!(show_stop(&mut w, b"x"), Err(Error::Timeout));
}

#[test]
fn the_brick_letter_names_the_ip53_machine() {
    use std::format;
    let name = |r| format!("{}", Ip53Board(r));
    // the Origin 350 and the Onyx 350 both answer 7 on the model, so the name does not pick one
    assert_eq!(name(Ok(b'7')), "IP53 (Origin 350 or Onyx 350)");
    assert_eq!(name(Ok(b'8')), "IP53 (Onyx 350)");
    assert_eq!(name(Ok(b'9')), "IP53 (Tezro)");
    assert_eq!(name(Ok(b'Q')), "IP53 (Tezro rack)");
    assert_eq!(name(Ok(b'4')), "IP53 (brick type 0x34 has no machine name here)");
    assert_eq!(name(Err(Error::Timeout)), "IP53 (brick type unknown: the L1 did not answer)");
}

/// IRIX's power-off sends the text command `* pwr d` through the command interpreter (request 0, task 3), not a numbered request.
#[test]
fn power_off_sends_pwr_d_to_the_local_l1_as_a_text_command() {
    let mut w = Wire::new(|_, _| text_reply("ok"));
    power_off(&mut w).unwrap();
    assert_eq!(w.tasks, [3]);
    assert_eq!(w.texts, [(0, "* pwr d".to_string())]);
}
