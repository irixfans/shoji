//! The kernel file calls and the structures they take: NT 4.0's ntddk.h layouts, from the
//! generated bindings (`cargo test -p nt-bindings --features kernel`, see test.sh).
#![cfg(feature = "kernel")]

use core::mem::{align_of, offset_of, size_of};
use nt_bindings::kernel::*;

const PTR: usize = size_of::<usize>();

// The declarations compile with the NT 4.0 signatures. Consts are type-checked but never linked.
const _: unsafe extern "C" fn(
    PHANDLE, ACCESS_MASK, POBJECT_ATTRIBUTES, PIO_STATUS_BLOCK, PLARGE_INTEGER, ULONG, ULONG, ULONG,
    ULONG, PVOID, ULONG,
) -> NTSTATUS = ZwCreateFile;
const _: unsafe extern "C" fn(
    HANDLE, HANDLE, PIO_APC_ROUTINE, PVOID, PIO_STATUS_BLOCK, PVOID, ULONG, PLARGE_INTEGER, PULONG,
) -> NTSTATUS = ZwReadFile;
const _: unsafe extern "C" fn(HANDLE, PIO_STATUS_BLOCK, PVOID, ULONG, FILE_INFORMATION_CLASS) -> NTSTATUS =
    ZwQueryInformationFile;
const _: unsafe extern "C" fn(HANDLE) -> NTSTATUS = ZwClose;

#[test]
fn file_standard_information_is_24_bytes_with_nt_offsets() {
    // Pointer-free, so the host's layout is NT's.
    assert_eq!(size_of::<FILE_STANDARD_INFORMATION>(), 24);
    assert_eq!(align_of::<FILE_STANDARD_INFORMATION>(), 8);
    assert_eq!(offset_of!(FILE_STANDARD_INFORMATION, AllocationSize), 0);
    assert_eq!(offset_of!(FILE_STANDARD_INFORMATION, EndOfFile), 8);
    assert_eq!(offset_of!(FILE_STANDARD_INFORMATION, NumberOfLinks), 16);
    assert_eq!(offset_of!(FILE_STANDARD_INFORMATION, DeletePending), 20);
    assert_eq!(offset_of!(FILE_STANDARD_INFORMATION, Directory), 21);
}

#[test]
fn io_status_block_is_nt4s_status_and_ulong() {
    // NT 4.0 has a ULONG Information (the later pointer-sized union is not in this DDK).
    assert_eq!(size_of::<IO_STATUS_BLOCK>(), 8);
    assert_eq!(offset_of!(IO_STATUS_BLOCK, Status), 0);
    assert_eq!(offset_of!(IO_STATUS_BLOCK, Information), 4);
}

#[test]
fn object_attributes_is_six_pointer_slots_in_nt_order() {
    // 24 bytes on NT's 32-bit pointers (layout-probe.c); each field takes one pointer slot.
    assert_eq!(size_of::<OBJECT_ATTRIBUTES>(), 6 * PTR);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, Length), 0);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, RootDirectory), PTR);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, ObjectName), 2 * PTR);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, Attributes), 3 * PTR);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, SecurityDescriptor), 4 * PTR);
    assert_eq!(offset_of!(OBJECT_ATTRIBUTES, SecurityQualityOfService), 5 * PTR);
}

#[test]
fn initialize_object_attributes_fills_every_field() {
    let mut name = UNICODE_STRING::default();
    let mut oa = OBJECT_ATTRIBUTES::default();
    oa.SecurityQualityOfService = 1 as PVOID; // must be cleared
    InitializeObjectAttributes(&mut oa, &mut name, OBJ_CASE_INSENSITIVE, 7 as HANDLE, 9 as PVOID);
    assert_eq!(oa.Length as usize, size_of::<OBJECT_ATTRIBUTES>());
    assert_eq!(oa.RootDirectory as usize, 7);
    assert_eq!(oa.ObjectName, &mut name as *mut UNICODE_STRING);
    assert_eq!(oa.Attributes, 0x40);
    assert_eq!(oa.SecurityDescriptor as usize, 9);
    assert!(oa.SecurityQualityOfService.is_null());
}

#[test]
fn flag_values_are_nt4s() {
    assert_eq!(
        [OBJ_INHERIT, OBJ_PERMANENT, OBJ_EXCLUSIVE, OBJ_CASE_INSENSITIVE, OBJ_OPENIF],
        [0x02, 0x10, 0x20, 0x40, 0x80]
    );
    assert_eq!(SYNCHRONIZE, 0x0010_0000);
    assert_eq!([FILE_READ_DATA, FILE_SHARE_READ, FILE_OPEN], [1, 1, 1]);
    assert_eq!(FILE_SYNCHRONOUS_IO_NONALERT, 0x20);
    assert_eq!(FILE_NON_DIRECTORY_FILE, 0x40);
    assert_eq!(FILE_ATTRIBUTE_NORMAL, 0x80);
    assert_eq!(_FILE_INFORMATION_CLASS_FileStandardInformation, 5);
}
