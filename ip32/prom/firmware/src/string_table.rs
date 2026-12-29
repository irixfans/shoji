//! A table of NAME=VALUE strings, 1136 bytes: 47 pointer slots (a null one
//! ends the list, at most 46 entries), string storage from offset 188, the
//! free-storage pointer at 1128 and the entry count at 1132. Strings are
//! appended; a full storage is compacted through a scratch table.

// The words are in the CPU's order: the monitor's commands and invoked programs read them as plain pointers.
use crate::libc_string_mem::ram::{console_message, lbu, lw_native as lw, sb, sw_native as sw, Scratch};
use crate::libc_string_mem::{strcat, strcpy, strlen_046cc4, strncasecmp, strncpy};

pub const STRING_TABLE_SIZE: usize = 1136;
const STORAGE: u32 = 188;
const FREE_PTR: u32 = 1128;
const COUNT: u32 = 1132;
const MAX_ENTRIES: u32 = 46;

const TOO_MANY: &[u8] = b"too many strings\n\0"; // 0x81052b20, 0x81052b54
const NO_SPACE: &[u8] = b"no space left in string table\n\0"; // 0x81052b34, 0x81052b68, 0x81052b9c
const NO_SUCH: &[u8] = b"no such string\n\0"; // 0x81052b8c

/// Empties the table.
pub fn strtab_init(t: *mut u8) {
    let t = t as u32;
    sw(t + FREE_PTR, t + STORAGE);
    sw(t + COUNT, 0);
    sw(t, 0);
}

/// Sets NAME to VALUE: drops an entry of that name (any case) and appends
/// NAME=VALUE, keeping the name's old spelling. 0, or -1 when full.
pub fn strtab_set(name: *const u8, value: *const u8, t: *mut u8) -> i32 {
    let mut buf = Scratch::<80>::new();
    let b = buf.addr();
    sb(b, 0);
    strtab_find(name, t, b as usize as *mut u8);
    let name = if lbu(b) != 0 { b as usize as *const u8 } else { name };
    strtab_add(name, value, t)
}

/// `strtab_find` without the name copy.
pub fn string_table_fn_03aaec(name: *const u8, t: *mut u8) {
    strtab_find(name, t, core::ptr::null_mut());
}

/// Removes the entry NAME= (any case). When `out` is not null and the name is
/// under 79 characters, the stored spelling of the name goes there.
pub fn strtab_find(name: *const u8, t: *mut u8, out: *mut u8) {
    let (name, t, out) = (name as u32, t as u32, out as u32);
    let len = strlen_046cc4(name as usize as *const u8);
    let mut p = t;
    while p < t + lw(t + COUNT) * 4 {
        let ent = lw(p);
        if strncasecmp(name as usize as *const u8, ent as usize as *const u8, len as i32) == 0
            && lbu(ent + len) == b'=' as u32
        {
            if out != 0 && len < 79 {
                strncpy(out as usize as *mut u8, ent as usize as *const u8, len as i32);
                sb(out + len, 0);
            }
            let mut next = lw(p + 4);
            sw(p, next);
            while next != 0 {
                next = lw(p + 8);
                p += 4;
                sw(p, next);
            }
            sw(t + COUNT, lw(t + COUNT).wrapping_sub(1));
            return;
        }
        p += 4;
    }
}

/// The whole "NAME=VALUE" string of the entry NAME= (any case), or null.
pub fn strtab_get_entry(name: *const u8, t: *const u8) -> *const u8 {
    let (name, t) = (name as u32, t as u32);
    let len = strlen_046cc4(name as usize as *const u8);
    let mut p = t;
    while p < t + lw(t + COUNT) * 4 {
        let ent = lw(p);
        if strncasecmp(ent as usize as *const u8, name as usize as *const u8, len as i32) == 0
            && lbu(ent + len) == b'=' as u32
        {
            return ent as usize as *const u8;
        }
        p += 4;
    }
    core::ptr::null()
}

/// Makes room for `need` bytes of storage (compacting once if short) and
/// returns the free pointer, or None after printing `msg`.
fn reserve(t: u32, need: u32, msg: &'static [u8]) -> Option<u32> {
    let mut cur = lw(t + FREE_PTR);
    if cur.wrapping_add(need) >= t + FREE_PTR {
        strtab_rebuild_compact(t as usize as *mut u8);
        cur = lw(t + FREE_PTR);
        if cur.wrapping_add(need) >= t + FREE_PTR {
            console_message(msg);
            return None;
        }
    }
    Some(cur)
}

/// Appends the string `s` as an entry. 0, or -1 when there are too many
/// entries or no storage left.
pub fn strtab_delete(s: *const u8, t: *mut u8) -> i32 {
    let (s, t) = (s as u32, t as u32);
    if lw(t + COUNT) >= MAX_ENTRIES {
        console_message(TOO_MANY);
        return -1;
    }
    let len = strlen_046cc4(s as usize as *const u8);
    let Some(cur) = reserve(t, len + 1, NO_SPACE) else { return -1 };
    push_slot(t, cur);
    strcpy(lw(t + FREE_PTR) as usize as *mut u8, s as usize as *const u8);
    sw(t + FREE_PTR, lw(t + FREE_PTR).wrapping_add(len + 1));
    0
}

fn push_slot(t: u32, at: u32) {
    sw(t + lw(t + COUNT) * 4, at);
    let n = lw(t + COUNT) + 1;
    sw(t + COUNT, n);
    sw(t + n * 4, 0);
}

/// Appends the entry NAME=VALUE. 0, or -1 when there are too many entries or
/// no storage left.
pub fn strtab_add(name: *const u8, value: *const u8, t: *mut u8) -> i32 {
    let (name, value, t) = (name as u32, value as u32, t as u32);
    if lw(t + COUNT) >= MAX_ENTRIES {
        console_message(TOO_MANY);
        return -1;
    }
    let total = strlen_046cc4(name as usize as *const u8) + strlen_046cc4(value as usize as *const u8) + 2;
    let Some(cur) = reserve(t, total, NO_SPACE) else { return -1 };
    push_slot(t, cur);
    strcpy(lw(t + FREE_PTR) as usize as *mut u8, name as usize as *const u8);
    // strcat of "=": the two byte stores it makes, after the name
    let eq = lw(t + FREE_PTR) + strlen_046cc4(name as usize as *const u8);
    sb(eq, b'=' as u32);
    sb(eq + 1, 0);
    strcat(lw(t + FREE_PTR) as usize as *mut u8, value as usize as *const u8);
    sw(t + FREE_PTR, lw(t + FREE_PTR).wrapping_add(total));
    0
}

/// Replaces entry number `index` with the string `s` (the old text stays in
/// the storage until the next compaction). 0, or -1.
pub fn strtab_delete_by_name(s: *const u8, index: i32, t: *mut u8) -> i32 {
    let (s, t) = (s as u32, t as u32);
    if index >= lw(t + COUNT) as i32 {
        console_message(NO_SUCH);
        return -1;
    }
    let len = strlen_046cc4(s as usize as *const u8);
    let Some(cur) = reserve(t, len + 1, NO_SPACE) else { return -1 };
    sw(t.wrapping_add((index as u32).wrapping_mul(4)), cur);
    strcpy(lw(t + FREE_PTR) as usize as *mut u8, s as usize as *const u8);
    sw(t + FREE_PTR, lw(t + FREE_PTR).wrapping_add(len + 1));
    0
}

/// Drops slot `index` by shifting the later slots down (the count is left to
/// the caller). 1 for an index outside the table, else 0.
pub fn unlisted_code_03afe4(index: i32, t: *mut u8) -> i32 {
    let t = t as u32;
    if index < 0 || index >= lw(t + COUNT) as i32 {
        return 1;
    }
    let mut p = t + (index as u32) * 4;
    let mut next = lw(p + 4);
    sw(p, next);
    while next != 0 {
        next = lw(p + 8);
        p += 4;
        sw(p, next);
    }
    0
}

/// Copies the live strings into a scratch table and back, so they sit
/// together at the start of the storage.
pub fn strtab_rebuild_compact(t: *mut u8) {
    let t = t as u32;
    let mut tmp = Scratch::<STRING_TABLE_SIZE>::new();
    let m = tmp.addr();
    strtab_init(m as usize as *mut u8);
    let mut p = t;
    while lw(p) != 0 {
        strtab_delete(lw(p) as usize as *const u8, m as usize as *mut u8);
        p += 4;
    }
    strtab_init(t as usize as *mut u8);
    let mut q = m;
    while lw(q) != 0 {
        strtab_delete(lw(q) as usize as *const u8, t as usize as *mut u8);
        q += 4;
    }
}

/// Fills `t` from a null-terminated list of strings and returns it.
pub fn strtab_from_list(list: *const *const u8, t: *mut u8) -> *mut u8 {
    strtab_init(t);
    let mut p = list as u32;
    if p != 0 {
        while lw(p) != 0 {
            strtab_delete(lw(p) as usize as *const u8, t);
            p += 4;
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libc_string_mem::ram::imp::run_vectors;

    const VECTORS: &str = include_str!("../tests/vectors/string_table.vec");

    fn p(a: u32) -> *const u8 {
        a as usize as *const u8
    }

    fn dispatch(name: &str, a: &[u32]) -> (u32, u32) {
        let t = |x: u32| x as usize as *mut u8;
        let r = match name {
            "strtab_init" => {
                strtab_init(t(a[0]));
                return (0, 0);
            }
            "strtab_set" => strtab_set(p(a[0]), p(a[1]), t(a[2])) as u32,
            "strtab_find" => {
                strtab_find(p(a[0]), t(a[1]), t(a[2]));
                return (0, 0);
            }
            "strtab_get_entry" => strtab_get_entry(p(a[0]), p(a[1])) as usize as u32,
            "strtab_delete" => strtab_delete(p(a[0]), t(a[1])) as u32,
            "strtab_add" => strtab_add(p(a[0]), p(a[1]), t(a[2])) as u32,
            "strtab_delete_by_name" => strtab_delete_by_name(p(a[0]), a[1] as i32, t(a[2])) as u32,
            "unlisted_code_03afe4" => unlisted_code_03afe4(a[0] as i32, t(a[1])) as u32,
            "strtab_rebuild_compact" => {
                strtab_rebuild_compact(t(a[0]));
                return (0, 0);
            }
            "strtab_from_list" => strtab_from_list(p(a[0]) as *const *const u8, t(a[1])) as usize as u32,
            other => panic!("{other}"),
        };
        (r, 0)
    }

    #[test]
    fn a_little_endian_cpu_reads_the_slots_and_count_as_plain_words() {
        use crate::libc_string_mem::ram::{lw_native, peek, poke, set_little_cpu};
        let (words, t) = (0x4000u32, 0x5000u32);
        crate::libc_string_mem::ram::reset();
        set_little_cpu(true);
        poke(words, b"setenv\0OSLoader\0");
        strtab_init(t as usize as *mut u8);
        assert_eq!(strtab_delete(p(words), t as usize as *mut u8), 0);
        assert_eq!(strtab_delete(p(words + 7), t as usize as *mut u8), 0);
        let read = [0, 4, 8, COUNT].map(|at| lw_native(t + at));
        set_little_cpu(false);
        assert_eq!(read, [t + STORAGE, t + STORAGE + 7, 0, 2]);
        assert_eq!(peek(read[1], 9), b"OSLoader\0");
    }

    #[test]
    fn matches_the_stock_routines() {
        assert!(run_vectors(VECTORS, &mut dispatch) > 50);
    }
}
