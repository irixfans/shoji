//! Host tests of path names.

use super::tests::run;
use super::*;
use crate::arcs_path_resolve as path;

pub(super) fn statics(name: &str) -> Option<u32> {
    Some(match name {
        "PATH_REMAINDER" => *path::PATH_REMAINDER.get(),
        "DEVICE_NAMES" => *path::DEVICE_NAMES.get(),
        _ => return None,
    })
}

pub(super) fn set_static(name: &str, v: u32) -> bool {
    match name {
        "PATH_REMAINDER" => *path::PATH_REMAINDER.get() = v,
        "DEVICE_NAMES" => *path::DEVICE_NAMES.get() = v,
        _ => return false,
    }
    true
}

pub(super) fn call(name: &str, a: &[u32]) -> Option<u32> {
    Some(match name {
        "parse_key_list" => {
            let list = path::parse_key_list(a[0], a[1]);
            for (i, k) in list.keys.iter().enumerate() {
                w32(a[2] + 4 * i as u32, *k);
            }
            list.end
        }
        "decode_adapter_prefix" => {
            let (p, allocated) = path::decode_adapter_prefix(a[0]);
            if allocated {
                w32(a[1], 1);
            }
            p
        }
        "parse_one_component" => {
            let t = path::parse_one_component(a[0]);
            w32(a[1], t.rest);
            w32(a[2], t.key);
            w32(a[3], t.length);
            t.name
        }
        "match_filesystem_keyword" => {
            let mut c = 0;
            let rc = path::match_filesystem_keyword(a[0], a[1], &mut c);
            w32(a[2], c);
            rc
        }
        "find_component_for_path" => path::find_component_for_path(a[0], a[1], a[2], a[3]),
        "get_component" => path::get_component(a[0]),
        "resolve_path_and_driver" => path::resolve_path_and_driver(a[0], a[1]),
        "init_filesystem_drivers" => {
            path::init_filesystem_drivers();
            0
        }
        "register_device_name" => path::register_device_name(a[0], a[1], a[2]),
        "unregister_device_name" => path::unregister_device_name(a[0]),
        "path_name_helper" => path::path_name_helper(a[0]),
        "path_match_name" => path::path_match_name(a[0], a[1]),
        _ => return None,
    })
}

#[test]
fn path_resolution_matches_the_stock_routines() {
    run(include_str!("../../tests/arcs_path_stock.txt"));
}
