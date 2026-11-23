//! VideoPort miniport for QEMU's `VGA` card in a Bridge slot (Bochs VBE: frame buffer BAR0, 16-bit mode registers in BAR2),
//! under stock `videoprt.sys` and `framebuf.dll`. One mode, 800x600 at 16 bits: it fits the 1 MiB Bridge window.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;

use nt_bindings::videoport as vp;

#[path = "../../../windy/scsi/src/mem.rs"]
mod mem;

const VENDOR: u16 = 0x1234;
const DEVICE: u16 = 0x1111;
const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const BPP: u32 = 16;
const STRIDE: u32 = WIDTH * BPP / 8;

/// The Bochs VBE registers, 16 bits each, in BAR2.
const VBE_BASE: usize = 0x500;
const VBE_ID: usize = 0;
const VBE_XRES: usize = 1;
const VBE_YRES: usize = 2;
const VBE_BPP: usize = 3;
const VBE_ENABLE: usize = 4;
const ENABLE_LFB: u16 = 0x41;
/// VGA ports 0x3c0 and 0x3da as bytes in BAR2; QEMU draws nothing until the attribute index has bit 5 set.
const VGA_AR: usize = 0x400;
const VGA_STATUS: usize = 0x41a;
const AR_VIDEO_ON: u8 = 0x20;
/// Two words in BAR2: a size (8), then the frame buffer's byte order, which QEMU defaults to the target's.
const QEXT: usize = 0x600;
const QEXT_SIZE: u32 = 8;
const QEXT_LITTLE_ENDIAN: u32 = 0x1e1e_1e1e;
const ID_MASK: u16 = 0xfff0;
const ID_VBE: u16 = 0xb0c0;
/// What BAR2 must span for the registers, and the smallest frame buffer BAR the mode fits.
const REGS_LEN: u32 = 0x1000;
const FB_MIN: u32 = STRIDE * HEIGHT;

#[repr(C)]
pub struct DevExt {
    regs: *mut u16,
    /// Bus address and length of the frame buffer BAR.
    fb: vp::PHYSICAL_ADDRESS,
    fb_len: u32,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

impl DevExt {
    unsafe fn read(&self, index: usize) -> u16 {
        vp::VideoPortReadRegisterUshort(self.regs.byte_add(VBE_BASE + 2 * index))
    }
    unsafe fn write(&self, index: usize, v: u16) {
        vp::VideoPortWriteRegisterUshort(self.regs.byte_add(VBE_BASE + 2 * index), v)
    }
    /// Tells the card that 16-bit pixels are little-endian, as framebuf.dll writes them.
    unsafe fn pixels_little_endian(&self) {
        let q = self.regs.cast::<u8>().add(QEXT).cast::<u32>();
        if vp::VideoPortReadRegisterUlong(q) == QEXT_SIZE {
            vp::VideoPortWriteRegisterUlong(q.add(1), QEXT_LITTLE_ENDIAN);
        }
    }
    unsafe fn video_on(&self) {
        // reading the status port resets the attribute controller's index/data flip-flop
        vp::VideoPortReadRegisterUchar(self.regs.cast::<u8>().add(VGA_STATUS));
        vp::VideoPortWriteRegisterUchar(self.regs.cast::<u8>().add(VGA_AR), AR_VIDEO_ON);
    }
}

/// The device's slot: the first whose vendor and device ids are the card's.
unsafe fn find_slot(e: vp::PVOID) -> Option<u32> {
    (0..32).find(|&slot| {
        let mut id = 0u32;
        let got = vp::VideoPortGetBusData(e, vp::_BUS_DATA_TYPE_PCIConfiguration, slot, (&mut id as *mut u32).cast(), 0, 4);
        got == 4 && id == (DEVICE as u32) << 16 | VENDOR as u32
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
    let Some(mut slot) = find_slot(e) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    // the frame buffer and the register BAR, in whichever order the HAL lists them
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    let (mut vendor, mut device) = (VENDOR, DEVICE);
    let st = vp::VideoPortGetAccessRanges(
        e, 0, ptr::null_mut(), 2, ranges.as_mut_ptr(),
        (&mut vendor as *mut u16).cast(), (&mut device as *mut u16).cast(), &mut slot,
    );
    if st != vp::NO_ERROR as i32 {
        return st;
    }
    let fb = ranges.iter().find(|r| r.RangeLength >= FB_MIN && r.RangeInIoSpace == 0);
    let regs = ranges.iter().find(|r| r.RangeLength == REGS_LEN && r.RangeInIoSpace == 0);
    let (Some(fb), Some(regs)) = (fb, regs) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    let base = vp::VideoPortGetDeviceBase(e, regs.RangeStart, REGS_LEN, 0);
    if base.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    let d = ext(e);
    d.regs = base.cast();
    d.fb = fb.RangeStart;
    d.fb_len = fb.RangeLength;
    if d.read(VBE_ID) & ID_MASK != ID_VBE {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;
    vp::NO_ERROR as i32
}

unsafe extern "C" fn initialize(_e: vp::PVOID) -> vp::BOOLEAN {
    1
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = 0;
    m.VisScreenWidth = WIDTH;
    m.VisScreenHeight = HEIGHT;
    m.ScreenStride = STRIDE;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = BPP;
    m.Frequency = 60;
    m.XMillimeter = 320;
    m.YMillimeter = 240;
    m.NumberRedBits = 5;
    m.NumberGreenBits = 6;
    m.NumberBlueBits = 5;
    m.RedMask = 0xf800;
    m.GreenMask = 0x07e0;
    m.BlueMask = 0x001f;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN;
    m.VideoMemoryBitmapWidth = WIDTH;
    m.VideoMemoryBitmapHeight = HEIGHT;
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

unsafe fn set_mode(d: &DevExt) {
    d.write(VBE_ENABLE, 0);
    d.pixels_little_endian();
    d.write(VBE_XRES, WIDTH as u16);
    d.write(VBE_YRES, HEIGHT as u16);
    d.write(VBE_BPP, BPP as u16);
    d.write(VBE_ENABLE, ENABLE_LFB);
    d.video_on();
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let ok = vp::NO_ERROR as i32;

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = 1;
                n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES | vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => {
            match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
                Some(m) => {
                    mode_info(m);
                    sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                    ok
                }
                None => too_small,
            }
        }
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR) == 0 => {
                set_mode(d);
                ok
            }
            Some(_) => vp::ERROR_INVALID_PARAMETER as i32,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => {
            d.write(VBE_ENABLE, 0);
            ok
        }
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) {
            (Some(req), Some(out)) => {
                let mut len = d.fb_len;
                let mut in_io = 0u32;
                let mut va = req.RequestedVirtualAddress;
                let st = vp::VideoPortMapMemory(e, d.fb, &mut len, &mut in_io, &mut va);
                if st == ok {
                    out.VideoRamBase = va;
                    out.VideoRamLength = len;
                    out.FrameBufferBase = va;
                    out.FrameBufferLength = FB_MIN;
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
    hw.HwStartIO = Some(start_io);
    hw.HwDeviceExtensionSize = size_of::<DevExt>() as u32;
    vp::VideoPortInitialize(driver, registry, &mut hw, ptr::null_mut())
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}
