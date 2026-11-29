/* offsetof/sizeof of the NT 4.0 structures the drivers poke by number, read out by
 * probe-nt-offsets.sh. Each value N is declared as char X[N + 1] (the +1 keeps a zero legal). */
#include <ntddk.h>
#include <stddef.h>

#define V(name, expr) char nt_##name[(expr) + 1]
#define IOSL IO_STACK_LOCATION

#ifdef _M_IX86
#define ARCH_I386 1
#else
#define ARCH_I386 0
#endif
V(ARCH_I386, ARCH_I386);

V(DRV_MAJOR_FUNCTION, offsetof(DRIVER_OBJECT, MajorFunction));
V(DEV_EXTENSION, offsetof(DEVICE_OBJECT, DeviceExtension));
V(DEV_FLAGS, offsetof(DEVICE_OBJECT, Flags));
V(IRP_SYSTEM_BUFFER, offsetof(IRP, AssociatedIrp.SystemBuffer));
V(IRP_STATUS, offsetof(IRP, IoStatus.Status));
V(IRP_INFORMATION, offsetof(IRP, IoStatus.Information));
V(IRP_STACK, offsetof(IRP, Tail.Overlay.CurrentStackLocation));

V(SL_LENGTH_READ, offsetof(IOSL, Parameters.Read.Length));
V(SL_LENGTH_WRITE, offsetof(IOSL, Parameters.Write.Length));
V(SL_LENGTH_IOCTL_OUT, offsetof(IOSL, Parameters.DeviceIoControl.OutputBufferLength));
V(SL_IN_LEN, offsetof(IOSL, Parameters.DeviceIoControl.InputBufferLength));
V(SL_CODE, offsetof(IOSL, Parameters.DeviceIoControl.IoControlCode));
V(SL_CONTROL, offsetof(IOSL, Control));
V(SL_FILE_OBJECT, offsetof(IOSL, FileObject));
V(SL_SECURITY_CONTEXT, offsetof(IOSL, Parameters.Create.SecurityContext));
V(SC_DESIRED_ACCESS, offsetof(IO_SECURITY_CONTEXT, DesiredAccess));

V(DD_SIZE, sizeof(DEVICE_DESCRIPTION));
V(DD_VERSION, offsetof(DEVICE_DESCRIPTION, Version));
V(DD_MASTER, offsetof(DEVICE_DESCRIPTION, Master));
V(DD_SCATTER_GATHER, offsetof(DEVICE_DESCRIPTION, ScatterGather));
V(DD_DEMAND_MODE, offsetof(DEVICE_DESCRIPTION, DemandMode));
V(DD_AUTO_INITIALIZE, offsetof(DEVICE_DESCRIPTION, AutoInitialize));
V(DD_DMA_32_BIT, offsetof(DEVICE_DESCRIPTION, Dma32BitAddresses));
V(DD_IGNORE_COUNT, offsetof(DEVICE_DESCRIPTION, IgnoreCount));
V(DD_BUS_NUMBER, offsetof(DEVICE_DESCRIPTION, BusNumber));
V(DD_DMA_CHANNEL, offsetof(DEVICE_DESCRIPTION, DmaChannel));
V(DD_INTERFACE_TYPE, offsetof(DEVICE_DESCRIPTION, InterfaceType));
V(DD_DMA_WIDTH, offsetof(DEVICE_DESCRIPTION, DmaWidth));
V(DD_DMA_SPEED, offsetof(DEVICE_DESCRIPTION, DmaSpeed));
V(DD_MAXIMUM_LENGTH, offsetof(DEVICE_DESCRIPTION, MaximumLength));
V(DD_DMA_PORT, offsetof(DEVICE_DESCRIPTION, DmaPort));

/* CM_RESOURCE_LIST: bytes to the first descriptor, the descriptor size, and its fields. */
V(CM_LIST_COUNT, offsetof(CM_RESOURCE_LIST, Count));
V(CM_PARTIAL_COUNT, offsetof(CM_RESOURCE_LIST, List[0].PartialResourceList.Count));
V(CM_FIRST_DESCRIPTOR, offsetof(CM_RESOURCE_LIST, List[0].PartialResourceList.PartialDescriptors));
V(CM_DESCRIPTOR_SIZE, sizeof(CM_PARTIAL_RESOURCE_DESCRIPTOR));
V(CM_DESC_TYPE, offsetof(CM_PARTIAL_RESOURCE_DESCRIPTOR, Type));
V(CM_DESC_MEM_START, offsetof(CM_PARTIAL_RESOURCE_DESCRIPTOR, u.Memory.Start));
V(CM_DESC_MEM_LENGTH, offsetof(CM_PARTIAL_RESOURCE_DESCRIPTOR, u.Memory.Length));
V(CM_TYPE_MEMORY, CmResourceTypeMemory);
