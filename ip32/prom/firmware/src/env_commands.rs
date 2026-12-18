//! The environment monitor commands: printenv, setenv, unsetenv and resetenv.
//! Each takes the monitor's argc and argv and works on the store in env_core.

use crate::env_core::{
    DEFAULTS, EADDR_TEXT, NO_DEFAULT, ENV_FLASH_SEG, env_find_equals, env_name_match, env_set, ext, setenv_force, setenv_normal,
    table,
};

const PASSWD_KEY: &[u8] = b"passwd_key\0";
const NETPASSWD_KEY: &[u8] = b"netpasswd_key\0";
const CPUFREQ: &[u8] = b"cpufreq\0";
const EADDR: &[u8] = b"eaddr\0";
const DBAUD: &[u8] = b"dbaud\0";
const RBAUD: &[u8] = b"rbaud\0";
const SERIAL0: &[u8] = b"serial(0)\0";
const SERIAL1: &[u8] = b"serial(1)\0";
const FLAG_FORCE: &[u8] = b"-f\0";
const FLAG_PROTECT: &[u8] = b"-p\0";
const EMPTY: &[u8] = b"\0";

const FMT_VALUE: &[u8] = b"%s\n\0";
const FMT_READ_ONLY: &[u8] = b"Environment variable \"%s\" is informative only and cannot be changed.\n\0";
const FMT_NVRAM: &[u8] =
    b"Error writing \"%s\" to the non-volatile RAM.\nVariable \"%s\" is not saved in the permanent environment.\n\0";
const FMT_FLASH: &[u8] = b"Error updating environment variables in FLASH\n\0";
const FMT_SET_NVRAM: &[u8] = b"Could not set NVRAM variable %s.\n\0";

/// setenv's `env_set` result for a read-only variable.
const READ_ONLY: i32 = 2;
/// setenv's mode for the `-p` flag; `-f` and no flag both use mode 0 (see the spec).
const MODE_PROTECT: u32 = 2;
/// ARCS open mode for a serial port (read and write), and the ioctl that sets its speed.
const OPEN_READ_WRITE: u32 = 2;
const IOCTL_SPEED: u32 = 0x7404;

/// The pool of the string table starts 188 bytes in; resetenv clears its unused tail.
const POOL_OFFSET: usize = 188;
const POOL_CLEAR_FROM: usize = 192;
const POOL_CLEAR_TO: usize = 1128;

/// The frame buffers resetenv saves the password keys into: passwd_key 48 bytes, netpasswd_key 20.
const PASSWD_BUF: usize = 48;
const NETPASSWD_BUF: usize = 20;
/// printenv's name buffer.
const NAME_BUF: usize = 64;

fn arg(argv: *mut *mut u8, i: usize) -> *const u8 {
    unsafe { *argv.add(i) as *const u8 }
}

fn same(a: *const u8, b: &[u8]) -> bool {
    ext::strcmp(a, b.as_ptr()) == 0
}

fn same_case_blind(a: *const u8, b: &[u8]) -> bool {
    ext::strcasecmp(a, b.as_ptr()) == 0
}

/// printenv with no names: every variable but passwd_key, in table order. (netpasswd_key is shown.)
fn print_all() {
    let count = ext::strtab_count(table());
    for i in 0..count {
        let entry = ext::strtab_entry(table(), i);
        let mut name = [0u8; NAME_BUF];
        env_name_match(entry, name.as_mut_ptr());
        if same(name.as_ptr(), PASSWD_KEY) {
            continue;
        }
        outside::print1(FMT_VALUE, entry);
    }
}

/// printenv NAME: prints the variable unless it is one of the password keys.
fn print_named(name: *const u8) {
    if same(name, PASSWD_KEY) || same(name, NETPASSWD_KEY) {
        return;
    }
    let entry = ext::strtab_get_entry(name, table());
    if !entry.is_null() {
        outside::print1(FMT_VALUE, entry);
    }
}

pub fn printenv_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if argc == 1 {
        print_all();
    } else {
        for i in 1..argc as usize {
            print_named(arg(argv, i));
        }
    }
    0
}

/// Prints the message for a set that failed, or the read-only one.
fn report_set(result: i32, name: *const u8) {
    if result == READ_ONLY {
        outside::print1(FMT_READ_ONLY, name);
    } else if result != 0 {
        outside::print2(FMT_NVRAM, name, name);
    }
}

/// Opens a serial port and sets its speed to the ioctl's default, then closes it again.
fn reopen_serial(path: &[u8]) {
    let mut fd = 0u32;
    if outside::open(path.as_ptr(), OPEN_READ_WRITE, &mut fd) == 0 {
        outside::ioctl(fd, IOCTL_SPEED, 0);
        outside::close(fd);
    }
}

pub fn setenv_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let (name, value, mode) = match argc {
        4 => {
            let flag = arg(argv, 1);
            if same(flag, FLAG_FORCE) {
                (arg(argv, 2), arg(argv, 3), 0)
            } else if same(flag, FLAG_PROTECT) {
                (arg(argv, 2), arg(argv, 3), MODE_PROTECT)
            } else {
                return 1;
            }
        }
        3 => (arg(argv, 1), arg(argv, 2), 0),
        _ => return 1,
    };
    #[cfg(feature = "os-type")]
    if same_case_blind(name, crate::os_type::NAME) && crate::os_type::parse(unsafe { core::ffi::CStr::from_ptr(value.cast()) }.to_bytes()).is_none() {
        outside::print0(crate::os_type::MSG_REFUSED);
        return 0;
    }
    let result = env_set(name, value, mode);
    if result == READ_ONLY {
        outside::print1(FMT_READ_ONLY, name);
        return 0;
    }
    if result != 0 {
        outside::print2(FMT_NVRAM, name, name);
    }
    if same_case_blind(name, DBAUD) {
        reopen_serial(SERIAL0);
    }
    if same_case_blind(name, RBAUD) {
        reopen_serial(SERIAL1);
    }
    0
}

pub fn unsetenv_command(argc: u32, argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    if argc != 2 {
        return 1;
    }
    let name = arg(argv, 1);
    report_set(setenv_normal(name, EMPTY.as_ptr()), name);
    0
}

/// Copies a password key's value into `buf` when the table holds it. The stock copy has no
/// bound; the rebuild stops at the buffer's end.
fn save_key(name: &[u8], buf: &mut [u8]) -> bool {
    let entry = ext::strtab_get_entry(name.as_ptr(), table());
    if entry.is_null() {
        return false;
    }
    let value = env_find_equals(entry);
    if value.is_null() {
        return false;
    }
    let mut n = 0;
    while n + 1 < buf.len() {
        let c = unsafe { *value.add(n) };
        if c == 0 {
            break;
        }
        buf[n] = c;
        n += 1;
    }
    buf[n] = 0;
    true
}

pub fn resetenv_command(_argc: u32, _argv: *mut *mut u8, _env: u32, _table: u32) -> u32 {
    let mut passwd = [0u8; PASSWD_BUF];
    let mut netpasswd = [0u8; NETPASSWD_BUF];
    // One bit for passwd_key, two for netpasswd_key: the count says which to put back.
    let mut saved = 0u32;
    if save_key(PASSWD_KEY, &mut passwd) {
        saved += 1;
    }
    if save_key(NETPASSWD_KEY, &mut netpasswd) {
        saved += 2;
    }

    ext::strtab_init(table());
    unsafe { core::ptr::write_bytes(table().add(POOL_CLEAR_FROM), 0, POOL_CLEAR_TO - POOL_CLEAR_FROM) };
    for d in DEFAULTS.iter() {
        let Some(value) = d.value else { continue };
        if setenv_force(d.name.as_ptr(), value.as_ptr()) != 0 {
            outside::print1(FMT_SET_NVRAM, d.name.as_ptr());
        }
    }

    // The password keys go back after the defaults, so they follow them in the table.
    if saved >= 2 {
        ext::strtab_set(NETPASSWD_KEY.as_ptr(), netpasswd.as_ptr(), table());
        saved -= 2;
    }
    if saved == 1 {
        ext::strtab_set(PASSWD_KEY.as_ptr(), passwd.as_ptr(), table());
    }

    // The flash gets the string pool itself, before cpufreq and eaddr are set, so neither is saved.
    let pool = unsafe { table().add(POOL_OFFSET) };
    if ext::flash_update_segment(ext::flash_area(), *ENV_FLASH_SEG.get(), pool) != 0 {
        outside::print0(FMT_FLASH);
    }

    outside::select_console(0);
    let freq = outside::cpufreq_string();
    if !freq.is_null() {
        setenv_force(CPUFREQ.as_ptr(), freq);
    }
    outside::eaddr_to_string(EADDR_TEXT.get().as_mut_ptr());
    setenv_force(EADDR.as_ptr(), EADDR_TEXT.get().as_ptr());
    // The boot-variable check's result is the command's.
    outside::check_boot_variables()
}

/// Bytes of the default variable table private vector 1 offers: SGI's 26 variables and the empty row
/// that ends them, three words a row (name, default, 0). The ship build's extra variable stays out of it.
const DEFAULT_TABLE_BYTES: u32 = 27 * 12;

/// Private vector 1: copies the first `size` bytes of the default variable table to `dst` (at most the
/// whole table) and returns how many of its bytes were left out. A variable with no default points at an empty string.
pub extern "C" fn private_vector_1(dst: u32, size: u32) -> u32 {
    use crate::libc_string_mem::{memmove, ram};
    let mut table = ram::Scratch::<{ DEFAULT_TABLE_BYTES as usize }>::new();
    let at = table.addr();
    for (row, d) in DEFAULTS.iter().take(26).enumerate() {
        let word = |n: u32| at + 12 * row as u32 + 4 * n;
        ram::sw(word(0), d.name.as_ptr() as usize as u32);
        ram::sw(word(1), d.value.unwrap_or(&NO_DEFAULT).as_ptr() as usize as u32);
        ram::sw(word(2), 0);
    }
    let count = size.min(DEFAULT_TABLE_BYTES);
    memmove(at as usize as *const u8, dst as usize as *mut u8, count);
    DEFAULT_TABLE_BYTES - count
}

/// The assertions at env.c lines 843 and 853 test the expression "0" (text at 0x8104ac1c and
/// 0x8104ac28). Nothing in this image calls them, so the 0 returned here stands in for v0.
const ASSERT_ZERO: &[u8] = b"0\0";
const ASSERT_FILE: &[u8] = b"env.c\0";

pub fn assert_env_843(_a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
    outside::assert_fail(ASSERT_ZERO.as_ptr(), ASSERT_FILE.as_ptr(), 843);
    0
}

pub fn assert_env_853(_a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
    outside::assert_fail(ASSERT_ZERO.as_ptr(), ASSERT_FILE.as_ptr(), 853);
    0
}

/// The calls out of this module into the rest of the firmware. On the target they are the real
/// routines; under test they record what was asked, for the transcript check.
#[cfg(not(test))]
mod outside {
    pub fn print0(fmt: &[u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) };
    }
    pub fn print1(fmt: &[u8], a: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a) };
    }
    pub fn print2(fmt: &[u8], a: *const u8, b: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a, b) };
    }
    pub fn select_console(n: u32) {
        crate::env_core::ext::select_console(n)
    }
    pub fn cpufreq_string() -> *const u8 {
        crate::env_core::ext::cpufreq_string()
    }
    pub fn eaddr_to_string(buf: *mut u8) {
        crate::env_core::ext::eaddr_to_string(buf)
    }
    pub fn open(path: *const u8, mode: u32, fd: &mut u32) -> u32 {
        crate::arcs_io::Open(path, mode, fd)
    }
    pub fn ioctl(fd: u32, request: u32, arg: u32) -> u32 {
        crate::arcs_io::device_ioctl(fd, request, arg)
    }
    pub fn close(fd: u32) -> u32 {
        crate::arcs_io::Close(fd)
    }
    pub fn check_boot_variables() -> u32 {
        crate::boot_env_defaults::check_boot_variables();
        0
    }
    pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) {
        crate::assert_panic::assert_fail(expr, file, line)
    }
}

#[cfg(test)]
mod outside {
    use crate::env_core::ext::{self, WORLD};
    use std::cell::{Cell, RefCell};
    use std::ffi::CStr;

    thread_local! {
        /// Calls and ARCS operations, in the order the command made them.
        pub static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        pub static ARCS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// The return code the next open gives.
        pub static OPEN_RC: Cell<u32> = const { Cell::new(0) };
    }

    fn text(p: *const u8) -> String {
        unsafe { CStr::from_ptr(p.cast()) }.to_str().unwrap().to_string()
    }

    fn format(fmt: &[u8], args: &[String]) -> String {
        let fmt = text(fmt.as_ptr());
        let mut out = String::new();
        let mut parts = fmt.split("%s");
        out.push_str(parts.next().unwrap());
        for (part, arg) in parts.zip(args) {
            out.push_str(arg);
            out.push_str(part);
        }
        out
    }

    fn print(s: String) {
        WORLD.with(|w| w.borrow_mut().printed.push(s));
    }

    pub fn print0(fmt: &[u8]) {
        print(format(fmt, &[]));
    }
    pub fn print1(fmt: &[u8], a: *const u8) {
        print(format(fmt, &[text(a)]));
    }
    pub fn print2(fmt: &[u8], a: *const u8, b: *const u8) {
        print(format(fmt, &[text(a), text(b)]));
    }
    pub fn select_console(n: u32) {
        CALLS.with(|c| c.borrow_mut().push(format!("select_console {n}")));
        ext::select_console(n)
    }
    pub fn cpufreq_string() -> *const u8 {
        CALLS.with(|c| c.borrow_mut().push("cpufreq_string".into()));
        ext::cpufreq_string()
    }
    pub fn eaddr_to_string(buf: *mut u8) {
        CALLS.with(|c| c.borrow_mut().push("eaddr_to_string".into()));
        ext::eaddr_to_string(buf)
    }
    pub fn open(path: *const u8, mode: u32, fd: &mut u32) -> u32 {
        let rc = OPEN_RC.with(Cell::get);
        ARCS.with(|a| a.borrow_mut().push(format!("open {} mode {mode} -> {rc}", text(path))));
        if rc == 0 {
            *fd = 7;
        }
        rc
    }
    pub fn ioctl(fd: u32, request: u32, arg: u32) -> u32 {
        ARCS.with(|a| a.borrow_mut().push(format!("ioctl fd {fd} req 0x{request:x} arg {arg} -> 0")));
        0
    }
    pub fn close(fd: u32) -> u32 {
        ARCS.with(|a| a.borrow_mut().push(format!("close fd {fd} -> 0")));
        0
    }
    pub fn check_boot_variables() -> u32 {
        CALLS.with(|c| c.borrow_mut().push("check_boot_variables".into()));
        0
    }
    pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) {
        CALLS.with(|c| c.borrow_mut().push(format!("assert_fail {} {} {line}", text(expr), text(file))));
    }
}

#[cfg(test)]
#[cfg_attr(feature = "os-type", allow(dead_code))]
mod tests {
    use super::*;
    use crate::env_core::ext::{WORLD, World};
    use crate::signals::TEST_LOCK as LOCK;
    use crate::flash_segment_find::tests::{Flash, env_segment};
    use outside::{ARCS, CALLS, OPEN_RC};

    /// The command's transcript, one block per dialogue step, as the Unicorn recorder writes it.
    const STOCK: &str = include_str!("../tests/env_commands_stock.txt");

    #[derive(Clone, Copy)]
    enum Cmd {
        Print,
        Set,
        Unset,
        Reset,
        Assert843,
        Assert853,
    }

    struct Step {
        label: &'static str,
        cmd: Cmd,
        argv: &'static [&'static str],
        open_rc: u32,
        flash_rc: i32,
    }

    const fn step(label: &'static str, cmd: Cmd, argv: &'static [&'static str]) -> Step {
        Step { label, cmd, argv, open_rc: 0, flash_rc: 0 }
    }

    /// The dialogue the recorder runs, in its order.
    const STEPS: &[Step] = &[
        step("resetenv", Cmd::Reset, &["resetenv"]),
        step("setenv AutoLoad Yes", Cmd::Set, &["setenv", "AutoLoad", "Yes"]),
        step("setenv console g", Cmd::Set, &["setenv", "console", "g"]),
        step("setenv -f diskless 1", Cmd::Set, &["setenv", "-f", "diskless", "1"]),
        step("setenv -p monitor h", Cmd::Set, &["setenv", "-p", "monitor", "h"]),
        step("setenv -x a b", Cmd::Set, &["setenv", "-x", "a", "b"]),
        step("setenv dbaud 9600", Cmd::Set, &["setenv", "dbaud", "9600"]),
        Step { label: "setenv rbaud 19200 open fails", cmd: Cmd::Set, argv: &["setenv", "rbaud", "19200"], open_rc: 1, flash_rc: 0 },
        step("setenv cpufreq 999 (read-only)", Cmd::Set, &["setenv", "cpufreq", "999"]),
        step("setenv AutoLoad (argc 2)", Cmd::Set, &["setenv", "AutoLoad"]),
        step("setenv a b c d e", Cmd::Set, &["setenv", "a", "b", "c", "d", "e"]),
        Step { label: "setenv diskless 2 flash fails", cmd: Cmd::Set, argv: &["setenv", "diskless", "2"], open_rc: 0, flash_rc: 1 },
        step("printenv", Cmd::Print, &["printenv"]),
        step("printenv AutoLoad passwd_key missing", Cmd::Print, &["printenv", "AutoLoad", "passwd_key", "missing"]),
        step("setenv passwd_key secret", Cmd::Set, &["setenv", "passwd_key", "secret"]),
        step("setenv netpasswd_key hush", Cmd::Set, &["setenv", "netpasswd_key", "hush"]),
        step("printenv (all)", Cmd::Print, &["printenv"]),
        step("unsetenv AutoLoad", Cmd::Unset, &["unsetenv", "AutoLoad"]),
        step("unsetenv console extra (argc 3)", Cmd::Unset, &["unsetenv", "console", "extra"]),
        step("unsetenv cpufreq (read-only)", Cmd::Unset, &["unsetenv", "cpufreq"]),
        Step { label: "unsetenv monitor (flash fails)", cmd: Cmd::Unset, argv: &["unsetenv", "monitor"], open_rc: 0, flash_rc: 1 },
        step("resetenv keeps the password keys", Cmd::Reset, &["resetenv"]),
        step("printenv after resetenv", Cmd::Print, &["printenv"]),
        step("setenv -f cpufreq 999 (flag, read-only)", Cmd::Set, &["setenv", "-f", "cpufreq", "999"]),
        step("setenv -p cpufreq 999 (keep flag, read-only)", Cmd::Set, &["setenv", "-p", "cpufreq", "999"]),
        step("printenv passwd_key (named, hidden)", Cmd::Print, &["printenv", "passwd_key"]),
        step("printenv netpasswd_key (named, hidden)", Cmd::Print, &["printenv", "netpasswd_key"]),
        step("assert env.c line 843", Cmd::Assert843, &[]),
        step("assert env.c line 853", Cmd::Assert853, &[]),
    ];

    /// The flash with an empty env segment at 0x4000, the store as the recorder starts it.
    fn boot() {
        let mut flash = Box::new(Flash([0xff; 0x8000]));
        let seg = env_segment(&[]);
        flash.0[0x4000..0x4000 + seg.len()].copy_from_slice(&seg);
        let start = flash.0.as_ptr() as usize;
        WORLD.with(|w| *w.borrow_mut() = World { flash: Some(flash), ..World::default() });
        *ENV_FLASH_SEG.get() = (start + 0x4000) as *const u8;
    }

    fn items(body: &[u8]) -> String {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos < body.len() {
            let Some(len) = body[pos..].iter().position(|&c| c == 0) else { break };
            if len == 0 {
                break;
            }
            out.push(String::from_utf8_lossy(&body[pos..pos + len]).into_owned());
            pos += len + 1;
        }
        if out.is_empty() { "-".into() } else { out.join("|") }
    }

    fn escape(s: &str) -> String {
        s.replace('\\', "\\\\").replace('\n', "\\n")
    }

    fn run(step: &Step) -> u32 {
        let owned: Vec<Vec<u8>> = step
            .argv
            .iter()
            .map(|a| {
                let mut v = a.as_bytes().to_vec();
                v.push(0);
                v
            })
            .collect();
        let mut argv: Vec<*mut u8> = owned.iter().map(|v| v.as_ptr() as *mut u8).collect();
        let argc = argv.len() as u32;
        let argv = argv.as_mut_ptr();
        match step.cmd {
            Cmd::Print => printenv_command(argc, argv, 0, 0),
            Cmd::Set => setenv_command(argc, argv, 0, 0),
            Cmd::Unset => unsetenv_command(argc, argv, 0, 0),
            Cmd::Reset => resetenv_command(argc, argv, 0, 0),
            Cmd::Assert843 => assert_env_843(0, 0, 0, 0),
            Cmd::Assert853 => assert_env_853(0, 0, 0, 0),
        }
    }

    fn transcript() -> String {
        let mut out = String::new();
        for s in STEPS {
            OPEN_RC.with(|c| c.set(s.open_rc));
            CALLS.with(|c| c.borrow_mut().clear());
            ARCS.with(|c| c.borrow_mut().clear());
            WORLD.with(|w| {
                let mut w = w.borrow_mut();
                w.printed.clear();
                w.updated.clear();
                w.flash_rc = s.flash_rc;
            });
            let ret = run(s);
            out += &format!("== {}\nret {}\n", s.label, ret as i32);
            WORLD.with(|w| {
                let w = w.borrow();
                for p in &w.printed {
                    out += &format!("print {}\n", escape(p));
                }
            });
            CALLS.with(|c| {
                for c in c.borrow().iter() {
                    out += &format!("call {c}\n");
                }
            });
            ARCS.with(|a| {
                for a in a.borrow().iter() {
                    out += &format!("arcs {a}\n");
                }
            });
            WORLD.with(|w| {
                let w = w.borrow();
                for body in &w.updated {
                    out += &format!("flash {}\n", items(body));
                }
                let entries: Vec<String> = w
                    .entries
                    .iter()
                    .map(|e| String::from_utf8_lossy(&e[..e.len() - 1]).into_owned())
                    .collect();
                let table = if entries.is_empty() { "-".into() } else { entries.join("|") };
                out += &format!("table {table}\n");
            });
        }
        out
    }

    #[cfg(not(feature = "os-type"))]
    #[test]
    fn the_dialogues_match_the_stock_routines() {
        let _g = LOCK.lock().unwrap();
        boot();
        let got = transcript();
        if got != STOCK {
            let first = got.lines().zip(STOCK.lines()).position(|(a, b)| a != b);
            panic!("transcript differs from the stock recording, first at line {first:?}:\n{got}");
        }
    }

    /// The ship build's `os_type`: setenv takes irix and nt, refuses the rest and leaves the stored value alone.
    #[cfg(feature = "os-type")]
    #[test]
    fn setenv_os_type_takes_only_irix_and_nt() {
        let _g = LOCK.lock().unwrap();
        boot();
        let printed = || WORLD.with(|w| std::mem::take(&mut w.borrow_mut().printed));
        run(&step("set nt", Cmd::Set, &["setenv", "os_type", "NT"]));
        assert!(printed().is_empty());
        assert!(WORLD.with(|w| w.borrow().entries.iter().any(|e| e.eq_ignore_ascii_case(b"os_type=NT\0"))));
        for bad in ["windows", "", "nt4", "irix1"] {
            let step = Step { label: "bad", cmd: Cmd::Set, argv: Box::leak(Box::new(["setenv", "os_type", Box::leak(bad.to_string().into_boxed_str()) as &str])), open_rc: 0, flash_rc: 0 };
            run(&step);
            assert_eq!(printed(), ["os_type must be \"irix\" or \"nt\".\n"], "{bad:?}");
        }
        assert!(WORLD.with(|w| w.borrow().entries.iter().any(|e| e.eq_ignore_ascii_case(b"os_type=NT\0"))));
        run(&step("reset", Cmd::Reset, &["resetenv"]));
        assert!(WORLD.with(|w| w.borrow().entries.iter().any(|e| e.as_slice() == b"os_type=irix\0")));
    }

    /// SGI's private vector 1 on a buffer of 0xaa bytes, a pointer shown as the string it names (tests/record/private_vector_1.py).
    const PRIVATE_VECTOR_1_STOCK: &str = include_str!("../tests/private_vector_1_stock.txt");

    fn pointer_text(word: u32) -> String {
        if word == 0 {
            return "0".into();
        }
        DEFAULTS
            .iter()
            .take(26)
            .flat_map(|d| [d.name, d.value.unwrap_or(&NO_DEFAULT)])
            .find(|t| t.as_ptr() as usize as u32 == word)
            .map(|t| format!("s:{}", String::from_utf8_lossy(&t[..t.len() - 1])))
            .unwrap_or_else(|| format!("{word:08x}"))
    }

    #[test]
    fn private_vector_1_matches_the_stock_routine() {
        use crate::libc_string_mem::ram::imp::{peek, poke, reset};
        const DST: u32 = 0x6000_0000;
        let mut calls = 0;
        for block in PRIVATE_VECTOR_1_STOCK.split("== size ").skip(1) {
            let (size, expect) = block.split_once('\n').unwrap();
            let size = u32::from_str_radix(size, 16).unwrap();
            reset();
            poke(DST, &[0xaa; 400]);
            let ret = private_vector_1(DST, size);
            let count = size.min(324) as usize;
            let data = peek(DST, 400);
            assert_eq!(data[count..], [0xaa; 400][count..], "size {size:x} wrote past the count");
            let mut words: Vec<String> = data[..count - count % 4]
                .chunks(4)
                .map(|w| pointer_text(u32::from_be_bytes(w.try_into().unwrap())))
                .collect();
            if count % 4 != 0 {
                words.push(format!("b:{}", data[count - count % 4..count].iter().map(|b| format!("{b:02x}")).collect::<String>()));
            }
            let words = if words.is_empty() { "-".to_string() } else { words.join(" ") };
            assert_eq!(format!("ret {}\nwords {words}\n", ret as i32), expect, "size {size:x}");
            calls += 1;
        }
        assert_eq!(calls, 11);
    }
}
