//! The ARC layer: SPB, firmware vector, boot sequence. Board code supplies the
//! console, RAM size and configuration tree.
pub mod exec;
pub mod files;
pub mod memdesc;
#[cfg(feature = "selftest")]
pub mod selftest;
pub mod status;
pub mod trace;
pub mod vector;

use crate::cpu::{kseg1, Global};
use crate::mem::{wr16, wr32};
use crate::{board, disk, env, p, restart, tree};
use vector as v;

const SPB: u32 = kseg1(0x1000);
const FW_VECTOR: u32 = kseg1(0x1800);
const PRIVATE_VECTOR: u32 = kseg1(0x1c00);
const FW_VECTOR_ENTRIES: u32 = 35; // up to FlushAllCaches
const PRIVATE_ENTRIES: u32 = 13;

static PATHS: Global<[[u8; 96]; 4]> = Global::new([[0; 96]; 4]);

/// The board's boot disk name followed by `tail`, in static storage so the
/// string can be handed to ARC callers.
fn boot_path(slot: usize, tail: &str) -> &'static str {
    let b = &mut PATHS.m()[slot];
    let (dev, tail) = (board::BOOT_DEV.as_bytes(), tail.as_bytes());
    b[..dev.len()].copy_from_slice(dev);
    b[dev.len()..dev.len() + tail.len()].copy_from_slice(tail);
    core::str::from_utf8(&b[..dev.len() + tail.len()]).unwrap()
}

fn fp(f: *const ()) -> u32 {
    f as usize as u32
}

fn install_vector() {
    let t: [u32; FW_VECTOR_ENTRIES as usize] = [
        fp(v::load as *const ()), fp(v::invoke as *const ()), fp(v::execute as *const ()),
        fp(v::halt as *const ()), fp(v::power_down as *const ()), fp(v::restart as *const ()),
        fp(v::reboot as *const ()), fp(v::enter_interactive_mode as *const ()), 0,
        fp(v::get_peer as *const ()), fp(v::get_child as *const ()), fp(v::get_parent as *const ()),
        fp(v::get_configuration_data as *const ()), fp(v::add_child as *const ()),
        fp(v::delete_component as *const ()), fp(v::get_component as *const ()),
        fp(v::save_configuration as *const ()), fp(v::get_system_id as *const ()),
        fp(v::get_memory_descriptor as *const ()), 0,
        fp(v::get_time as *const ()), fp(v::get_relative_time as *const ()),
        fp(v::get_directory_entry as *const ()), fp(v::open as *const ()), fp(v::close as *const ()),
        fp(v::read as *const ()), fp(v::get_read_status as *const ()), fp(v::write as *const ()),
        fp(v::seek as *const ()), fp(v::mount as *const ()),
        fp(v::get_environment_variable as *const ()), fp(v::set_environment_variable as *const ()),
        fp(v::get_file_information as *const ()), fp(v::set_file_information as *const ()),
        fp(v::flush_all_caches as *const ()),
    ];
    for (i, f) in t.iter().enumerate() {
        unsafe { wr32(FW_VECTOR + 4 * i as u32, *f) };
    }
    for i in 0..PRIVATE_ENTRIES {
        unsafe { wr32(PRIVATE_VECTOR + 4 * i, fp(v::private_stub as *const ())) };
    }
}

fn install_spb() {
    restart::chain(0, 0, false);
    #[cfg(feature = "ip27")]
    restart::chain(1, 1, false);
    unsafe {
        wr32(SPB, 0x5343_5241); // "ARCS" in little-endian memory
        wr32(SPB + 0x04, 0x48);
        wr16(SPB + 0x08, 1); // Version
        wr16(SPB + 0x0a, 10); // Revision: SGI's, which setupldr accepts
        wr32(SPB + 0x0c, restart::first());
        wr32(SPB + 0x10, 0);
        wr32(SPB + 0x14, 0xbfc0_0380); // GEVector
        wr32(SPB + 0x18, 0xbfc0_0200); // UTLBMissVector
        wr32(SPB + 0x1c, FW_VECTOR_ENTRIES * 4);
        wr32(SPB + 0x20, FW_VECTOR);
        wr32(SPB + 0x24, PRIVATE_ENTRIES * 4);
        wr32(SPB + 0x28, PRIVATE_VECTOR);
        wr32(SPB + 0x2c, 0); // AdapterCount
    }
}

fn init_env() {
    env::clear();
    let sys = boot_path(0, "partition(1)");
    let set = |n: &str, val: &str| {
        env::set(n.as_bytes(), val.as_bytes());
    };
    set("CONSOLEIN", "multi()key()keyboard()console()");
    set("CONSOLEOUT", "multi()video()monitor()console()");
    set("FWSEARCHPATH", sys);
    set("LOADIDENTIFIER", "NT 4.0 (devarc development loader)");
    set("SYSTEMPARTITION", sys);
    set("OSLOADER", boot_path(1, "partition(1)\\os\\winnt40\\osloader.exe"));
    set("OSLOADPARTITION", boot_path(2, "partition(2)"));
    set("OSLOADFILENAME", "\\WINNT");
    set("OSLOADOPTIONS", "");
    set("AUTOLOAD", "YES");
    set("LASTKNOWNGOOD", "False");
}

static STRINGS: Global<[u8; 1024]> = Global::new([0; 1024]);
static ARGV: Global<[u32; 16]> = Global::new([0; 16]);
static ENVP: Global<[u32; 24]> = Global::new([0; 24]);

/// argv as the Jazz firmware builds it: the program path, then NAME=VALUE for
/// the boot variables. Returns (argc, argv, envp).
fn build_args(path: &str) -> (u32, u32, u32) {
    let strs = STRINGS.m();
    let argv = ARGV.m();
    let mut at = 0;
    let mut n = 0;
    let mut push = |parts: &[&[u8]]| {
        argv[n] = strs.as_ptr() as u32 + at as u32;
        n += 1;
        for part in parts {
            strs[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        strs[at] = 0;
        at += 1;
    };
    push(&[path.as_bytes()]);
    for name in ["OSLOADER", "SYSTEMPARTITION", "OSLOADFILENAME", "OSLOADPARTITION", "OSLOADOPTIONS",
        "CONSOLEIN", "CONSOLEOUT"]
    {
        let val = env::get(name.as_bytes()).map_or(&b""[..], |a| unsafe { crate::mem::cstr(a) });
        push(&[name.as_bytes(), b"=", val]);
    }
    let envp = ENVP.m();
    let mut m = 0;
    env::each(|a| {
        envp[m] = a;
        m += 1;
    });
    envp[m] = 0;
    argv[n] = 0;
    (n as u32, argv.as_ptr() as u32, envp.as_ptr() as u32)
}

pub fn start() -> ! {
    p!("board {}, CPU {}, RAM {} MiB\n", board::NAME, board::cpu_name(), board::RAM_BYTES >> 20);
    let have_disk = disk::init();
    if have_disk {
        p!("RAM disk at {:#x}: {} KiB\n", board::RAMDISK_PHYS, disk::size() / 1024);
    } else {
        p!("no RAM disk at {:#x} (no MBR signature)\n", board::RAMDISK_PHYS);
    }
    tree::build(board::TREE);
    memdesc::rebuild(None);
    files::init();
    init_env();
    board::ready();
    install_vector();
    install_spb();
    p!("SPB at 0x1000, vector {} entries at 0x1800, restart block {:#x}\n", FW_VECTOR_ENTRIES, restart::first());
    p!("memory descriptors:\n");
    memdesc::dump();
    p!("configuration tree:\n");
    tree::dump();
    #[cfg(feature = "selftest")]
    selftest::run();
    if !have_disk {
        p!("nothing to boot\n");
        loop {}
    }
    let path = boot_path(1, "partition(1)\\os\\winnt40\\osloader.exe");
    let (argc, argv, envp) = build_args(path);
    p!("executing {}\n", path);
    restart::boot_started(0);
    let r = exec::execute(path.as_bytes(), argc, argv, envp);
    p!("[arc] Execute returned {}; halted\n", r);
    loop {}
}
