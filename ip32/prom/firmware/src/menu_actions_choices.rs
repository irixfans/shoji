//! The menu actions' console-free parts: the failed-load message, the preselected install source,
//! an install device's one-line description and the text dialog's drive list.

/// The load answers that have a message of their own.
const ERR_FILE_NOT_FOUND: u32 = 14;
const ERR_NO_VOLUME_HEADER: u32 = 20;
const ERR_NETWORK_FIRST: u32 = 31;
const ERR_NETWORK_LAST: u32 = 33;

/// The message a failed install or recovery load gets.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LoadFailure {
    /// "tools not found", with the host and file when the source is remote.
    NotFound,
    /// "Network error while loading tools".
    Network,
    /// "Unable to reach server".
    NoServer,
    /// "Cannot load X -- reason", the reason from the error text for the answer.
    Other,
}

/// The message for the loader's answer `code`; sources 0 and 1 are the remote ones, the only ones
/// whose "not found" and "Unable to reach server" messages name the server.
pub fn load_failure(code: u32, source: u32) -> LoadFailure {
    match code {
        ERR_FILE_NOT_FOUND => LoadFailure::NotFound,
        ERR_NO_VOLUME_HEADER if source <= 1 => LoadFailure::NoServer,
        ERR_NETWORK_FIRST..=ERR_NETWORK_LAST => LoadFailure::Network,
        _ => LoadFailure::Other,
    }
}

/// Size of the text buffers of the menu actions.
pub const TEXT_SIZE: usize = 0x100;

/// A line of text built in a fixed buffer. Stock formats into a buffer of this size without a
/// bound; this one stops filling when full.
pub struct Text {
    buf: [u8; TEXT_SIZE],
    len: usize,
}

impl Text {
    pub fn new() -> Self {
        Text { buf: [0; TEXT_SIZE], len: 0 }
    }

    pub fn bytes(&mut self, s: &[u8]) -> &mut Self {
        for &b in s {
            if self.len < TEXT_SIZE - 1 {
                self.buf[self.len] = b;
                self.len += 1;
            }
        }
        self
    }

    /// A `%s`: the C library prints a null pointer as `<NULL>`.
    pub fn string(&mut self, s: Option<&[u8]>) -> &mut Self {
        self.bytes(s.unwrap_or(b"<NULL>"))
    }

    /// A `%d`.
    pub fn number(&mut self, n: u32) -> &mut Self {
        let n = n as i32;
        if n < 0 {
            self.bytes(b"-");
        }
        let mut digits = [0u8; 10];
        let mut at = digits.len();
        let mut v = n.unsigned_abs();
        loop {
            at -= 1;
            digits[at] = b'0' + (v % 10) as u8;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        self.bytes(&digits[at..])
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// The text and its end mark, copied to `out` (at least `TEXT_SIZE` bytes).
    pub fn copy_to(&self, out: &mut [u8]) {
        out[..self.len].copy_from_slice(&self.buf[..self.len]);
        out[self.len] = 0;
    }
}

/// What the message for a failed load is made of: the file or device the load was for (`name`), the
/// tools' name, the server and file of a remote source, and the error text of the answer.
pub struct FailureFacts<'a> {
    pub name: Option<&'a [u8]>,
    pub tool: Option<&'a [u8]>,
    pub host: Option<&'a [u8]>,
    pub file: Option<&'a [u8]>,
    pub reason: Option<&'a [u8]>,
}

/// The text shown for a failed load of kind `failure` from `source`.
pub fn failure_message(failure: LoadFailure, source: u32, f: &FailureFacts) -> Text {
    let mut t = Text::new();
    match failure {
        LoadFailure::NotFound if source <= 1 => {
            t.string(f.tool).bytes(b" tools not found at ").string(f.host).bytes(b":").string(f.file).bytes(b"\n");
        }
        LoadFailure::NotFound => {
            t.string(f.tool).bytes(b" tools not found\n");
        }
        LoadFailure::Network => {
            t.bytes(b"Network error while loading ").string(f.tool).bytes(b" tools");
        }
        LoadFailure::NoServer => {
            t.bytes(b"Unable to reach server ").string(f.host);
        }
        LoadFailure::Other => {
            t.bytes(b"Cannot load ").string(f.name).bytes(b" -- ").string(f.reason).bytes(b".\n");
        }
    }
    t
}

/// The component types an install device can have.
pub const TYPE_SCSI_ADAPTER: u32 = 12;
pub const TYPE_TAPE: u32 = 0x10;
pub const TYPE_CD_ROM: u32 = 0x11;
pub const TYPE_NETWORK: u32 = 0x14;

/// An install device as the description needs it: its tree node (type and key), its parent's, the
/// chosen source, how many devices of the source's kind the tree has, and the server and file.
pub struct Device<'a> {
    pub kind: u32,
    pub key: u32,
    pub parent_kind: u32,
    pub parent_key: u32,
    pub source: u32,
    pub count: u32,
    pub host: Option<&'a [u8]>,
    pub file: Option<&'a [u8]>,
}

/// "Local SCSI Tape drive 3 on controller 1" for a drive, the remote tape or directory on its server
/// for an adapter ("on network N" with several). `None` for other types: the line stays as it was.
pub fn describe_device(d: &Device) -> Option<Text> {
    let mut t = Text::new();
    match d.kind {
        TYPE_CD_ROM | TYPE_TAPE => {
            t.bytes(b"Local ");
            if d.parent_kind == TYPE_SCSI_ADAPTER {
                t.bytes(b"SCSI ");
            }
            t.bytes(if d.kind == TYPE_CD_ROM { b"CD-ROM drive " } else { b"Tape drive " }).number(d.key);
            if d.parent_key != 0 {
                t.bytes(b" on controller ").number(d.parent_key);
            }
        }
        TYPE_NETWORK => {
            let mut adapter = Text::new();
            adapter.bytes(b"on network ").number(d.key);
            let adapter = if d.count as i32 >= 2 { adapter.as_bytes() } else { b"" };
            if d.source == 0 {
                t.bytes(b"Remote tape");
                if d.file != Some(b"/dev/tape".as_slice()) {
                    t.bytes(b" [").string(d.file).bytes(b"]");
                }
                t.bytes(b" on server ").string(d.host).bytes(adapter).bytes(b".");
            } else {
                t.bytes(b"Remote directory ").string(d.file).bytes(b" from server ").string(d.host).bytes(adapter).bytes(b".");
            }
        }
        _ => return None,
    }
    Some(t)
}

/// The source key (1 to 4) the text dialog starts with: the CD-ROM, else the local tape; 0 when
/// neither is there or tapedevice is set. `found` says per source whether the tree has a device.
pub fn default_source_key(found: [bool; 4], tapedevice_set: bool) -> u8 {
    if tapedevice_set {
        return 0;
    }
    let mut key = 0;
    for (i, &present) in found.iter().enumerate() {
        if present && i == 2 {
            key = b'1' + i as u8;
        } else if present && i == 3 && key == 0 {
            key = b'1' + i as u8;
        }
    }
    key
}

/// The drive list of the text dialog: 26 slots and a zero after them.
pub const LIST_SLOTS: usize = 26;
pub const LIST_WORDS: usize = 27;

/// Put `value` in the first empty slot; nothing when the list is full.
pub fn list_add(list: &mut [u32; LIST_WORDS], value: u32) {
    if let Some(slot) = list[..LIST_SLOTS].iter_mut().find(|slot| **slot == 0) {
        *slot = value;
    }
}

/// How many entries are set before the first empty one.
pub fn list_len(list: &[u32; LIST_WORDS]) -> u32 {
    list.iter().take_while(|&&v| v != 0).count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = include_str!("../tests/menu_actions_stock.txt");

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    fn opt(s: &str) -> Option<Vec<u8>> {
        (s != "-").then(|| unhex(s))
    }

    fn num(s: &str) -> u32 {
        match s.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16).unwrap(),
            None => s.parse().unwrap(),
        }
    }

    #[test]
    fn failure_messages_equal_the_stock_routines() {
        let mut n = 0;
        for line in STOCK.lines().filter(|l| l.starts_with("report ")) {
            let (input, want) = line.split_once(" => ").unwrap();
            let f: Vec<&str> = input.split(' ').collect();
            let (source, code) = (num(f[1]), num(f[2]));
            let (host, file) = (opt(f[3]), opt(f[4]));
            let facts = FailureFacts {
                name: Some(b"NAME"),
                tool: Some(b"TOOL"),
                host: host.as_deref(),
                file: file.as_deref(),
                reason: Some(b"REASON"),
            };
            let text = failure_message(load_failure(code, source), source, &facts);
            assert_eq!(text.as_bytes(), &unhex(want)[..], "{line}");
            n += 1;
        }
        assert_eq!(n, 128);
    }

    #[test]
    fn device_descriptions_equal_the_stock_routine() {
        let mut n = 0;
        for line in STOCK.lines().filter(|l| l.starts_with("describe ")) {
            let (input, want) = line.split_once(" => ").unwrap();
            let f: Vec<&str> = input.split(' ').collect();
            let (host, file) = (opt(f[8]), opt(f[7]));
            let d = Device {
                kind: num(f[1]),
                parent_kind: num(f[2]),
                key: num(f[3]),
                parent_key: num(f[4]),
                source: num(f[5]),
                count: num(f[6]),
                host: host.as_deref(),
                file: file.as_deref(),
            };
            match describe_device(&d) {
                Some(t) => assert_eq!(t.as_bytes(), &unhex(want)[..], "{line}"),
                None => assert_eq!(want, "untouched", "{line}"),
            }
            n += 1;
        }
        assert_eq!(n, 162);
    }

    #[test]
    fn the_text_dialog_preselects_what_the_stock_dialog_does() {
        const NAMES: [&str; 4] = ["Remote Tape", "Remote Directory", "Local CD-ROM", "Local Tape"];
        let mut n = 0;
        for line in STOCK.lines().filter(|l| l.starts_with("dialog ")) {
            let (input, want) = line.split_once(" => ").unwrap();
            let f: Vec<&str> = input.split(' ').collect();
            let (mask, tape) = (num(f[1]), f[2] != "-");
            let screen = String::from_utf8(unhex(want)).unwrap();
            // Bits 0 and 1 both stand for the network type, which serves both remote sources.
            let found = [mask & 3 != 0, mask & 3 != 0, mask & 4 != 0, mask & 8 != 0];
            let key = default_source_key(found, tape);
            for (i, name) in NAMES.iter().enumerate() {
                let number = char::from(b'1' + i as u8);
                let mark = if found[i] { number } else { 'X' };
                let selected = key == b'1' + i as u8;
                let shown = if selected { format!("{mark})[{name}]") } else { format!("{mark}) {name}") };
                assert!(screen.contains(&shown), "{line}: {shown} in {screen:?}");
            }
            n += 1;
        }
        assert_eq!(n, 32);
    }

    #[test]
    fn text_stops_filling_when_full() {
        let mut t = Text::new();
        t.bytes(&[b'x'; 300]);
        assert_eq!(t.as_bytes().len(), TEXT_SIZE - 1);
        let mut n = Text::new();
        n.number(0xffff_fffe).bytes(b"/").number(0);
        assert_eq!(n.as_bytes(), b"-2/0");
    }

    #[test]
    fn answers_pick_their_message() {
        assert_eq!(load_failure(14, 4), LoadFailure::NotFound);
        assert_eq!(load_failure(20, 0), LoadFailure::NoServer);
        assert_eq!(load_failure(20, 1), LoadFailure::NoServer);
        assert_eq!(load_failure(20, 2), LoadFailure::Other);
        assert_eq!(load_failure(31, 2), LoadFailure::Network);
        assert_eq!(load_failure(33, 0), LoadFailure::Network);
        assert_eq!(load_failure(34, 0), LoadFailure::Other);
        assert_eq!(load_failure(0, 0), LoadFailure::Other);
        assert_eq!(load_failure(13, 0), LoadFailure::Other);
    }

    #[test]
    fn the_cd_rom_beats_the_local_tape_and_a_set_tapedevice_selects_nothing() {
        assert_eq!(default_source_key([true, true, true, true], false), b'3');
        assert_eq!(default_source_key([true, true, false, true], false), b'4');
        assert_eq!(default_source_key([true, true, false, false], false), 0);
        assert_eq!(default_source_key([false, false, true, true], true), 0);
    }

    #[test]
    fn the_drive_list_fills_in_order_and_stops_at_26() {
        let mut list = [0u32; LIST_WORDS];
        for v in 1..=30 {
            list_add(&mut list, v);
        }
        assert_eq!(list_len(&list), 26);
        assert_eq!(list[25], 26);
        assert_eq!(list[26], 0);
    }
}
