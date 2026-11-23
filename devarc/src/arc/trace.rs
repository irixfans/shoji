//! A log line per firmware call on the serial console, throttled for the
//! calls the loaders make thousands of times, plus per-call totals.
use core::fmt::Arguments;

use crate::cpu::Global;

pub const NAMES: [&str; 37] = [
    "Load", "Invoke", "Execute", "Halt", "PowerDown", "Restart", "Reboot",
    "EnterInteractiveMode", "reserved8", "GetPeer", "GetChild", "GetParent",
    "GetConfigurationData", "AddChild", "DeleteComponent", "GetComponent",
    "SaveConfiguration", "GetSystemId", "GetMemoryDescriptor", "reserved19",
    "GetTime", "GetRelativeTime", "GetDirectoryEntry", "Open", "Close", "Read",
    "GetReadStatus", "Write", "Seek", "Mount", "GetEnvironmentVariable",
    "SetEnvironmentVariable", "GetFileInformation", "SetFileInformation",
    "FlushAllCaches", "TestUnicodeCharacter", "GetDisplayStatus",
];

static COUNTS: Global<[u32; 37]> = Global::new([0; 37]);

const GET_RELATIVE_TIME: usize = 21;
const READ: usize = 25;
const GET_READ_STATUS: usize = 26;
const WRITE: usize = 27;
const SEEK: usize = 28;

/// Count the call and log it; the busy ones log their first few and then at
/// each power of two.
pub fn call(slot: usize, args: Arguments) {
    let c = &mut COUNTS.m()[slot];
    *c += 1;
    let n = *c;
    let busy = !cfg!(feature = "trace-all") && matches!(slot, GET_READ_STATUS | GET_RELATIVE_TIME | READ | SEEK | WRITE);
    if busy && n > 12 && n & (n - 1) != 0 {
        return;
    }
    if slot == WRITE {
        return; // the console itself
    }
    if busy && n > 12 {
        crate::p!("[arc] #{} {}({}\n", n, NAMES[slot], args);
    } else {
        crate::p!("[arc] {}({}\n", NAMES[slot], args);
    }
}

pub fn summary() {
    crate::p!("[arc] totals:");
    for (i, n) in COUNTS.m().iter().enumerate() {
        if *n != 0 {
            crate::p!(" {}={}", NAMES[i], n);
        }
    }
    crate::p!("\n");
}
