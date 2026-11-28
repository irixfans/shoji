//! The PCI code against answers recorded from SGI's routines under Unicorn (tests/record/pci_stock.py):
//! each scenario's setup is applied to the RAM model, each call is run, and its bridge accesses,
//! allocations, console text, driver calls and return value are compared with the stock run's, with the
//! memory and statics afterwards. Bridge reads are answered from the transcript, so what is checked is
//! that the same accesses come in the same order and that the data read is used the same way.

use super::*;
use crate::config_tree_core::ext::{reset, w16};
use crate::pci_world_tests::SCRIPT;
use std::sync::{Mutex, MutexGuard};

const STOCK: &str = include_str!("../tests/pci_stock.txt");
const DUMPS: [(u32, u32); 3] = [(0x8140_0000, 0x8140_2000), (0x8142_0000, 0x8142_0200), (0x8143_0000, 0x8143_1000)];

static LOCK: Mutex<()> = Mutex::new(());

struct Scenario {
    name: String,
    steps: Vec<(String, Vec<String>)>,
    after: Vec<String>,
}

fn scenarios() -> Vec<Scenario> {
    let mut out: Vec<Scenario> = vec![];
    let mut ended = false;
    for line in STOCK.lines().filter(|l| !l.starts_with('#')) {
        if let Some(name) = line.strip_prefix("scenario ") {
            out.push(Scenario { name: name.into(), steps: vec![], after: vec![] });
            ended = false;
        } else if line == "end" {
            ended = true;
        } else if let Some(event) = line.strip_prefix("  ") {
            let s = out.last_mut().unwrap();
            if ended {
                s.after.push(event.into());
            } else {
                s.steps.last_mut().unwrap().1.push(event.into());
            }
        } else {
            out.last_mut().unwrap().steps.push((line.into(), vec![]));
        }
    }
    out
}

fn num(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()
}

pub(crate) fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn statics() -> [(&'static str, &'static Global<u32>); 5] {
    [("debug", &PCI_DEBUG), ("drivers", &DRIVERS), ("devices", &DEVICES), ("bridge", &BRIDGE), ("limit", &SCSI_CONTROLLER_LIMIT)]
}

fn set_static(name: &str, v: u32) {
    *statics().iter().find(|(n, _)| *n == name).unwrap().1.get() = v;
}

fn run(name: &str) {
    let s = scenarios().into_iter().find(|s| s.name == name).unwrap();
    let _g = lock();
    reset();
    SCRIPT.with(|c| *c.borrow_mut() = Default::default());
    statics().iter().for_each(|(_, g)| *g.get() = 0);
    for (line, expected) in &s.steps {
        let f: Vec<&str> = line.split_whitespace().collect();
        match f[0] {
            "mem" => w32(num(f[1]), num(f[2])),
            "memh" => w16(num(f[1]), num(f[2])),
            "str" => drop(crate::config_tree_core::ext::put_cstr(Some(num(f[1])), f[2].as_bytes())),
            "static" => set_static(f[1], num(f[2])),
            "ret" => SCRIPT.with(|c| { c.borrow_mut().rets.insert(num(f[1]), num(f[2])); }),
            "dev" | "word" => {}
            "call" => {
                let a: Vec<u32> = f[2..].iter().map(|x| num(x)).collect();
                SCRIPT.with(|c| {
                    let mut c = c.borrow_mut();
                    c.expected = expected.iter().filter(|e| !e.starts_with("ret ")).cloned().collect();
                    c.actual.clear();
                });
                let ret = match f[1] {
                    "register" => Some(pci_register(a[0]) as u32),
                    "unreg" => Some(unregister_driver(a[0], a[1]) as u32),
                    "ids" => Some(ids_match(a[0], a[1])),
                    "find" => Some(pci_find_reg(a[0])),
                    "lane" => Some(byte_lane_flip(a[0])),
                    "size" => Some(bar_size_from_mask(a[0])),
                    "window" => Some(window_size(a[0], a[1])),
                    "get" => Some(pci_get_cfg(a[0], a[1])),
                    "put" => Some(pci_put_cfg(a[0], a[1], a[2])),
                    "release" => Some(release_devices(a[0], a[1])),
                    "addtag" => Some(add_device_tag(a[0], a[1])),
                    "rmtag" => Some(remove_device_tag(a[0], a[1])),
                    "startup" => {
                        pci_startup(a[0]);
                        None
                    }
                    "ctrlinit" => {
                        pci_bridge_ctrl_init();
                        None
                    }
                    other => panic!("call {other}"),
                };
                crate::pci_world_tests::drain();
                let mut got = SCRIPT.with(|c| c.borrow().actual.clone());
                got.extend(ret.map(|r| format!("ret {r:#x}")));
                assert_eq!(&got, expected, "{name}: {line}");
            }
            other => panic!("setup {other}"),
        }
    }
    let mut got = vec![];
    for (lo, hi) in DUMPS {
        for a in (lo..hi).step_by(4) {
            if r32(a) != 0 {
                got.push(format!("mem {a:#x} {:#x}", r32(a)));
            }
        }
    }
    got.extend(statics().iter().map(|(n, g)| format!("static {n} {:#x}", *g.get())));
    let want: Vec<String> = s.after.iter().filter(|e| !e.starts_with("words ")).cloned().collect();
    assert_eq!(got, want, "{name}: memory and statics afterwards");
}

#[test]
fn helpers_match_the_stock_routines() {
    run("helpers");
}

#[test]
fn configuration_access_makes_the_stock_bridge_accesses() {
    for name in ["cfg_read", "cfg_write", "ctrl"] {
        run(name);
    }
}

#[test]
fn the_registry_follows_stock_including_its_dropped_tag_nodes() {
    for name in ["register", "find", "unregister", "release", "tags"] {
        run(name);
    }
}

#[test]
fn the_scan_sizes_windows_and_attaches_as_stock_does() {
    for name in ["startup_o2", "startup_attach", "startup_debug", "startup_empty"] {
        run(name);
    }
}
