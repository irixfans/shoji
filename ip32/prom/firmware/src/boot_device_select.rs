//! Install device selection: the ARCS path of a tape drive, CD-ROM drive or network adapter in the configuration
//! tree, and the question that asks which of several to use.

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::boot_device_select_regs::*;
use crate::config_tree_core::{
    find_component_by_class, GetChild, GetParent, CLASS_SEARCH_COUNT, CLASS_SEARCH_RESULTS, TYPE,
};
use crate::rt::Global;
use sys::*;

// Messages, with the stock address of the first copy.
// 0x81053b88, 0x81053b98, 0x81053ba0, 0x81053bac, 0x81053bb8, 0x81053bbc
const PARTITION_8: &[u8] = b"partition(8)\0";
const BOOTP: &[u8] = b"bootp()\0";
const NAME_HOST: &[u8] = b"netinsthost\0";
const NAME_FILE: &[u8] = b"netinstfile\0";
const COLON: &[u8] = b":\0";
const MSG_TOO_MANY: &[u8] = b"warning: too many tape/CD drives present.\nwarning: only %d supported.\n\0";
// 0x81053c04, 0x81053c28, 0x81053c34, 0x81053c3c, 0x81053c44, 0x81053c4c, 0x81053c50, 0x81053c70
const MSG_SELECT: &[u8] = b"Select device for installation: \n\0";
const MSG_LINE: &[u8] = b"%d - %s %s\n\0";
const KIND_CD_ROM: &[u8] = b"CD-ROM\0";
const KIND_TAPE: &[u8] = b"tape\0";
const MSG_WHICH: &[u8] = b"which? \0";
const MSG_NEWLINE: &[u8] = b"\n\0";
const MSG_NOT_VALID: &[u8] = b"%d is not a valid selection\n\0";
const MSG_BETWEEN: &[u8] = b"Please enter a number between 1 and %d.\n\0";

/// Whether the last node `drive_path` described is, or sits under, a CD-ROM. Nothing reads it.
pub static LAST_PATH_IS_CD_ROM: Global<u32> = Global::new(0);

/// The path of the drive `node`: its place in the tree, then `partition(8)` for a CD-ROM and, for a network adapter,
/// `bootp()` followed by `netinsthost` and `:netinstfile` when those variables are set. The text is built in the
/// inventory's path buffer, which the returned address names.
#[inline(never)]
pub fn drive_path(node: u32) -> u32 {
    let path = hinv_path(node);
    let kind = r32(node + TYPE);
    let cd_rom = kind == TYPE_CD_ROM || r32(GetParent(node) + TYPE) == TYPE_CD_ROM;
    *LAST_PATH_IS_CD_ROM.get() = u32::from(cd_rom);
    if cd_rom {
        strcat(path, static_addr(PARTITION_8));
    }
    if kind == TYPE_NETWORK {
        strcat(path, static_addr(BOOTP));
        let host = getenv(NAME_HOST);
        if host != 0 {
            strcat(path, host);
            let file = getenv(NAME_FILE);
            if file != 0 {
                strcat(path, static_addr(COLON));
                strcat(path, file);
            }
        }
    }
    path
}

/// Find the tape and CD-ROM drives of the tree and pick one: the only one, or the one the user names with a single
/// digit. Returns its path, 0 when the tree has none.
#[inline(never)]
pub fn choose_install_drive() -> u32 {
    *CLASS_SEARCH_COUNT.get() = 0;
    CLASS_SEARCH_RESULTS.get().fill(0);
    find_component_by_class(GetChild(0));
    if *CLASS_SEARCH_COUNT.get() as i32 >= MAX_DRIVES {
        printf1(MSG_TOO_MANY, MAX_DRIVES as u32);
    }
    let count = *CLASS_SEARCH_COUNT.get() as i32;
    if count == 1 {
        return drive_path(CLASS_SEARCH_RESULTS.get()[0]);
    }
    if count < 2 {
        return 0;
    }
    with_stack_words::<BUFFER_WORDS, _>(|line| {
        let word = line + LINE_BYTES;
        loop {
            printf0(MSG_SELECT);
            // Stock walks `count` entries even past the 16 the table holds; here the kept ones.
            for (i, &drive) in CLASS_SEARCH_RESULTS.get().iter().enumerate().take(count as usize) {
                let kind = if r32(GetParent(drive) + TYPE) == TYPE_CD_ROM { KIND_CD_ROM } else { KIND_TAPE };
                let path = hinv_path(drive);
                printf3(MSG_LINE, i as u32 + 1, static_addr(kind), path);
            }
            printf0(MSG_WHICH);
            read_line(line);
            printf0(MSG_NEWLINE);
            // Exactly one word, of one character.
            if split_words(line, word) != 1 || r8(word + 1) != 0 {
                continue;
            }
            // Stock runs a digit-accumulating loop over the word; with one character it runs once.
            let first = r8(word);
            let chosen = match first {
                0 | 0x0a => Some(0),
                0x30..=0x39 => Some((first - 0x30) as i32),
                _ => None,
            };
            if let Some(n) = chosen {
                if n > 0 && count >= n {
                    return drive_path(CLASS_SEARCH_RESULTS.get()[n as usize - 1]);
                }
                printf1(MSG_NOT_VALID, n as u32);
            }
            printf1(MSG_BETWEEN, count as u32);
        }
    })
}
