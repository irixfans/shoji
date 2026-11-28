//! The text handling and decisions behind Start System, boot and ls, kept free of the console and the
//! loader so host tests can run them: the word splitter for the boot variables, the "partition/file"
//! candidates built from them, the partition list text, the boot command's option scan and the choice
//! of failure message. Cursors are raw pointers into the environment's pool, as in stock: a variable
//! set between two calls moves what they read.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::libc_string_mem::ctype_flags;

const CLASS_SPACE: u32 = 8;

// 0x81053e90, 0x81053ea0, 0x81053eac, 0x81053ebc (the copies `ls` reads are at 0x810540e0 and 0x810540f0)
const SYSTEM_PARTITION: &[u8] = b"SystemPartition\0";
const OS_LOADER: &[u8] = b"OSLoader\0";
const OS_LOAD_PARTITION: &[u8] = b"OSLoadPartition\0";
const OS_LOAD_FILE_NAME: &[u8] = b"OSLoadFileName\0";

/// The loader's answers the messages tell apart; any other answer goes to the error-number text.
pub const LOAD_INVALID: u32 = 7;
pub const LOAD_NO_DEVICE: u32 = 8;
pub const LOAD_NO_FILE: u32 = 14;
pub const LOAD_NO_VOLUME_HEADER: u32 = 20;
pub const LOAD_NO_SERVER: u32 = 34;
const SEMICOLON: u8 = b';';

/// Size of the word and path buffers: stock's are 64 bytes and 128 bytes and overrun on longer text.
pub const WORD_SIZE: usize = 0x100;
pub const PATH_SIZE: usize = 2 * WORD_SIZE + 2;
/// The partition list text: both variables' text, with `;` doubled in size, fits.
pub const LIST_SIZE: usize = 2 * 1024;

fn is_space(c: u8) -> bool {
    ctype_flags(i32::from(c)) & CLASS_SPACE != 0
}

unsafe fn at(p: *const u8, i: usize) -> u8 {
    unsafe { p.add(i).read() }
}

/// Take the next word at `*cursor` into `out` (ended by a zero) and move the cursor past it and the
/// white space after it. A word ends at white space or `;`, which is consumed; a quoted run (`"` or `'`)
/// is copied without its quotes. Returns false with nothing taken: for a null cursor or text, the
/// cursor stays; for blank text it moves to the end and `out` is emptied.
///
/// # Safety
/// `*cursor` is null or a zero-ended string; `out` holds the word.
pub unsafe fn next_word(cursor: &mut *const u8, out: *mut u8) -> bool {
    unsafe {
        let start = *cursor;
        if start.is_null() || at(start, 0) == 0 {
            return false;
        }
        let mut i = 0;
        while is_space(at(start, i)) {
            i += 1;
        }
        if at(start, i) == 0 {
            *cursor = start.add(i);
            out.write(0);
            return false;
        }
        let mut n = 0;
        let mut c = at(start, i);
        while c != 0 && !is_space(c) {
            if c == SEMICOLON {
                i += 1;
                c = at(start, i);
                break;
            }
            if c == b'"' || c == b'\'' {
                let quote = c;
                i += 1;
                c = at(start, i);
                while c != 0 && c != quote {
                    out.add(n).write(c);
                    n += 1;
                    i += 1;
                    c = at(start, i);
                }
                if c == quote {
                    i += 1;
                    c = at(start, i);
                }
            } else {
                out.add(n).write(c);
                n += 1;
                i += 1;
                c = at(start, i);
            }
        }
        while is_space(c) {
            i += 1;
            c = at(start, i);
        }
        *cursor = start.add(i);
        out.add(n).write(0);
        true
    }
}

/// The state `next_candidate` keeps between calls: what is left of the two variables' text, and the
/// last partition and file word, which a call that finds only one list left reuses.
pub struct Candidates {
    pub partitions: *const u8,
    pub files: *const u8,
    partition: [u8; WORD_SIZE],
    file: [u8; WORD_SIZE],
    pub path: [u8; PATH_SIZE],
}

impl Candidates {
    pub const fn new() -> Self {
        Self {
            partitions: core::ptr::null(),
            files: core::ptr::null(),
            partition: [0; WORD_SIZE],
            file: [0; WORD_SIZE],
            path: [0; PATH_SIZE],
        }
    }

    /// Start over with the two variables' text (null when unset); the remembered words are emptied.
    pub fn restart(&mut self, partitions: *const u8, files: *const u8) {
        self.partitions = partitions;
        self.files = files;
        self.partition[0] = 0;
        self.file[0] = 0;
    }

    /// The next "partition/file" path, or None when both lists are used up. A list that has run out
    /// repeats its last word.
    ///
    /// # Safety
    /// The cursors are null or point at zero-ended strings.
    pub unsafe fn next(&mut self) -> Option<&[u8]> {
        let mut partition = [0u8; WORD_SIZE];
        let mut file = [0u8; WORD_SIZE];
        let got_partition = unsafe { next_word(&mut self.partitions, partition.as_mut_ptr()) };
        let got_file = unsafe { next_word(&mut self.files, file.as_mut_ptr()) };
        if !got_partition && !got_file {
            return None;
        }
        if got_partition {
            self.partition = partition;
        }
        if got_file {
            self.file = file;
        }
        let len = |text: &[u8]| text.iter().position(|&c| c == 0).unwrap_or(WORD_SIZE);
        let (p, f) = (len(&self.partition), len(&self.file));
        self.path[..p].copy_from_slice(&self.partition[..p]);
        self.path[p] = b'/';
        self.path[p + 1..p + 1 + f].copy_from_slice(&self.file[..f]);
        self.path[p + 1 + f] = 0;
        Some(&self.path[..p + 1 + f])
    }
}

/// The two variables the candidates come from: the system's own just after the machine starts, else the
/// ones the operator set for the operating system.
pub fn list_variables(first_start: bool) -> (&'static [u8], &'static [u8]) {
    if first_start { (SYSTEM_PARTITION, OS_LOADER) } else { (OS_LOAD_PARTITION, OS_LOAD_FILE_NAME) }
}

/// The next candidate path. `first` starts over from the variables `getenv` finds (given a name that
/// ends in a zero); later calls go on from where the last stopped. None when the lists are used up.
///
/// # Safety
/// `getenv` returns null or a zero-ended string that stays valid while the candidates are used.
pub unsafe fn next_candidate<'a>(
    c: &'a mut Candidates,
    first: bool,
    first_start: bool,
    getenv: impl Fn(&[u8]) -> *const u8,
) -> Option<&'a [u8]> {
    if first {
        let (partitions, files) = list_variables(first_start);
        c.restart(getenv(partitions), getenv(files));
    }
    unsafe { c.next() }
}

/// What the boot command's words ask for, besides the words themselves.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct BootOptions {
    pub run_loaded: bool,
    pub no_start: bool,
    pub file_named: bool,
}

/// Where the option scan stopped.
#[derive(Debug, PartialEq, Eq)]
pub enum ScanEnd {
    /// Every word was looked at.
    Done,
    /// The command ends at once with this result.
    Return(u32),
    /// An option the command does not know, to be named to the operator.
    Unknown(*const u8),
}

/// Go through the boot command's words (`argv[1..argc]`). A word that does not start with `-` is passed
/// to `add`, as is a `--` word without its first dash; `-a`, `-n` set `opts`, and `-f` takes the next
/// word as the boot file in `*file`. `add` answers true when it could not keep the word, which ends the
/// command with 0.
///
/// # Safety
/// `argv` holds `argc` pointers, each null or a zero-ended string.
pub unsafe fn scan_boot_args(
    argc: u32,
    argv: *const *const u8,
    file: &mut *const u8,
    opts: &mut BootOptions,
    mut add: impl FnMut(*const u8) -> bool,
) -> ScanEnd {
    let mut left = argc as i32 - 1;
    let mut slot = argv;
    while left > 0 {
        slot = unsafe { slot.add(1) };
        let arg = unsafe { *slot };
        if arg.is_null() {
            left -= 1;
        } else if unsafe { *arg } != b'-' {
            if add(arg) {
                return ScanEnd::Return(0);
            }
            left -= 1;
        } else {
            match unsafe { *arg.add(1) } {
                b'-' => {
                    if add(unsafe { arg.add(1) }) {
                        return ScanEnd::Return(0);
                    }
                }
                b'a' => opts.run_loaded = true,
                b'f' => {
                    left -= 1;
                    slot = unsafe { slot.add(1) };
                    if left <= 0 {
                        return ScanEnd::Return(1);
                    }
                    opts.file_named = true;
                    *file = unsafe { *slot };
                }
                b'n' => opts.no_start = true,
                _ => return ScanEnd::Unknown(arg),
            }
            left -= 1;
        }
    }
    ScanEnd::Done
}

/// Which loader entry the boot command calls.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LoaderCall {
    /// `-a -n`: take the entry address of what is already loaded.
    Entry,
    /// `-a`: run what is already loaded.
    RunLoaded,
    /// `-n`: load below the top of free memory and do not start.
    LoadOnly,
    /// Neither: load and start.
    Load,
}

pub fn loader_call(run_loaded: bool, no_start: bool) -> LoaderCall {
    match (run_loaded, no_start) {
        (true, true) => LoaderCall::Entry,
        (true, false) => LoaderCall::RunLoaded,
        (false, true) => LoaderCall::LoadOnly,
        (false, false) => LoaderCall::Load,
    }
}

/// Where `boot -n` loads: the end of the memory block (base page plus pages), in the cached window.
pub fn load_top(base_page: u32, pages: u32) -> u32 {
    base_page.wrapping_add(pages) << 12 | crate::boot_start_system_regs::KSEG0
}

/// The go command's choice of entry and words. `argv[1]`, when it parses completely as a number
/// (`parse` answers that number), is the entry and the words start after it; otherwise the entry is
/// `stored_entry` and the words start at `argv[1]`. `start` runs once the entry is chosen, then
/// `boot_file` (when non-null) and each word go to `add`, which answers true when it could not keep one.
/// `Ok` is the entry to run, `Err` the result to return at once.
///
/// # Safety
/// `argv` holds `argc` pointers to zero-ended strings.
pub unsafe fn go_arguments(
    argc: u32,
    argv: *const *const u8,
    stored_entry: u32,
    boot_file: *const u8,
    parse: impl FnOnce(*const u8) -> Option<u32>,
    start: impl FnOnce(),
    mut add: impl FnMut(*const u8) -> bool,
) -> Result<u32, u32> {
    let argc = argc as i32;
    if argc <= 0 {
        return Err(1);
    }
    let (mut entry, mut next) = (stored_entry, 1);
    if argc != 1 {
        if let Some(parsed) = parse(unsafe { *argv.add(1) }) {
            entry = parsed;
            next = 2;
        }
    }
    start();
    if !boot_file.is_null() && add(boot_file) {
        return Err(0);
    }
    while next < argc {
        if add(unsafe { *argv.add(next as usize) }) {
            return Err(0);
        }
        next += 1;
    }
    Ok(entry)
}

/// How a failed boot is told to the operator.
#[derive(Debug, PartialEq, Eq)]
pub enum LoadFailure {
    /// "``%s'' is not a valid file to boot", with the program's name.
    InvalidNamed,
    /// "invalid bootfile %s", with the boot file word.
    InvalidBootfile,
    /// A fixed line.
    Text(&'static [u8]),
    /// The loader's answer as an error number.
    ErrorNumber,
}

// 0x81053ed4, 0x81053fe4, 0x8105400c, 0x81053914
pub const UNKNOWN_OPTION: &[u8] = b"unknown boot option: %s\n\0";
pub const NOT_A_VALID_FILE: &[u8] = b"``%s'' is not a valid file to boot.\n\0";
pub const INVALID_BOOTFILE: &[u8] = b"invalid bootfile %s.\n\0";
pub const UNABLE_TO_LOAD_BOOTFILE: &[u8] = b"Unable to load bootfile\0";
// 0x81053f80, 0x81053f94, 0x81053fbc
pub const NO_SUCH_DEVICE: &[u8] = b"no such device.\n\0";
pub const NO_FILE_SYSTEM: &[u8] = b"no recognizable file system on device.\n\0";
pub const NO_REMOTE_SERVER: &[u8] = b"could not connect to remote server.\n\0";

/// The explanation the boot command gives for the loader's answer `rc`; `named` is set when the file
/// came from `-f`.
pub fn load_failure(rc: u32, named: bool) -> LoadFailure {
    match rc {
        LOAD_INVALID if named => LoadFailure::InvalidNamed,
        LOAD_INVALID => LoadFailure::InvalidBootfile,
        LOAD_NO_DEVICE => LoadFailure::Text(NO_SUCH_DEVICE),
        LOAD_NO_VOLUME_HEADER => LoadFailure::Text(NO_FILE_SYSTEM),
        LOAD_NO_SERVER => LoadFailure::Text(NO_REMOTE_SERVER),
        _ => LoadFailure::ErrorNumber,
    }
}

// 0x810538a4, 0x810538c8, 0x810538f0
pub const NOT_RESPONDING: &[u8] = b"\nBoot device not responding: %s.\n\0";
pub const FILE_NOT_FOUND: &[u8] = b"\nBoot file not found on device: %s.\n\0";
pub const NO_VOLUME_HEADER: &[u8] = b"\nNo volume header on device: %s.\n\0";

/// The line Start System prints for the loader's answer `rc` about the candidate; None when the answer
/// goes to the error-number text instead.
pub fn start_failure(rc: u32) -> Option<&'static [u8]> {
    match rc {
        LOAD_NO_DEVICE => Some(NOT_RESPONDING),
        LOAD_NO_FILE => Some(FILE_NOT_FOUND),
        LOAD_NO_VOLUME_HEADER => Some(NO_VOLUME_HEADER),
        _ => None,
    }
}

/// The text `ls` shows for the boot partitions: each variable's words with `;` turned into "/ ",
/// then "/ ". Stock never ends the text: the buffer keeps what an earlier, longer call left past
/// the new end, and the second variable's final space is not counted. True when the buffer starts
/// with a byte.
///
/// # Safety
/// `system` and `load` are null or zero-ended strings.
pub unsafe fn partition_text(out: &mut [u8], system: *const u8, load: *const u8) -> bool {
    let mut n = 0;
    out[0] = 0;
    for (i, text) in [system, load].into_iter().enumerate() {
        if text.is_null() {
            continue;
        }
        let mut k = 0;
        while unsafe { at(text, k) } != 0 {
            let c = unsafe { at(text, k) };
            k += 1;
            if c == SEMICOLON {
                out[n] = b'/';
                out[n + 1] = b' ';
                n += 2;
            } else {
                out[n] = c;
                n += 1;
            }
        }
        out[n] = b'/';
        n += 1;
        out[n] = b' ';
        if i == 0 {
            n += 1;
        }
    }
    out[0] != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &[u8]) -> Vec<Vec<u8>> {
        let mut cursor = text.as_ptr();
        let mut out = [0u8; 64];
        let mut v = Vec::new();
        while unsafe { next_word(&mut cursor, out.as_mut_ptr()) } {
            v.push(out[..out.iter().position(|&c| c == 0).unwrap()].to_vec());
        }
        v
    }

    #[test]
    fn words_split_at_space_and_semicolon_and_keep_quoted_runs() {
        assert_eq!(
            words(b"dksc(0,1,0);  net 'a b'c \"x;y\"\0"),
            [&b"dksc(0,1,0)"[..], b"net", b"a bc", b"x;y"]
        );
    }

    #[test]
    fn blank_text_moves_the_cursor_to_the_end_and_empties_the_word() {
        let text = b"  \0";
        let mut cursor = text.as_ptr();
        let mut out = [9u8; 4];
        assert!(!unsafe { next_word(&mut cursor, out.as_mut_ptr()) });
        assert_eq!((cursor as usize - text.as_ptr() as usize, out[0]), (2, 0));
    }

    #[test]
    fn candidates_pair_the_lists_and_repeat_the_last_word() {
        let mut c = Candidates::new();
        c.restart(b"a;b\0".as_ptr(), b"f\0".as_ptr());
        assert_eq!(unsafe { c.next() }, Some(&b"a/f"[..]));
        assert_eq!(unsafe { c.next() }, Some(&b"b/f"[..]));
        assert_eq!(unsafe { c.next() }, None);
        c.restart(b"a\0".as_ptr(), core::ptr::null());
        assert_eq!(unsafe { c.next() }, Some(&b"a/"[..]));
        c.restart(core::ptr::null(), core::ptr::null());
        assert_eq!(unsafe { c.next() }, None);
    }

    #[test]
    fn partition_text_stays_unended_over_older_bytes() {
        let mut buf = [b'x'; 32];
        assert!(unsafe { partition_text(&mut buf, b"a;b\0".as_ptr(), b"c\0".as_ptr()) });
        assert_eq!(&buf[..12], b"a/ b/ c/ xxx");
        assert!(unsafe { !partition_text(&mut buf, core::ptr::null(), core::ptr::null()) });
    }
}
