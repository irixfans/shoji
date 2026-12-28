//! The environment: variables live in a string table loaded from the flash
//! `env` segment at start, with defaults for the ones the segment lacks, and
//! every change that matters is written back to the segment.

use crate::flash_segment_find::find_segment;
use crate::rt::Global;

/// The env segment's place in the flash, and its body: the string pool holds
/// 940 bytes, which the save buffer matches.
const ENV_OFFSET: usize = 0x4000;
const BODY_START: usize = 0x40;
const OFF_LENGTH: usize = 12;
const BODY_BYTES: usize = 940;

/// SGI's string table: 47 null-ended entry slots, a 940-byte pool, its next free
/// byte and the entry count.
const TABLE_WORDS: usize = 0x11c;
const TABLE_POOL_OFFSET: usize = 0xbc;

/// `env_set` modes: 0 is a normal set, 1 forces read-only and password
/// variables, 2 keeps a name the segment and the default table do not know.
const MODE_FORCE: u32 = 1;
pub(crate) const MODE_KEEP_UNKNOWN: u32 = 2;
/// What `env_set` returns for a read-only variable.
const READ_ONLY: i32 = 2;

/// The classes `env_save` keeps, as bits of this mask. A class is: bit 0 keep-unknown
/// mode, 1 being deleted, 2 known name, 3 the variable being set.
const KEEP_CLASSES: u32 = 0x3230;

const MIRROR_READ_ONLY: u32 = 1;
const MIRROR_BOUND: u32 = 2;

// Variable names, 0x8104a860 to 0x8104a89c and 0x8104a8ac
const PASSWD_KEY: &[u8] = b"passwd_key\0";
const NETPASSWD_KEY: &[u8] = b"netpasswd_key\0";
const NAME_ENV: &[u8] = b"env\0";
const NAME_CPUFREQ: &[u8] = b"cpufreq\0";
const NAME_EADDR: &[u8] = b"eaddr\0";
// 0x8104a994, 0x8104a998
const SEGMENT_VERSION: &[u8] = b"v1.0\0";

// Assertion text, 0x8104a8c0 to 0x8104aa00
const FILE: &[u8] = b"env.c\0";
const ASSERT_STR: &[u8] = b"str\0";
const ASSERT_BUF: &[u8] = b"buf\0";
const ASSERT_EVN: &[u8] = b"evn\0";
const ASSERT_BODY_SIZE: &[u8] = b"sizeof(evbuf) <= bodySize(flashSeg)\0";
const ASSERT_FLASH_SEG: &[u8] = b"flashSeg\0";
const ASSERT_EMPTY_TABLE: &[u8] = b"environ_str.strcnt==0\0";

// Messages, 0x8104a93c to 0x8104aa2c
const MSG_UPDATE_FAILED: &[u8] = b"Error updating environment variables in FLASH\n\0";
const MSG_SET_FAILED_DEFAULT: &[u8] = b"Could not set environment variable %s.\n\0";
const MSG_SAVE_FAILED: &[u8] = b"Could not save environment variables in FLASH.\n\0";
const MSG_SET_FAILED_STORED: &[u8] = b"Could not set environment variable %s\n\0";
const MSG_SET_FAILED_NVRAM: &[u8] = b"Could not set NVRAM variable %s.\n\0";

/// A variable with its default; none for a name that starts unset.
pub(crate) struct Default {
    pub(crate) name: &'static [u8],
    pub(crate) value: Option<&'static [u8]>,
}

const fn var(name: &'static [u8], value: Option<&'static [u8]>) -> Default {
    Default { name, value }
}

/// SGI's 26 known names, and the ship build's `os_type` after them.
const DEFAULT_COUNT: usize = 26 + cfg!(feature = "os-type") as usize;

/// The known variable names in SGI's order, 0x810552f4.
pub(crate) static DEFAULTS: [Default; DEFAULT_COUNT] = [
    var(b"OSLoadOptions\0", None),
    var(b"SystemPartition\0", None),
    var(b"OSLoadPartition\0", None),
    var(b"OSLoader\0", None),
    var(b"OSLoadFilename\0", None),
    var(b"AutoLoad\0", Some(b"Yes\0")),
    var(b"rbaud\0", None),
    var(b"console\0", Some(b"g\0")),
    var(b"diagmode\0", None),
    var(b"diskless\0", Some(b"0\0")),
    var(b"nogfxkbd\0", None),
    var(b"keybd\0", None),
    var(b"lang\0", None),
    var(b"scsiretries\0", None),
    var(b"scsihostid\0", None),
    var(b"dbaud\0", Some(b"9600\0")),
    var(b"pagecolor\0", None),
    var(b"volume\0", Some(b"80\0")),
    var(b"sgilogo\0", Some(b"y\0")),
    var(b"nogui\0", None),
    var(b"monitor\0", Some(b"h\0")),
    var(b"passwd_key\0", None),
    var(b"netpasswd_key\0", None),
    var(b"TimeZone\0", Some(b"PST8PDT\0")),
    var(b"netaddr\0", Some(b"192.0.2.1\0")),
    var(b"crt_option\0", Some(b"1\0")),
    #[cfg(feature = "os-type")]
    var(crate::os_type::NAME, Some(crate::os_type::DEFAULT)),
];

/// What a lookup of a name with no default returns: an empty string.
pub(crate) static NO_DEFAULT: [u8; 1] = [0];

/// A variable `env_set` handles itself: read-only, or kept in an integer.
pub struct Mirror {
    name: Option<&'static [u8]>,
    var: Option<&'static Global<u32>>,
    flags: u32,
}

pub static ENV_DEBUG: Global<u32> = Global::new(0);
pub static ENV_VERBOSE: Global<u32> = Global::new(0);
pub static ENV_UDPCKSUM: Global<u32> = Global::new(0);

/// The mirror and read-only table, 0x81055438, ended by a row with no name.
static MIRRORS: [Mirror; 7] = [
    Mirror { name: Some(b"DEBUG\0"), var: Some(&ENV_DEBUG), flags: MIRROR_BOUND },
    Mirror { name: Some(b"VERBOSE\0"), var: Some(&ENV_VERBOSE), flags: MIRROR_BOUND },
    Mirror { name: Some(b"_udpcksum\0"), var: Some(&ENV_UDPCKSUM), flags: MIRROR_BOUND },
    Mirror { name: Some(b"gfx\0"), var: None, flags: MIRROR_READ_ONLY },
    Mirror { name: Some(b"cpufreq\0"), var: None, flags: MIRROR_READ_ONLY },
    Mirror { name: Some(b"eaddr\0"), var: None, flags: MIRROR_READ_ONLY },
    Mirror { name: None, var: None, flags: 0 },
];

/// The flash env segment found at start, or null.
pub static ENV_FLASH_SEG: Global<*const u8> = Global::new(core::ptr::null());
/// The mirror row `env_set` is looking at.
pub static MIRROR_CURSOR: Global<*const Mirror> = Global::new(core::ptr::null());
/// The variables' string table, and the pointer `getenv` reads it through;
/// null until the table is loaded.
pub static ENV_TABLE: Global<[u32; TABLE_WORDS]> = Global::new([0; TABLE_WORDS]);
pub static ENV_TABLE_PTR: Global<*mut u8> = Global::new(core::ptr::null_mut());
/// The eaddr variable's text, until the ID chip is read.
pub static EADDR_TEXT: Global<[u8; 18]> = Global::new(*b"ff:ff:ff:ff:ff:ff\0");

pub(crate) fn table() -> *mut u8 {
    ENV_TABLE.as_ptr().cast()
}

fn assert_fail(expr: &[u8], line: u32) -> ! {
    ext::assert_fail(expr.as_ptr(), FILE.as_ptr(), line)
}

/// Sets, replaces or (with an empty value) deletes a variable. Returns 2 for
/// a read-only variable, else the result of saving to the flash.
pub fn env_set(name: *const u8, value: *const u8, mode: u32) -> i32 {
    let empty = value.is_null() || unsafe { *value } == 0;
    if empty
        && (ext::strcmp(name, PASSWD_KEY.as_ptr()) == 0 || ext::strcmp(name, NETPASSWD_KEY.as_ptr()) == 0)
        && mode == 0
    {
        return 0;
    }
    *MIRROR_CURSOR.get() = &MIRRORS[0];
    loop {
        let m = unsafe { &**MIRROR_CURSOR.get() };
        let Some(mirror_name) = m.name else { break };
        if ext::strcasecmp(name, mirror_name.as_ptr()) == 0 {
            if mode != MODE_FORCE && m.flags & MIRROR_READ_ONLY != 0 {
                return READ_ONLY;
            }
            if m.flags & MIRROR_BOUND != 0 {
                let bound = m.var.map_or(core::ptr::null_mut(), Global::as_ptr);
                if empty {
                    unsafe { *bound = 0 };
                } else {
                    ext::strtoul_base(value, bound);
                }
                *MIRROR_CURSOR.get() = m;
            }
            break;
        }
        *MIRROR_CURSOR.get() = unsafe { (*MIRROR_CURSOR.get()).add(1) };
    }
    if empty {
        ext::strtab_remove(name, table());
    } else {
        ext::strtab_set(name, value, table());
    }
    env_save(empty, name, value, mode)
}

/// Sets every default, then creates the env segment from the table and uses it.
pub fn env_apply_defaults_and_create() {
    for d in DEFAULTS.iter() {
        if let Some(value) = d.value {
            if setenv_force(d.name.as_ptr(), value.as_ptr()) != 0 {
                ext::print1(MSG_SET_FAILED_DEFAULT.as_ptr(), d.name.as_ptr());
            }
        }
    }
    let area = ext::flash_area();
    let at = area.start + ENV_OFFSET;
    let pool = unsafe { table().add(TABLE_POOL_OFFSET) };
    if ext::flash_create_segment(area, at, NAME_ENV.as_ptr(), SEGMENT_VERSION.as_ptr(), pool, BODY_BYTES as u32) == 0 {
        *ENV_FLASH_SEG.get() = at as *const u8;
    } else {
        ext::print(MSG_SAVE_FAILED.as_ptr());
    }
}

/// Loads the segment's variables, then the defaults it lacked, with the segment
/// pointer cleared so none of it rewrites the flash.
pub fn env_load_from_flash() {
    let seg = *ENV_FLASH_SEG.get();
    if seg.is_null() {
        assert_fail(ASSERT_FLASH_SEG, 512);
    }
    if ext::strtab_count(table()) != 0 {
        assert_fail(ASSERT_EMPTY_TABLE, 513);
    }
    *ENV_FLASH_SEG.get() = core::ptr::null();
    let mut name = [0u8; 72];
    let mut entry = unsafe { seg.add(BODY_START) };
    while unsafe { *entry } != 0 {
        let value = env_name_match(entry, name.as_mut_ptr());
        if env_set(name.as_ptr(), value, 0) != 0 {
            ext::print1(MSG_SET_FAILED_STORED.as_ptr(), entry);
        }
        entry = unsafe { entry.add(ext::strlen(entry) as usize + 1) };
    }
    *ENV_FLASH_SEG.get() = seg;
    for d in DEFAULTS.iter() {
        if ext::strtab_get_entry(d.name.as_ptr(), table()).is_null() {
            if let Some(value) = d.value {
                if setenv_force(d.name.as_ptr(), value.as_ptr()) != 0 {
                    ext::print1(MSG_SET_FAILED_NVRAM.as_ptr(), d.name.as_ptr());
                }
            }
        }
    }
}

/// Loads the environment: from the flash segment when it has variables, else
/// from the defaults, which also creates the segment. Then sets cpufreq and
/// eaddr from the CPU measurement and the ID chip.
pub fn env_init() {
    ext::strtab_init(table());
    let seg = find_segment(ext::flash_area(), NAME_ENV.as_ptr(), core::ptr::null());
    *ENV_FLASH_SEG.get() = seg;
    if seg.is_null() || unsafe { *seg.add(BODY_START) } == 0 {
        env_apply_defaults_and_create();
    } else {
        env_load_from_flash();
    }
    *ENV_TABLE_PTR.get() = table();
    ext::select_console(0);
    let mhz = ext::cpufreq_string();
    if !mhz.is_null() {
        setenv_force(NAME_CPUFREQ.as_ptr(), mhz);
    }
    let eaddr = EADDR_TEXT.as_ptr().cast::<u8>();
    ext::eaddr_to_string(eaddr);
    setenv_force(NAME_EADDR.as_ptr(), eaddr);
}

/// The pointer just past the first `=` of `entry`.
pub fn env_find_equals(entry: *const u8) -> *const u8 {
    if entry.is_null() {
        assert_fail(ASSERT_STR, 263);
    }
    let mut p = entry;
    while unsafe { *p } != b'=' {
        p = unsafe { p.add(1) };
    }
    unsafe { p.add(1) }
}

/// Copies the name part of `entry` (up to `=` or the end) to `name_out` and
/// returns the pointer past the `=`, or null when there is none.
pub fn env_name_match(entry: *const u8, name_out: *mut u8) -> *const u8 {
    if entry.is_null() {
        assert_fail(ASSERT_STR, 280);
    }
    if name_out.is_null() {
        assert_fail(ASSERT_BUF, 281);
    }
    let (mut src, mut dst) = (entry, name_out);
    unsafe {
        while *src != 0 && *src != b'=' {
            *dst = *src;
            src = src.add(1);
            dst = dst.add(1);
        }
        *dst = 0;
        if *src == b'=' { src.add(1) } else { core::ptr::null() }
    }
}

/// The value of `name`: the stored text when the flash body has it, else the
/// default (an empty string for a known name with none), else null.
pub fn env_lookup(name: *const u8) -> *const u8 {
    if name.is_null() {
        assert_fail(ASSERT_EVN, 305);
    }
    let len = ext::strlen(name) as usize;
    let seg = *ENV_FLASH_SEG.get();
    if !seg.is_null() {
        let mut p = unsafe { seg.add(BODY_START) };
        while unsafe { *p } != 0 {
            if ext::strncasecmp(name, p, len as u32) == 0 && unsafe { *p.add(len) } == b'=' {
                return unsafe { p.add(len + 1) };
            }
            p = unsafe { p.add(ext::strlen(p) as usize + 1) };
        }
    }
    for d in DEFAULTS.iter() {
        if ext::strcasecmp(d.name.as_ptr(), name) == 0 {
            return d.value.unwrap_or(&NO_DEFAULT).as_ptr();
        }
    }
    core::ptr::null()
}

/// Whether the variable named by `entry` (NAME or NAME=VALUE) is known.
pub fn env_is_defined(entry: *const u8) -> bool {
    let mut name = [0u8; 64];
    env_name_match(entry, name.as_mut_ptr());
    !env_lookup(name.as_ptr()).is_null()
}

/// Rewrites the flash segment with the known variables and the one just set;
/// nothing happens without a segment or when the value is what a lookup gives.
pub fn env_save(deleting: bool, name: *const u8, value: *const u8, mode: u32) -> i32 {
    let name_len = ext::strlen(name) as usize;
    let seg = *ENV_FLASH_SEG.get();
    if seg.is_null() {
        return 0;
    }
    let length = unsafe { u32::from_be(seg.add(OFF_LENGTH).cast::<u32>().read()) } as usize;
    if length.wrapping_sub(BODY_START) < BODY_BYTES {
        assert_fail(ASSERT_BODY_SIZE, 374);
    }
    let existing = env_lookup(name);
    if existing.is_null() {
        if mode != MODE_KEEP_UNKNOWN {
            return 0;
        }
    } else if ext::strcmp(value, existing) == 0 {
        return 0;
    }
    let mut body = [0u32; BODY_BYTES / 4];
    let start = body.as_mut_ptr().cast::<u8>();
    let mut at = start;
    let mut i = 0;
    while i < ext::strtab_count(table()) {
        let entry = ext::strtab_entry(table(), i);
        let mut class = u32::from(mode == MODE_KEEP_UNKNOWN);
        if ext::strncasecmp(entry, name, name_len as u32) == 0 && deleting {
            class |= 2;
        }
        if env_is_defined(entry) {
            class |= 4;
        }
        if ext::strncasecmp(entry, name, name_len as u32) == 0 && unsafe { *entry.add(name_len) } == b'=' {
            class |= 8;
        }
        if (KEEP_CLASSES >> class) & 1 != 0 {
            ext::strcpy(at, entry);
            at = unsafe { at.add(ext::strlen(entry) as usize + 1) };
            unsafe { *at = 0 };
        }
        i += 1;
    }
    let status = ext::flash_update_segment(ext::flash_area(), seg, start);
    if status != 0 {
        ext::print(MSG_UPDATE_FAILED.as_ptr());
    }
    status
}

/// `env_set` in normal mode.
pub fn setenv_normal(name: *const u8, value: *const u8) -> i32 {
    env_set(name, value, 0)
}

/// `env_set` forcing read-only and password variables.
pub fn setenv_force(name: *const u8, value: *const u8) -> i32 {
    env_set(name, value, MODE_FORCE)
}

/// The value of `name` from the loaded table, or null.
pub fn getenv(name: *const u8) -> *const u8 {
    let tab = *ENV_TABLE_PTR.get();
    if tab.is_null() {
        return core::ptr::null();
    }
    let mut i = 0;
    loop {
        let entry = ext::strtab_entry(tab, i);
        if entry.is_null() {
            return entry;
        }
        i += 1;
        let value = env_entry_compare(name, entry);
        if !value.is_null() {
            return value;
        }
    }
}

/// Compares `name` with the start of `entry`, ignoring case. When the name
/// ends where the entry has `=`, returns the pointer past it; else null.
pub fn env_entry_compare(name: *const u8, entry: *const u8) -> *const u8 {
    let up = |p: *const u8| ext::to_upper_via_table(u32::from(unsafe { *p }));
    let (mut n, mut e) = (name, entry);
    let mut c1 = up(n);
    let mut c2 = up(e);
    e = unsafe { e.add(1) };
    while c1 == c2 {
        let ch = unsafe { *n };
        if ch == b'=' || ch == 0 {
            return e;
        }
        n = unsafe { n.add(1) };
        c1 = up(n);
        c2 = up(e);
        e = unsafe { e.add(1) };
    }
    if unsafe { *n } == 0 && unsafe { *e.sub(1) } == b'=' { e } else { core::ptr::null() }
}

#[cfg(not(test))]
pub(crate) mod ext {
    pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) -> ! {
        crate::assert_panic::assert_fail(expr, file, line);
        crate::halt()
    }
    pub use crate::console_open::select_console;
    pub use crate::cpu_clock::cpufreq_string;
    pub use crate::ds2502_onewire::eaddr_to_string;
    pub use crate::libc_string_mem::{strcasecmp, strcmp, strcpy, strlen_046cc4 as strlen};
    pub use crate::libc_strtol::strtoul_base;
    pub use crate::string_table::{strtab_get_entry, strtab_init, strtab_set};

    pub fn strncasecmp(a: *const u8, b: *const u8, n: u32) -> i32 {
        crate::libc_string_mem::strncasecmp(a, b, n as i32)
    }

    pub fn to_upper_via_table(c: u32) -> u32 {
        crate::libc_string_mem::to_upper_via_table(c as i32) as u32
    }

    /// SGI's table-removal routine, which the module map names `strtab_get`.
    pub fn strtab_remove(name: *const u8, t: *mut u8) {
        crate::string_table::string_table_fn_03aaec(name, t)
    }

    /// Create a flash segment (0x810394d0).
    pub fn flash_create_segment(
        area: &crate::flash_segment_find::FlashArea,
        at: usize,
        name: *const u8,
        version: *const u8,
        pool: *mut u8,
        length: u32,
    ) -> i32 {
        crate::flash_write::create_segment(area, at, name, version, pool, length) as i32
    }

    /// Rewrite a flash segment's body (0x810396f0).
    pub fn flash_update_segment(area: &crate::flash_segment_find::FlashArea, seg: *const u8, body: *const u8) -> i32 {
        crate::flash_write::update_segment(area, seg, body) as i32
    }

    use crate::flash_segment_find::{FLASH_AREA, FlashArea};

    /// The entry count is the last word of the table.
    const TABLE_COUNT_WORD: usize = 0x11b;

    pub fn flash_area() -> &'static FlashArea {
        &FLASH_AREA
    }

    /// The entry count and the `i`th entry of a string table, read from its words.
    pub fn strtab_count(tab: *mut u8) -> u32 {
        crate::be::Be::be(unsafe { tab.cast::<u32>().add(TABLE_COUNT_WORD).read() })
    }

    pub fn strtab_entry(tab: *mut u8, i: u32) -> *const u8 {
        crate::be::Be::be(unsafe { tab.cast::<u32>().add(i as usize).read() }) as *const u8
    }

    pub fn print(fmt: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt) };
    }

    pub fn print1(fmt: *const u8, arg: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt, arg) };
    }
}

#[cfg(test)]
pub(crate) mod ext {
    use crate::flash_segment_find::tests::{Flash, env_segment};
    use crate::flash_segment_find::FlashArea;
    use std::cell::RefCell;

    /// Everything the environment asks of the rest of the firmware, and a
    /// string table that keeps its entries in a list.
    #[derive(Default)]
    pub struct World {
        /// The result the flash writer gives.
        pub flash_rc: i32,
        pub flash: Option<Box<Flash>>,
        pub entries: Vec<Vec<u8>>,
        pub created: Vec<(usize, Vec<String>)>,
        pub updated: Vec<Vec<u8>>,
        pub printed: Vec<String>,
        pub consoles: u32,
    }

    thread_local!(pub static WORLD: RefCell<World> = RefCell::new(World::default()));

    fn text(p: *const u8) -> String {
        unsafe { core::ffi::CStr::from_ptr(p.cast()) }.to_str().unwrap().to_string()
    }

    pub fn assert_fail(expr: *const u8, _file: *const u8, line: u32) -> ! {
        panic!("{} at env.c:{line}", text(expr))
    }
    pub fn select_console(_a: u32) {
        WORLD.with(|w| w.borrow_mut().consoles += 1);
    }
    pub fn cpufreq_string() -> *const u8 {
        b"180\0".as_ptr()
    }
    pub fn eaddr_to_string(buf: *mut u8) {
        unsafe { core::ptr::copy_nonoverlapping(b"08:00:69:e1:02:a0".as_ptr(), buf, 17) };
    }
    pub fn flash_area() -> &'static FlashArea {
        WORLD.with(|w| {
            let w = w.borrow();
            let start = w.flash.as_ref().unwrap().0.as_ptr() as usize;
            Box::leak(Box::new(FlashArea::new(start, start + 0x8000, 0x100, 0x8000)))
        })
    }
    pub fn flash_create_segment(
        area: &FlashArea,
        at: usize,
        _name: *const u8,
        _version: *const u8,
        _pool: *mut u8,
        len: u32,
    ) -> i32 {
        assert_eq!(len, 940);
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            let all: Vec<String> =
                w.entries.iter().map(|e| String::from_utf8_lossy(&e[..e.len() - 1]).to_string()).collect();
            let seg = env_segment(&all.iter().map(String::as_str).collect::<Vec<_>>());
            let off = at - area.start;
            w.flash.as_mut().unwrap().0[off..off + seg.len()].copy_from_slice(&seg);
            w.created.push((off, all));
        });
        0
    }
    pub fn flash_update_segment(_area: &FlashArea, _seg: *const u8, body: *const u8) -> i32 {
        let body = unsafe { core::slice::from_raw_parts(body, 940) }.to_vec();
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.updated.push(body);
            w.flash_rc
        })
    }
    pub fn print(fmt: *const u8) {
        WORLD.with(|w| w.borrow_mut().printed.push(text(fmt)));
    }
    pub fn print1(fmt: *const u8, arg: *const u8) {
        WORLD.with(|w| w.borrow_mut().printed.push(format!("{}{}", text(fmt), text(arg))));
    }

    pub fn strlen(s: *const u8) -> u32 {
        text(s).len() as u32
    }
    pub fn strcmp(a: *const u8, b: *const u8) -> i32 {
        text(a).cmp(&text(b)) as i32
    }
    pub fn strcasecmp(a: *const u8, b: *const u8) -> i32 {
        text(a).to_lowercase().cmp(&text(b).to_lowercase()) as i32
    }
    pub fn strncasecmp(a: *const u8, b: *const u8, n: u32) -> i32 {
        let cut = |s: String| s.to_lowercase().chars().take(n as usize).collect::<String>();
        cut(text(a)).cmp(&cut(text(b))) as i32
    }
    pub fn strcpy(dst: *mut u8, src: *const u8) {
        let n = strlen(src) as usize + 1;
        unsafe { core::ptr::copy_nonoverlapping(src, dst, n) };
    }
    pub fn to_upper_via_table(c: u32) -> u32 {
        u32::from((c as u8).to_ascii_uppercase())
    }
    pub fn strtoul_base(s: *const u8, out: *mut u32) -> *const u8 {
        let t = text(s);
        let v = match t.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16),
            None => t.parse(),
        };
        unsafe { *out = v.unwrap_or(0) };
        s
    }

    fn find(entries: &[Vec<u8>], name: &str) -> Option<usize> {
        entries.iter().position(|e| {
            let e = String::from_utf8_lossy(e);
            e.len() > name.len() && e[..name.len()].eq_ignore_ascii_case(name) && e.as_bytes()[name.len()] == b'='
        })
    }
    /// Mirrors the entries into the pool bytes, which resetenv writes to the flash.
    fn sync_pool(entries: &[Vec<u8>]) {
        let pool = unsafe { super::table().add(188) };
        unsafe { core::ptr::write_bytes(pool, 0, 940) };
        let mut at = 0;
        for e in entries {
            unsafe { core::ptr::copy_nonoverlapping(e.as_ptr(), pool.add(at), e.len()) };
            at += e.len();
        }
    }
    pub fn strtab_init(_t: *mut u8) {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.entries.clear();
            sync_pool(&w.entries);
        });
    }
    pub fn strtab_remove(name: *const u8, _t: *mut u8) {
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            if let Some(i) = find(&w.entries, &text(name)) {
                w.entries.remove(i);
            }
            sync_pool(&w.entries);
        });
    }
    pub fn strtab_set(name: *const u8, value: *const u8, t: *mut u8) {
        // A replaced entry keeps the spelling of its old name.
        let old = WORLD.with(|w| {
            let w = w.borrow();
            find(&w.entries, &text(name)).map(|i| String::from_utf8_lossy(&w.entries[i][..text(name).len()]).to_string())
        });
        strtab_remove(name, t);
        let entry = format!("{}={}\0", old.unwrap_or_else(|| text(name)), text(value)).into_bytes();
        WORLD.with(|w| {
            let mut w = w.borrow_mut();
            w.entries.push(entry);
            sync_pool(&w.entries);
        });
    }
    pub fn strtab_get_entry(name: *const u8, _t: *mut u8) -> *const u8 {
        WORLD.with(|w| {
            let w = w.borrow();
            find(&w.entries, &text(name)).map_or(core::ptr::null(), |i| w.entries[i].as_ptr())
        })
    }
    pub fn strtab_count(_t: *mut u8) -> u32 {
        WORLD.with(|w| w.borrow().entries.len() as u32)
    }
    pub fn strtab_entry(_t: *mut u8, i: u32) -> *const u8 {
        WORLD.with(|w| w.borrow().entries.get(i as usize).map_or(core::ptr::null(), |e| e.as_ptr()))
    }
}

#[cfg(test)]
#[cfg_attr(feature = "os-type", allow(dead_code))]
pub(crate) mod tests {
    use super::ext::*;
    use super::*;
    use crate::flash_segment_find::tests::{Flash, env_segment};

    use crate::signals::TEST_LOCK as LOCK;

    /// The variables tools/pack/pack.py writes for `--env console=d --env AutoLoad=No`.
    const SEEDED: [&str; 10] = [
        "AutoLoad=No", "console=d", "diskless=0", "dbaud=9600", "volume=80", "sgilogo=y", "monitor=h",
        "TimeZone=PST8PDT", "netaddr=192.0.2.1", "crt_option=1",
    ];

    /// Resets the statics and puts `segment` (or erased flash) at 0x4000 of a 0x8000-byte flash.
    fn boot(segment: Option<Vec<u8>>) {
        let mut flash = Box::new(Flash([0xff; 0x8000]));
        if let Some(seg) = segment {
            flash.0[0x4000..0x4000 + seg.len()].copy_from_slice(&seg);
        }
        WORLD.with(|w| *w.borrow_mut() = World { flash: Some(flash), ..World::default() });
        *ENV_FLASH_SEG.get() = core::ptr::null();
        *ENV_TABLE_PTR.get() = core::ptr::null_mut();
        for v in [&ENV_DEBUG, &ENV_VERBOSE, &ENV_UDPCKSUM] {
            *v.get() = 0;
        }
        env_init();
    }

    fn get(name: &str) -> Option<String> {
        let n = format!("{name}\0");
        let p = getenv(n.as_ptr());
        (!p.is_null()).then(|| unsafe { core::ffi::CStr::from_ptr(p.cast()) }.to_str().unwrap().to_string())
    }

    fn set(name: &str, value: &str, mode: u32) -> i32 {
        env_set(format!("{name}\0").as_ptr(), format!("{value}\0").as_ptr(), mode)
    }

    fn entries() -> Vec<String> {
        WORLD.with(|w| w.borrow().entries.iter().map(|e| String::from_utf8_lossy(&e[..e.len() - 1]).to_string()).collect())
    }

    #[cfg(not(feature = "os-type"))]
    #[test]
    fn a_seeded_segment_loads_without_touching_the_flash() {
        let _g = LOCK.lock().unwrap();
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(get("console").as_deref(), Some("d"));
        assert_eq!(get("AutoLoad").as_deref(), Some("No"));
        assert_eq!(get("cpufreq").as_deref(), Some("180"));
        assert_eq!(get("eaddr").as_deref(), Some("08:00:69:e1:02:a0"));
        assert_eq!(get("OSLoader"), None);
        let e = entries();
        assert_eq!(e[..10], SEEDED);
        assert_eq!(e[10..], ["cpufreq=180", "eaddr=08:00:69:e1:02:a0"]);
        WORLD.with(|w| {
            let w = w.borrow();
            assert!(w.created.is_empty() && w.updated.is_empty() && w.printed.is_empty());
            assert_eq!(w.consoles, 1);
        });
    }

    #[cfg(not(feature = "os-type"))]
    #[test]
    fn missing_or_empty_segments_get_the_defaults_in_table_order() {
        let _g = LOCK.lock().unwrap();
        for segment in [None, Some(env_segment(&[]))] {
            boot(segment);
            WORLD.with(|w| {
                let w = w.borrow();
                assert_eq!(w.created.len(), 1);
                let (at, all) = &w.created[0];
                assert_eq!(*at, 0x4000);
                assert_eq!(all[0], "AutoLoad=Yes");
                assert_eq!(all[9], "crt_option=1");
                assert_eq!(all.len(), 10);
            });
            assert_eq!(get("console").as_deref(), Some("g"));
        }
    }

    #[test]
    fn a_changed_variable_moves_to_the_end_and_unknown_ones_are_not_saved() {
        let _g = LOCK.lock().unwrap();
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(set("console", "g", 0), 0);
        assert_eq!(set("mystery", "1", 0), 0);
        WORLD.with(|w| {
            let w = w.borrow();
            assert_eq!(w.updated.len(), 1);
            let body = &w.updated[0];
            let saved: Vec<&[u8]> = body.split(|&b| b == 0).take_while(|s| !s.is_empty()).collect();
            let saved: Vec<String> = saved.iter().map(|s| String::from_utf8_lossy(s).to_string()).collect();
            assert_eq!(saved[0], "AutoLoad=No");
            assert_eq!(saved.last().unwrap(), "console=g");
            assert_eq!(saved.len(), 10 + usize::from(cfg!(feature = "os-type")));
        });
        assert_eq!(get("mystery").as_deref(), Some("1"));
    }

    #[test]
    fn setting_the_stored_value_again_writes_nothing() {
        let _g = LOCK.lock().unwrap();
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(set("console", "d", 0), 0);
        assert_eq!(set("diskless", "0", 0), 0);
        WORLD.with(|w| assert!(w.borrow().updated.is_empty()));
    }

    #[test]
    fn read_only_and_bound_variables() {
        let _g = LOCK.lock().unwrap();
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(set("cpufreq", "1", 0), 2);
        assert_eq!(get("cpufreq").as_deref(), Some("180"));
        assert_eq!(set("EADDR", "x", 1), 0);
        assert_eq!(set("DEBUG", "0x10", 0), 0);
        assert_eq!(*ENV_DEBUG.get(), 16);
        assert_eq!(set("debug", "", 0), 0);
        assert_eq!(*ENV_DEBUG.get(), 0);
    }

    #[test]
    fn passwords_are_only_deleted_when_forced() {
        let _g = LOCK.lock().unwrap();
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(set("passwd_key", "abc", 0), 0);
        assert_eq!(get("passwd_key").as_deref(), Some("abc"));
        set("passwd_key", "", 0);
        assert_eq!(get("passwd_key").as_deref(), Some("abc"));
        set("passwd_key", "", 1);
        assert_eq!(get("passwd_key"), None);
    }

    #[test]
    fn names_match_without_case_and_up_to_the_equals_sign() {
        let _g = LOCK.lock().unwrap();
        let cmp = |n: &str, e: &str| {
            let (n, e) = (format!("{n}\0"), format!("{e}\0"));
            let p = env_entry_compare(n.as_ptr(), e.as_ptr());
            (!p.is_null()).then(|| p as usize - e.as_ptr() as usize)
        };
        assert_eq!(cmp("console", "CONSOLE=d"), Some(8));
        assert_eq!(cmp("console", "consoles=d"), None);
        assert_eq!(cmp("console", "conso"), None);
        assert_eq!(cmp("console=", "console=d"), Some(8));
    }

    /// The ship build's `os_type` row: irix by default, kept across a save, back to irix when unset.
    #[cfg(feature = "os-type")]
    #[test]
    fn os_type_is_a_known_row_that_defaults_to_irix_and_survives_a_save() {
        let _g = LOCK.lock().unwrap();
        boot(None);
        assert_eq!(get("os_type").as_deref(), Some("irix"));
        WORLD.with(|w| assert_eq!(w.borrow().created[0].1.last().unwrap(), "os_type=irix"));
        boot(Some(env_segment(&SEEDED)));
        assert_eq!(get("OS_TYPE").as_deref(), Some("irix"));
        assert_eq!(set("os_type", "nt", 0), 0);
        assert_eq!(set("console", "g", 0), 0);
        WORLD.with(|w| {
            let w = w.borrow();
            let saved: Vec<String> = w.updated[1].split(|&b| b == 0).take_while(|s| !s.is_empty()).map(|s| String::from_utf8_lossy(s).to_string()).collect();
            assert!(saved.contains(&"os_type=nt".to_string()), "{saved:?}");
        });
        assert_eq!(set("os_type", "", 0), 0);
        assert_eq!(get("os_type"), None);
        assert_eq!(unsafe { core::ffi::CStr::from_ptr(env_lookup(b"os_type\0".as_ptr()).cast()) }.to_str().unwrap(), "irix");
    }

    #[test]
    fn keep_classes_keep_known_names_and_the_one_being_set() {
        let kept: Vec<u32> = (0..16).filter(|c| (KEEP_CLASSES >> c) & 1 != 0).collect();
        assert_eq!(kept, [4, 5, 9, 12, 13]);
    }
}
