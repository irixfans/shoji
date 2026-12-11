//! VideoPort miniport for the PsiTech RAD4 in a Bridge slot, under stock `videoprt.sys` and `framebuf.dll`. The board
//! register sequences are in the `rad4` crate; this is the VideoPort glue. The 16 MiB BAR2 is the frame buffer (the
//! bottom 8 MiB) and the board registers; the HAL maps it with a wired page through a Hub big window and returns a
//! pointer, so `framebuf.dll` draws straight into the card with no shadow. The 12 modes whose clock lies inside its PLL range are offered (mode 9's lock is unknown), all
//! 32 bits a pixel; no hardware pointer, interrupt or DMA.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;

use nt_bindings::videoport as vp;
use rad4::{Bus, Mode, BAR0_LEN, BAR2_LEN, DEFAULT_SYNC, FB_LEN, MODES};

#[repr(C)]
pub struct DevExt {
    bar0: *mut u8,
    bar2: *mut u8,
    /// The BAR2 range, as the HAL listed it.
    fb: vp::PHYSICAL_ADDRESS,
    mode: u32,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

impl Bus for DevExt {
    fn bar0_read(&mut self, off: u32) -> u32 {
        unsafe { vp::VideoPortReadRegisterUlong(self.bar0.add(off as usize).cast()) }
    }
    fn bar0_write(&mut self, off: u32, v: u32) {
        unsafe { vp::VideoPortWriteRegisterUlong(self.bar0.add(off as usize).cast(), v) }
    }
    fn bar2_read(&mut self, off: u32) -> u32 {
        unsafe { vp::VideoPortReadRegisterUlong(self.bar2.add(off as usize).cast()) }
    }
    fn bar2_write(&mut self, off: u32, v: u32) {
        unsafe { vp::VideoPortWriteRegisterUlong(self.bar2.add(off as usize).cast(), v) }
    }
}

/// The device's slot and PCI device id: the first on the bus whose ids are a RAD4's or RAD4-KM's.
unsafe fn find_slot(e: vp::PVOID) -> Option<(u32, u16)> {
    (0..32).find_map(|slot| {
        let mut id = 0u32;
        let got = vp::VideoPortGetBusData(e, vp::_BUS_DATA_TYPE_PCIConfiguration, slot, (&mut id as *mut u32).cast(), 0, 4);
        let device = (id >> 16) as u16;
        (got == 4 && id as u16 == rad4::VENDOR && matches!(device, rad4::DEVICE | rad4::DEVICE_KM)).then_some((slot, device))
    })
}

unsafe extern "C" fn find_adapter(
    e: vp::PVOID,
    _context: vp::PVOID,
    _args: vp::PWSTR,
    cfg: vp::PVIDEO_PORT_CONFIG_INFO,
    again: vp::PUCHAR,
) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let Some((mut slot, mut device)) = find_slot(e) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    // BAR0 (the bus interface) and BAR2 (frame buffer and board registers), in whichever order the HAL lists them; the
    // RAD4-KM's keyboard BAR is not ours
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 4] = core::mem::zeroed();
    let mut vendor = rad4::VENDOR;
    let st = vp::VideoPortGetAccessRanges(
        e, 0, ptr::null_mut(), 4, ranges.as_mut_ptr(),
        (&mut vendor as *mut u16).cast(), (&mut device as *mut u16).cast(), &mut slot,
    );
    if st != vp::NO_ERROR as i32 {
        return st;
    }
    let bar0 = ranges.iter().find(|r| r.RangeLength == BAR0_LEN && r.RangeInIoSpace == 0);
    let bar2 = ranges.iter().find(|r| r.RangeLength == BAR2_LEN && r.RangeInIoSpace == 0);
    let (Some(bar0), Some(bar2)) = (bar0, bar2) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    let regs = vp::VideoPortGetDeviceBase(e, bar0.RangeStart, BAR0_LEN, 0);
    let fb = vp::VideoPortGetDeviceBase(e, bar2.RangeStart, BAR2_LEN, 0);
    if regs.is_null() || fb.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    let d = ext(e);
    d.bar0 = regs.cast();
    d.bar2 = fb.cast();
    d.fb = bar2.RangeStart;
    d.mode = 0;

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;
    vp::NO_ERROR as i32
}

/// The bus interface and the RAMDAC's general set-up, once: the mode itself waits for the mode-set request.
unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    rad4::init_bus(d);
    rad4::init_ramdac(d);
    1
}

/// For a bug check: back to the mode the stage left, which the HAL's text screen draws in. The HAL clears the screen itself.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    let d = ext(e);
    if d.mode as usize != rad4::BOOT_MODE {
        d.mode = rad4::BOOT_MODE as u32;
        rad4::program_mode(d, &MODES[rad4::BOOT_MODE], DEFAULT_SYNC);
    }
    rad4::open_mask(d);
    1
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION, index: u32) {
    let mode = &MODES[index as usize];
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = index;
    m.VisScreenWidth = mode.width;
    m.VisScreenHeight = mode.height;
    m.ScreenStride = mode.stride();
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 32;
    m.Frequency = mode.hz;
    m.XMillimeter = 320;
    m.YMillimeter = 240;
    m.NumberRedBits = 8;
    m.NumberGreenBits = 8;
    m.NumberBlueBits = 8;
    m.RedMask = 0x00ff_0000;
    m.GreenMask = 0x0000_ff00;
    m.BlueMask = 0x0000_00ff;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN;
    m.VideoMemoryBitmapWidth = mode.width;
    m.VideoMemoryBitmapHeight = mode.height;
    m.DriverSpecificAttributeFlags = 0;
}

unsafe fn out_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a mut T> {
    if (r.OutputBufferLength as usize) < size_of::<T>() || r.OutputBuffer.is_null() {
        None
    } else {
        Some(&mut *(r.OutputBuffer as *mut T))
    }
}

unsafe fn in_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a T> {
    if (r.InputBufferLength as usize) < size_of::<T>() || r.InputBuffer.is_null() {
        None
    } else {
        Some(&*(r.InputBuffer as *const T))
    }
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let ok = vp::NO_ERROR as i32;
    let n_modes = rad4::offered().count() as u32;

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = n_modes;
                n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => {
            let need = n_modes as usize * size_of::<vp::VIDEO_MODE_INFORMATION>();
            if (r.OutputBufferLength as usize) < need || r.OutputBuffer.is_null() {
                too_small
            } else {
                let out = r.OutputBuffer as *mut vp::VIDEO_MODE_INFORMATION;
                for (k, i) in rad4::offered().enumerate() {
                    mode_info(&mut *out.add(k), i as u32);
                }
                sb.Information = need as u32;
                ok
            }
        }
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) => {
                mode_info(m, d.mode);
                sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) => {
                let flags = vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR;
                let index = m.RequestedMode & !flags;
                if MODES.get(index as usize).is_none_or(|m| !m.offered()) {
                    vp::ERROR_INVALID_PARAMETER as i32
                } else {
                    d.mode = index;
                    let mode: &Mode = &MODES[index as usize];
                    rad4::program_mode(d, mode, DEFAULT_SYNC);
                    if m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY == 0 {
                        rad4::clear(d, mode);
                    } else {
                        rad4::open_mask(d);
                    }
                    ok
                }
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => ok,
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) {
            (Some(req), Some(out)) => {
                let mut len = FB_LEN;
                let mut in_io = 0u32;
                let mut va = req.RequestedVirtualAddress;
                let st = vp::VideoPortMapMemory(e, d.fb, &mut len, &mut in_io, &mut va);
                if st == ok {
                    out.VideoRamBase = va;
                    out.VideoRamLength = len;
                    out.FrameBufferBase = va;
                    out.FrameBufferLength = MODES[d.mode as usize].bytes();
                    sb.Information = size_of::<vp::VIDEO_MEMORY_INFORMATION>() as u32;
                }
                st
            }
            _ => too_small,
        },
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => match in_buf::<vp::VIDEO_MEMORY>(r) {
            Some(m) => vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, ptr::null_mut()),
            None => too_small,
        },
        // no hardware pointer: framebuf.dll draws a software one
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> u32 {
    let mut hw: vp::VIDEO_HW_INITIALIZATION_DATA = core::mem::zeroed();
    hw.HwInitDataSize = size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() as u32;
    hw.AdapterInterfaceType = vp::_INTERFACE_TYPE_PCIBus;
    hw.HwFindAdapter = Some(find_adapter);
    hw.HwInitialize = Some(initialize);
    hw.HwInterrupt = None;
    hw.HwResetHw = Some(reset_hw);
    hw.HwStartIO = Some(start_io);
    hw.HwDeviceExtensionSize = size_of::<DevExt>() as u32;
    vp::VideoPortInitialize(driver, registry, &mut hw, ptr::null_mut())
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
