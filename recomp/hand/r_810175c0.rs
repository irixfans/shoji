extern "C" {
    fn dispatch_interrupts();
}

/// Called by the runtime's exception entry: keeps SGI's record and register frame around the handler.
///
/// # Safety
/// Only the runtime's exception entry may call it, with the frame it saved.
#[no_mangle]
pub unsafe extern "C" fn recomp_exception(saved: &mut recomp_rt::Frame) {
    use core::ptr::{read_volatile, write_volatile};
    use recomp_rt::{mfc0, mtc0};

    const RECORD: u32 = 0x8106_1838;
    let record = |offset: u32| (RECORD + offset) as *mut u32;

    write_volatile(record(0x3c), saved.regs[31] as u32);
    write_volatile(record(0x08), saved.regs[1] as u32);
    write_volatile(record(0x0c), saved.regs[2] as u32);

    // `break 1` belongs to a debugger when the parameter block names its hook
    if saved.cause & 0x7c == 9 << 2 {
        let slot = saved.epc + if saved.cause >> 31 != 0 { 4 } else { 0 };
        if read_volatile(slot as *const u32) == 0x0001_000d {
            let block = read_volatile(0x8000_1010 as *const u32);
            let hook = if block == 0 { 0 } else { read_volatile((block + 4) as *const u32) };
            if hook != 0 {
                saved.resume = hook as usize;
                return;
            }
        }
    }

    write_volatile(record(0x20), 1);
    write_volatile(record(0x04), saved.epc as u32);
    write_volatile(record(0x1c), saved.status as u32);
    write_volatile(record(0x10), saved.bad_vaddr as u32);
    write_volatile(record(0x14), saved.cause as u32);
    write_volatile(record(0x18), saved.regs[29] as u32);
    write_volatile(record(0x50), mfc0::<27>());
    write_volatile(record(0x54), mfc0::<30>());

    // the R4600, R4700, R5000, RM5200 and RM7000 have no watch registers or extended context
    let watch = !matches!(mfc0::<15>() & 0xff00, 0x2000 | 0x2100 | 0x2300 | 0x2700 | 0x2800);
    let nested = read_volatile(record(0x24));
    write_volatile(record(0x28), nested);
    if nested != 1 {
        write_volatile(record(0x24), 1);
        let base = match read_volatile(record(0x48)) {
            0 => RECORD + 0x200,
            set => set,
        };
        let frame = |offset: u32| (base + offset) as *mut u32;
        // iterators, not indexing: a bounds check would pull the whole of `core` into the image
        for (n, &register) in saved.regs.iter().enumerate() {
            let value = match n {
                0 => 0,
                26 => 0xbad0_0bad,
                27 => 0xbad1_1bad,
                _ => register as u32,
            };
            write_volatile(frame(4 * n as u32), value);
        }
        let words = [
            (0x100, saved.epc as u32),
            (0x104, saved.hi as u32),
            (0x108, saved.lo as u32),
            (0x10c, saved.status as u32),
            (0x110, saved.cause as u32),
            (0x114, mfc0::<10>()),
            (0x118, mfc0::<2>()),
            (0x11c, saved.bad_vaddr as u32),
            (0x120, mfc0::<0>()),
            (0x124, mfc0::<1>()),
            (0x128, mfc0::<4>()),
            (0x12c, 1),
            (0x138, mfc0::<3>()),
            (0x13c, mfc0::<5>()),
            (0x140, mfc0::<6>()),
            (0x144, mfc0::<9>()),
            (0x148, mfc0::<11>()),
            (0x14c, mfc0::<17>()),
            (0x158, mfc0::<26>()),
            (0x15c, read_volatile(record(0x50))),
            (0x160, mfc0::<28>()),
            (0x164, mfc0::<29>()),
            (0x168, read_volatile(record(0x54))),
            (0x16c, mfc0::<16>()),
        ];
        for (offset, value) in words {
            write_volatile(frame(offset), value);
        }
        if watch {
            write_volatile(frame(0x150), mfc0::<18>());
            write_volatile(frame(0x154), mfc0::<19>());
            write_volatile(frame(0x170), mfc0::<20>());
        } else {
            // SGI clears these two in the record, not the frame
            write_volatile(record(0x150), 0);
            write_volatile(record(0x154), 0);
        }
        if saved.status & 1 << 29 != 0 {
            recomp_rt::save_fp(frame(0x80), frame(0x130));
        }
    }

    // interrupts off and out of exception level, so the handler can fault
    mtc0::<12>(mfc0::<12>() & !3);
    dispatch_interrupts();

    // read again: the handler may move the frame it wants restored
    let base = read_volatile(record(0x48));
    let frame = |offset: u32| (base + offset) as *mut u32;
    if read_volatile(frame(0x10c)) & 1 << 29 != 0 {
        mtc0::<12>(mfc0::<12>() | 1 << 29);
        recomp_rt::restore_fp(frame(0x80), frame(0x130));
    }
    for (n, register) in saved.regs.iter_mut().enumerate() {
        if !matches!(n, 0 | 26 | 27) {
            *register = read_volatile(frame(4 * n as u32)) as usize;
        }
    }
    saved.epc = read_volatile(frame(0x100)) as usize;
    saved.hi = read_volatile(frame(0x104)) as usize;
    saved.lo = read_volatile(frame(0x108)) as usize;
    saved.status = read_volatile(frame(0x10c)) as usize;
    mtc0::<0>(read_volatile(frame(0x120)));
    mtc0::<4>(read_volatile(frame(0x128)));
    mtc0::<2>(read_volatile(frame(0x118)));
    mtc0::<10>(read_volatile(frame(0x114)));
    mtc0::<13>(read_volatile(frame(0x110)));
    mtc0::<3>(read_volatile(frame(0x138)));
    mtc0::<5>(read_volatile(frame(0x13c)));
    mtc0::<6>(read_volatile(frame(0x140)));
    mtc0::<11>(read_volatile(frame(0x148)));
    if watch {
        mtc0::<18>(read_volatile(frame(0x150)));
        mtc0::<19>(read_volatile(frame(0x154)));
    }
    mtc0::<28>(read_volatile(frame(0x160)));
    write_volatile(record(0x24), 0);
}
