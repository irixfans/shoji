/* Minimal kernel-mode driver: DriverEntry succeeds after one ntoskrnl import. */
#include <ntddk.h>

NTSTATUS DriverEntry(PDRIVER_OBJECT DriverObject, PUNICODE_STRING RegistryPath)
{
    (void)KeQueryTimeIncrement();
    return STATUS_SUCCESS;
}
