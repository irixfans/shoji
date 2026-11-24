//! Host tests of the I/O entries and the table of open files.

use super::tests::run;
use super::*;
use crate::arcs_io as io;

pub(super) fn statics(name: &str) -> Option<u32> {
    let indexed = |prefix: &str| name.strip_prefix(prefix).and_then(|i| i.parse::<usize>().ok());
    if let Some(i) = indexed("FILE_TABLE") {
        return Some(io::FILE_TABLE.get()[i]);
    }
    if let Some(i) = indexed("TIME_INFO") {
        return Some(r32(addr_of_static(&io::TIME_INFO) + 4 * i as u32));
    }
    if let Some(i) = indexed("SYSTEM_ID") {
        return Some(r32(addr_of_static(&io::SYSTEM_ID) + 4 * i as u32));
    }
    Some(match name {
        "POLL_COUNT" => *io::POLL_COUNT.get(),
        "IOCTL_740A" => *io::IOCTL_740A_VALUE.get(),
        "IOCTL_740B" => *io::IOCTL_740B_FLAG.get(),
        _ => return None,
    })
}

pub(super) fn set_static(name: &str, v: u32) -> bool {
    match name {
        "POLL_COUNT" => *io::POLL_COUNT.get() = v,
        _ => return false,
    }
    true
}

pub(super) fn call(name: &str, a: &[u32]) -> Option<u32> {
    Some(match name {
        "open" => io::open(a[0], a[1], a[2]),
        "read" => io::read(a[0], a[1], a[2], a[3]),
        "write" => io::write(a[0], a[1], a[2], a[3]),
        "Close" => io::Close(a[0]),
        "seek" => io::seek(a[0], a[1], a[2]),
        "GetReadStatus" => io::GetReadStatus(a[0]),
        "get_directory_entry" => io::get_directory_entry(a[0], a[1], a[2], a[3]),
        "mount" => io::mount(a[0], a[1]),
        "get_file_information" => io::get_file_information(a[0], a[1]),
        "SetFileInformation" => io::SetFileInformation(a[0], a[1], a[2]),
        // The environment store is process-wide; the env_core tests hold this lock while they use it.
        "get_environment_variable" => {
            let _env = crate::signals::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            io::get_environment_variable(a[0])
        }
        "set_environment_variable" => {
            let _env = crate::signals::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            io::set_environment_variable(a[0], a[1])
        }
        "GetTime" => io::GetTime(),
        "GetSystemId" => io::GetSystemId(),
        "init_system_id" => {
            io::init_system_id();
            0
        }
        "clear_file_table" => {
            io::clear_file_table();
            0
        }
        "alloc_io_buffers" => io::alloc_io_buffers(),
        "free_io_buffer" => {
            io::free_io_buffer(a[0]);
            0
        }
        "device_ioctl" => io::device_ioctl(a[0], a[1], a[2]),
        "idle_poll" => {
            io::idle_poll();
            0
        }
        "alloc_file_entry" => io::alloc_file_entry(),
        "get_file_entry" => io::get_file_entry(a[0]),
        "free_file_entry" => {
            io::free_file_entry(a[0]);
            0
        }
        "fd_is_terminal" => io::fd_is_terminal(a[0]),
        "console_query_ioctl" => io::console_query_ioctl(a[0]),
        "close_stale_descriptors" => {
            io::close_stale_descriptors();
            0
        }
        _ => return None,
    })
}

#[test]
fn file_io_matches_the_stock_routines() {
    run(include_str!("../../tests/arcs_io_stock.txt"));
}
