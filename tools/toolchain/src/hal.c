/* Minimal HAL-shaped DLL: HalInitSystem entry plus a second export. */
#include <ntddk.h>

BOOLEAN HalInitSystem(ULONG Phase, PVOID LoaderBlock)
{
    (void)KeQueryTimeIncrement();
    return TRUE;
}

ULONG HalSpikeVersion(VOID)
{
    return 1;
}
