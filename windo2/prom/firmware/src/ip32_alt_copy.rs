//! The second copy of the platform file (IP32.c) that sits behind the live one (IP32k.c) in the segment: the
//! configuration tree builder, the clock and power routines and the flash writer of an older release. No call
//! reaches it. The routines are checked against SGI's by the Unicorn comparison in
//! `tests/record/ip32_alt_copy_compare.py`, which needs the build with the `fixture` feature.

use crate::config_tree_core::ext::{component_template, r32, static_addr, w32};
use crate::config_tree_core::{IDENT, KEY, TYPE};
use crate::hw::{r8, w8};
use crate::ip32_alt_copy_regs::*;
use crate::regs::{ISA_REG_A, ISA_REG_B, ISA_REG_C, ISA_REG_STRIDE, ISA_WINDOW, MACE_ISA_MISC};
use crate::rt::Global;
use crate::start::{FIRST_START, ISA_READY};

// 0x8104f850 and 0x8104f87c
const MSG_MALLOC_FAILED: &[u8] = b"Cannot malloc %s component of config tree.\n\0";
const MSG_INCOMPLETE: &[u8] = b"Incomplete config tree -- cannot continue.\n\0";
// 0x8104f8a8 to 0x8104f8c8
const CONSOLE_VIDEO: &[u8] = b"video()\0";
const CONSOLE_SERIAL0: &[u8] = b"serial(0)\0";
const CONSOLE_KEYBOARD: &[u8] = b"keyboard()\0";
const CONSOLE_POINTER: &[u8] = b"pointer()\0";
// 0x8104f8d4, 0x8104f8fc and 0x8104f928
const MSG_HARD_RESET_FAILED: &[u8] = b"cpu_harreset: Can not reset the system\n\0";
const MSG_SOFT_RESET_FAILED: &[u8] = b"cpu_softreset: Can not reset the system\n\0";
const MSG_POWER_STAYED_ON: &[u8] = b" *** Power supply did not shut down ***\n\0";
// 0x8104f97c to 0x8104fa4c: identifiers by PRId family (the leading space is in the firmware's string).
const NAME_UNKNOWN: &[u8] = b"MIPS-?????\0";
const NAME_UNKNOWN_FPU: &[u8] = b"MIPS-?????FPC\0";
const NAME_RM7000: &[u8] = b" QED-RM7000\0";
const NAME_RM7000_FPU: &[u8] = b" QED-RM7000FPC\0";
// 0x8104fa5c to 0x8104fac4: what the assertions name, and the file they report.
const FILE: &[u8] = b"IP32.c\0";
const ASSERT_IMPOSSIBLE: &[u8] = b"0\0";
const ASSERT_ROOT: &[u8] = b"root\0";
const ASSERT_CPU: &[u8] = b"cpu\0";
const ASSERT_FPU: &[u8] = b"fpu\0";
const ASSERT_CACHE: &[u8] = b"cache\0";
const ASSERT_MEM: &[u8] = b"mem\0";
// 0x8104facc and 0x8104fae4
const FOUR_WORDS_FORMAT: &[u8] = b"%08x %08x %08x %08x\n\0";
const ASSERT_FORMAT: &[u8] = b"assertion failure (%s) in file %s at line %d\n\0";
// 0x8104fb14 to 0x8104fbcc: the version segment search.
const MSG_CURRENT_SEGMENT: &[u8] = b"Current segment = %s\n\0";
const SEGMENT_VERSION: &[u8] = b"version\0";
const MSG_SEGMENT_ADDRESS: &[u8] = b"the version segment address = 0x%0x\n\0";
const MSG_BODY_ADDRESS: &[u8] = b"the version body    address = 0x%0x\n\0";
const MARKER: &[u8] = b"VSEGOK\0";
const MSG_FOUND_MARKER: &[u8] = b"Found VSEGOK at location 0x%0x\n\0";
const ASSERT_NOT_FOUND: &[u8] = b"IMPOSSIBLE\0";

/// The memory size this copy's size routine stores for the routines that ask later (SGI's word at 0x81062590).
#[cfg_attr(feature = "fixture", used)]
pub static MEMORY_SIZE_CACHE: Global<u32> = Global::new(0);

fn isa_reg(n: u32) -> u32 {
    ISA_WINDOW + n * ISA_REG_STRIDE
}

/// 0x81022c40: send one character to the polled serial transmitter.
pub fn ip32_alt_copy_fn_022c40(c: u32) {
    ext::alt_serial_tx_raw(c & 0xff);
}

/// 0x81022c64: say which component of the tree could not be allocated, and that the tree is unusable.
pub fn ip32_alt_copy_fn_022c64(component: u32) {
    ext::alt_printf1(MSG_MALLOC_FAILED.as_ptr(), component);
    ext::alt_printf0(MSG_INCOMPLETE.as_ptr());
}

/// 0x81022c98 to 0x81022cc8: the four console names.
pub fn unlisted_code_022c98() -> *const u8 {
    CONSOLE_VIDEO.as_ptr()
}
pub fn console_name_serial0() -> *const u8 {
    CONSOLE_SERIAL0.as_ptr()
}
pub fn console_name_keyboard() -> *const u8 {
    CONSOLE_KEYBOARD.as_ptr()
}
pub fn console_name_pointer() -> *const u8 {
    CONSOLE_POINTER.as_ptr()
}

/// 0x81022cc8: the board's address into `out`, after the hook SGI runs on a start that is not the first.
pub fn ip32_alt_copy_fn_022cc8(out: *mut u8) {
    if *FIRST_START.get() == 0 {
        crate::crash_hooks::crash_hooks_fn_002af0();
    }
    ext::alt_get_eaddr(out);
}

/// 0x81022d00: the lower-case hex digit for 0 to 15.
pub fn unlisted_code_022d00(n: i16) -> u8 {
    (if n < 10 { n + 48 } else { n + 87 }) as u8
}

/// 0x81022d30: the board's address into `buf` as `xx:xx:xx:xx:xx:xx`; the caller's buffer supplies the terminator.
pub fn ip32_alt_copy_fn_022d30(buf: *mut u8) {
    let mut mac = [0u8; 6];
    ext::alt_get_eaddr(mac.as_mut_ptr());
    for (i, &b) in mac.iter().enumerate() {
        unsafe {
            *buf.add(3 * i) = ext::alt_hex_digit_char(i16::from(b >> 4));
            *buf.add(3 * i + 1) = ext::alt_hex_digit_char(i16::from(b & 0xf));
            if i < 5 {
                *buf.add(3 * i + 2) = b':';
            }
        }
    }
}

/// 0x81022ddc: ask CRIME for a hard reset. The request does not return; the panic is stock's, for a reset that did.
pub fn cpu_harreset_022ddc() {
    ext::alt_hard_reset_request();
    ext::alt_panic(MSG_HARD_RESET_FAILED.as_ptr());
}

/// 0x81022e08: as `cpu_harreset_022ddc` for the soft reset.
pub fn cpu_softreset_022e08() {
    ext::alt_soft_reset_request();
    ext::alt_panic(MSG_SOFT_RESET_FAILED.as_ptr());
}

/// 0x81022e34: a return and nothing else.
pub fn unlisted_return_stub_022e34() {}

/// 0x81022e3c: take the ISA chips out of reset: two read-modify-writes of register A with a bus sync between,
/// three more of the other two, then say the set-up has run.
pub fn ip32_alt_copy_fn_022e3c() {
    let a = isa_reg(ISA_REG_A);
    w8(a, (r8(a) & 0xbf | 0x20) | 0x10);
    ext::alt_io_sync_stub();
    w8(isa_reg(ISA_REG_C), r8(isa_reg(ISA_REG_C)) & 0xfd);
    w8(isa_reg(ISA_REG_C), r8(isa_reg(ISA_REG_C)) | 0x81);
    w8(isa_reg(ISA_REG_B), r8(isa_reg(ISA_REG_B)) & 0xfc);
    w8(a, r8(a) & 0xef);
    ext::alt_io_sync_stub();
    *ISA_READY.get() = 1;
}

/// 0x81022eb8: drop the supply through the clock chip, over and over; `wake` non-zero also enables the wake-up.
/// This copy has no front-panel step before it asks.
pub fn ip32_alt_copy_fn_022eb8(wake: u32) -> ! {
    let a = isa_reg(ISA_REG_A);
    let idle = r8(a) & 0xbf | 0x20;
    let enables = isa_reg(ISA_REG_C);
    let control = isa_reg(ISA_REG_B);
    loop {
        w8(a, idle | BANK_SELECT);
        ext::alt_io_sync_stub();
        if wake == 0 {
            w8(enables, r8(enables) & 0xfd);
            w8(enables, r8(enables) | 0x81);
        } else {
            w8(enables, r8(enables) | 0x83);
        }
        loop {
            w8(control, r8(control) & !POWER_FLAGS);
            ext::alt_io_sync_stub();
            ext::alt_delay_us(POWER_WAIT_US);
            if r8(control) & POWER_FLAGS == 0 {
                break;
            }
        }
        w8(control, r8(control) | POWER_PIN_OFF);
        w8(a, idle);
        ext::alt_io_sync_stub();
        ext::alt_delay_us(POWER_WAIT_US);
        ext::alt_printf0(MSG_POWER_STAYED_ON.as_ptr());
        ext::alt_delay_us(POWER_WAIT_US);
    }
}

/// 0x81022ff0: unless this is a first start before the ISA set-up has run, and when the clock reports a request:
/// switch to the extended bank, read and clear the power-key flags, switch back, and power off if the key was pressed.
pub fn ip32_alt_copy_fn_022ff0() {
    if *ISA_READY.get() == 0 && *FIRST_START.get() != 0 {
        return;
    }
    if r8(isa_reg(RTC_STATUS)) & REQUEST_FLAG == 0 {
        return;
    }
    let a = isa_reg(ISA_REG_A);
    w8(a, r8(a) | BANK_SELECT);
    ext::alt_io_sync_stub();
    let flags = r8(isa_reg(ISA_REG_B));
    w8(isa_reg(ISA_REG_B), r8(isa_reg(ISA_REG_B)) & !POWER_FLAGS);
    w8(a, r8(a) & !BANK_SELECT);
    ext::alt_io_sync_stub();
    if flags & POWER_KEY != 0 {
        ext::alt_power_off(0);
    }
}

/// 0x8102308c: the Count rate in Hz, measured and rounded to the nearest of this copy's shorter table of clocks.
pub fn ip32_alt_copy_fn_02308c() -> u32 {
    let mut ticks = 0u32;
    let count = ext::alt_measure_count_rate(&mut ticks);
    if ticks == 0 {
        crate::unreached("ip32_alt_copy_fn_02308c");
    }
    let rate = (TIMER_HZ / ticks).wrapping_mul(count) as i32;
    let distance = |known: i32| if known < rate { rate.wrapping_sub(known) } else { known.wrapping_sub(rate) };
    let (mut best, mut best_distance) = (0, distance(KNOWN_RATES[0]));
    for (i, &known) in KNOWN_RATES.iter().enumerate().skip(1) {
        let d = distance(known);
        if best_distance == -1 || d < best_distance {
            best = i;
            best_distance = d;
        }
    }
    let last = KNOWN_RATES[KNOWN_RATES.len() - 1];
    if last < rate && rate.wrapping_sub(last) >= BEYOND_TABLE {
        rate as u32
    } else {
        KNOWN_RATES[best] as u32
    }
}

/// 0x8102324c: write `word` most significant byte first from `dst`; `*state` counts the bytes since the page began,
/// and the byte that makes it 256 is read back after a wait until it matches.
pub fn unlisted_code_02324c(dst: u32, word: u32, state: *mut u32) {
    let mut count = unsafe { state.read() };
    for (i, byte) in word.to_be_bytes().into_iter().enumerate() {
        let at = (dst + i as u32) as *mut u8;
        count = count.wrapping_add(1);
        unsafe { at.write_volatile(byte) };
        if count == PAGE_BYTES {
            loop {
                let mut spin = PAGE_SPIN;
                while spin > 0 {
                    spin = core::hint::black_box(spin) - 1;
                }
                if unsafe { at.read_volatile() } == byte {
                    count = 0;
                    break;
                }
            }
        }
    }
    unsafe { state.write(count) };
}

/// 0x810232bc: the finish step of this copy's flash table: a return and nothing else.
pub fn unlisted_return_stub_0232bc() {}

/// 0x810232c4: set or clear bit 0 of the MACE ISA ring's miscellaneous word.
pub fn ip32_alt_copy_fn_0232c4(on: u32) {
    let v = ext::alt_read64(MACE_ISA_MISC);
    let lo = if on != 0 { v as u32 | MISC_BIT0 } else { v as u32 & !MISC_BIT0 };
    ext::alt_write64((v >> 32) as u32, lo, MACE_ISA_MISC);
}

/// 0x81023330: the smallest `n` with `1 << n` at least `value`; 0 for a value below 2.
pub fn ip32_alt_copy_fn_023330(value: i32) -> u32 {
    let (mut bits, mut power) = (0, 1i32);
    if value >= 2 {
        loop {
            power = power.wrapping_shl(1);
            bits += 1;
            if power >= value {
                break;
            }
        }
    }
    bits
}

/// 0x81023358: one step of the CRC-8 shift register fed `bit`, on the byte at `crc`.
pub fn unlisted_code_023358(bit: u32, crc: *mut u8) {
    let v = u32::from(unsafe { crc.read() });
    let feedback = (bit ^ v) & 1;
    let next = (v >> 1) & 0x73 | feedback << 7 | (((v >> 3) & 1) ^ feedback) << 2 | (((v >> 4) & 1) ^ feedback) << 3;
    unsafe { crc.write(next as u8) };
}

/// The processor's identifier for a PRId family.
fn cpu_name(family: u32) -> &'static [u8] {
    match family {
        FAMILY_R4400 => b"MIPS-R4400\0",
        FAMILY_R10000 => b"MIPS-R10000\0",
        FAMILY_R12000 => b"MIPS-R12000\0",
        FAMILY_R4600 => b"MIPS-R4600\0",
        FAMILY_R4700 => b"MIPS-R4700\0",
        FAMILY_R5000 => b"MIPS-R5000\0",
        FAMILY_RM7000 => NAME_RM7000,
        _ => NAME_UNKNOWN,
    }
}

/// The floating-point unit's identifier for a PRId family.
fn fpu_name(family: u32) -> &'static [u8] {
    match family {
        FAMILY_R4400 => b"MIPS-R4400FPC\0",
        FAMILY_R10000 => b"MIPS-R10000FPC\0",
        FAMILY_R12000 => b"MIPS-R12000FPC\0",
        FAMILY_R4600 => b"MIPS-R4600FPC\0",
        FAMILY_R4700 => b"MIPS-R4700FPC\0",
        FAMILY_R5000 => b"MIPS-R5000FPC\0",
        FAMILY_RM7000 => NAME_RM7000_FPU,
        _ => NAME_UNKNOWN_FPU,
    }
}

/// 0x810233ac: name the processor node for the CPU running and give it key 0.
pub fn ip32_alt_copy_fn_0233ac(node: u32) {
    let family = ext::alt_read_prid_normalised() >> 8;
    w32(node + IDENT, static_addr(cpu_name(family)));
    w32(node + KEY, 0);
}

/// 0x81023478: name the floating-point node for the CPU running.
pub fn ip32_alt_copy_fn_023478(node: u32) {
    let family = ext::alt_read_prid_normalised() >> 8;
    w32(node + IDENT, static_addr(fpu_name(family)));
}

/// 0x81023540: the memory node's key: the memory size in 4 KB pages, after the initial free ranges are made.
pub fn ip32_alt_copy_fn_023540(node: u32) {
    ext::alt_create_initial_free_memory();
    w32(node + KEY, ext::alt_memory_size_bytes() >> PAGE_SHIFT);
}

/// 0x81023574: a cache node's key from the geometry the CPU set-up recorded: one line per block, log2 of the
/// line size, log2 of the size in pages. A type other than the three it knows asserts.
pub fn ip32_alt_copy_fn_023574(node: u32) {
    use crate::cpu::{DCACHE_LINE, DCACHE_SIZE, ICACHE_LINE, ICACHE_SIZE, SCACHE_LINE, SCACHE_SIZE};
    let (line, size) = match r32(node + TYPE) {
        TYPE_PRIMARY_ICACHE => (*ICACHE_LINE.get(), *ICACHE_SIZE.get()),
        TYPE_PRIMARY_DCACHE => (*DCACHE_LINE.get(), *DCACHE_SIZE.get()),
        TYPE_SECONDARY_CACHE => (*SCACHE_LINE.get(), *SCACHE_SIZE.get()),
        _ => {
            ext::alt_assert_fail(ASSERT_IMPOSSIBLE.as_ptr(), FILE.as_ptr(), 840);
            // Stock stores whatever its stack held.
            w32(node + KEY, 0);
            return;
        }
    };
    let line_bits = ip32_alt_copy_fn_023330(line as i32) & 0xff;
    let size_bits = ip32_alt_copy_fn_023330((size >> PAGE_SHIFT) as i32) & 0xffff;
    w32(node + KEY, 1 << 24 | line_bits << 16 | size_bits);
}

/// A component template: class, type, flags, version and revision, key, affinity, data size, identifier length
/// and address, as SGI's statics hold them.
fn template(class: u32, ty: u32, affinity: u32, ident_length: u32, ident: &'static [u8]) -> u32 {
    let ident = if ident.is_empty() { 0 } else { static_addr(ident) };
    component_template([class, ty, 0, VERSION_REVISION, 0, affinity, 0, ident_length, ident])
}

/// A child of `parent` from a template, or `None` after the assertion.
fn add(parent: u32, template: u32, what: &'static [u8], line: u32) -> Option<u32> {
    let node = ext::alt_add_child(parent, template);
    if node == 0 {
        ext::alt_assert_fail(what.as_ptr(), FILE.as_ptr(), line);
        return None;
    }
    Some(node)
}

/// 0x81023664: add the root node (the system) to the empty tree; 0 after an assertion when it cannot.
pub fn ip32_alt_copy_fn_023664() -> u32 {
    let root = ext::alt_add_child(0, template(CLASS_SYSTEM, TYPE_SYSTEM, 0, 9, b"SGI-IP32\0"));
    if root == 0 {
        ext::alt_assert_fail(ASSERT_ROOT.as_ptr(), FILE.as_ptr(), 857);
    }
    root
}

/// 0x810236bc: an installer: the processor under `parent`, then its floating-point unit, its first-level caches,
/// its second-level cache if the CPU set-up found one, and the memory, all as children of the processor.
pub fn ip32_alt_copy_fn_0236bc(parent: u32) {
    // After a failed assertion stock goes on with a null node and stores through it; here the installer stops.
    let Some(cpu) = add(parent, template(CLASS_PROCESSOR, TYPE_CPU, 1, 0xb, b"MIPS-R4000\0"), ASSERT_CPU, 880) else {
        return;
    };
    ip32_alt_copy_fn_0233ac(cpu);
    let Some(fpu) = add(cpu, template(CLASS_PROCESSOR, TYPE_FPU, 1, 0xe, b"MIPS-R4000FPC\0"), ASSERT_FPU, 885) else {
        return;
    };
    ip32_alt_copy_fn_023478(fpu);
    let cache = || template(CLASS_CACHE, TYPE_PRIMARY_ICACHE, 1, 0, b"");
    let Some(icache) = add(cpu, cache(), ASSERT_CACHE, 890) else { return };
    ip32_alt_copy_fn_023574(icache);
    let Some(dcache) = add(cpu, cache(), ASSERT_CACHE, 894) else { return };
    w32(dcache + TYPE, TYPE_PRIMARY_DCACHE);
    ip32_alt_copy_fn_023574(dcache);
    if *crate::cpu::SCACHE_SIZE.get() != 0 || *crate::cpu::SCACHE_SIZE_COPY.get() != 0 {
        let Some(scache) = add(cpu, cache(), ASSERT_CACHE, 910) else { return };
        w32(scache + TYPE, TYPE_SECONDARY_CACHE);
        ip32_alt_copy_fn_023574(scache);
    }
    let Some(mem) = add(cpu, template(CLASS_MEMORY, TYPE_MEMORY, 1, 0, b""), ASSERT_MEM, 917) else {
        return;
    };
    ip32_alt_copy_fn_023540(mem);
}

/// 0x81023888: nothing, answering 0.
pub fn ip32_alt_copy_fn_023888() -> u32 {
    0
}

/// 0x81023890: the total memory in bytes from the eight bank registers, read as word pairs. Bank 0 gives 32 or
/// 128 MB; each later bank that reads differently from bank 0 adds the same by its own bit 8. The size is also kept.
pub fn unlisted_code_023890() -> u32 {
    use crate::memory_sizing_regs::{BANK_COUNT, BANK_STEP, CRIME_BANK0};
    let part = |low: u32| if low & BANK_128MB != 0 { 128 * MB } else { 32 * MB };
    let first_low = r32(CRIME_BANK0 + 4);
    let first_high = r32(CRIME_BANK0);
    let mut total = part(first_low);
    for bank in 1..BANK_COUNT {
        let at = CRIME_BANK0 + bank * BANK_STEP;
        let (high, low) = (r32(at), r32(at + 4));
        if high != first_high || low != first_low {
            total = total.wrapping_add(part(low));
        }
    }
    *MEMORY_SIZE_CACHE.get() = total;
    total
}

/// 0x81023ad4: free memory for the first two pages and for page 2 up to the size or 256 MB, then the firmware's
/// own ranges.
pub fn ip32_alt_copy_fn_023ad4() {
    let base = ip32_alt_copy_fn_023888();
    let limited = core::cmp::min(ext::alt_memory_size_bytes() as i32, FREE_MEMORY_LIMIT) as u32;
    let pages = (limited.wrapping_add(0xfff) >> PAGE_SHIFT).wrapping_sub(2);
    ext::alt_add_free_descriptor(base + 0x2000, pages, FREE_MEMORY);
    ext::alt_add_free_descriptor(0, 2, FREE_MEMORY);
    if *FIRST_START.get() != 0 {
        // The range's bounds are the zero of SGI's link: an empty permanent range.
        ext::alt_split_descriptor_type(0, 0, FIRMWARE_PERMANENT);
    } else {
        ext::alt_split_descriptor_type(FIRMWARE_PERMANENT_BASE, FIRMWARE_PERMANENT_PAGES, FIRMWARE_PERMANENT);
    }
    ext::alt_split_descriptor_type(FIRMWARE_TEMPORARY_BASE, FIRMWARE_TEMPORARY_PAGES, FIRMWARE_TEMPORARY);
}

/// 0x81023bac: print four words as hex, one line, straight to the console.
pub fn ip32_alt_copy_fn_023bac(a: u32, b: u32, c: u32, d: u32) {
    let mut line = [0u8; 80];
    ext::alt_sprintf4(line.as_mut_ptr(), FOUR_WORDS_FORMAT.as_ptr(), a, b, c, d);
    ext::alt_puts_raw_console(line.as_ptr());
}

/// 0x81023c04: report a failed assertion through `panic`; the formatted text is its format string.
pub fn ip32_alt_copy_fn_023c04(expr: *const u8, file: *const u8, line: u32) {
    let mut text = [0u8; 128];
    ext::alt_sprintf3(text.as_mut_ptr(), ASSERT_FORMAT.as_ptr(), expr as usize as u32, file as usize as u32, line);
    ext::alt_panic(text.as_ptr());
}

/// 0x81023c4c: put `lamps` in the MACE ISA ring's miscellaneous word in place of the two lamp bits (not masked).
pub fn ip32_alt_copy_fn_023c4c(lamps: u32) {
    let v = ext::alt_read64(MACE_ISA_MISC);
    ext::alt_write64((v >> 32) as u32, v as u32 & !MISC_LAMPS | lamps, MACE_ISA_MISC);
}

/// 0x81023cd4: the address after the marker in the version segment's body. Every segment name is printed as it is
/// tried; the search stops at an assertion when no segment has the marker.
pub fn ip32_alt_copy_fn_023cd4() -> u32 {
    let area = &crate::flash_segment_find::FLASH_AREA;
    let mut segment = ext::alt_next_segment_header(area, core::ptr::null());
    while !segment.is_null() {
        let name = segment as usize as u32 + SEGMENT_NAME;
        ext::alt_printf1(MSG_CURRENT_SEGMENT.as_ptr(), name);
        if ext::alt_strcmp(name, static_addr(SEGMENT_VERSION)) == 0 {
            ext::alt_printf1(MSG_SEGMENT_ADDRESS.as_ptr(), segment as usize as u32);
            let body = segment as usize as u32 + SEGMENT_BODY;
            ext::alt_printf1(MSG_BODY_ADDRESS.as_ptr(), body);
            for offset in 0..MARKER_SEARCH {
                let at = body + offset;
                if ext::alt_strcmp(at, static_addr(MARKER)) == 0 {
                    let found = at + MARKER_PAYLOAD;
                    ext::alt_printf1(MSG_FOUND_MARKER.as_ptr(), found);
                    return found;
                }
            }
            // After the assertion stock goes on to the next segment; here the search stops.
            ext::alt_assert_fail(ASSERT_NOT_FOUND.as_ptr(), FILE.as_ptr(), 1123);
            return 0;
        }
        segment = ext::alt_next_segment_header(area, segment);
    }
    ext::alt_assert_fail(ASSERT_NOT_FOUND.as_ptr(), FILE.as_ptr(), 1126);
    0
}

/// The calls the copy makes out of its own code. The fixture build keeps each as a global symbol of its own, so the
/// comparison can stop at it and see every argument (a call with one constant argument would lose it).
mod ext {
    use crate::flash_segment_find::FlashArea;

    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_serial_tx_raw(c: u32) {
        crate::console_serial::serial_tx_raw(c as u8);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_printf0(fmt: *const u8) {
        unsafe { crate::libc_stdio::printf_console(fmt) };
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_printf1(fmt: *const u8, a: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt, a) };
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_sprintf3(dst: *mut u8, fmt: *const u8, a: u32, b: u32, c: u32) {
        unsafe { crate::libc_stdio::sprintf(dst, fmt, a, b, c) };
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_sprintf4(dst: *mut u8, fmt: *const u8, a: u32, b: u32, c: u32, d: u32) {
        unsafe { crate::libc_stdio::sprintf(dst, fmt, a, b, c, d) };
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_puts_raw_console(s: *const u8) {
        crate::console_raw_output::puts_raw_console(s);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_panic(fmt: *const u8) {
        crate::panic_libsc_misc::panic(fmt, &[]);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_assert_fail(expr: *const u8, file: *const u8, line: u32) {
        crate::assert_panic::assert_fail(expr, file, line);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_hard_reset_request() {
        crate::hw_primitives::blink_error_forever_b()
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_soft_reset_request() {
        crate::hw_primitives::blink_error_forever_a()
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_io_sync_stub() {
        crate::hw_primitives::io_sync_stub();
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_delay_us(us: u32) {
        crate::hw_primitives::delay_us(us);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_power_off(wake: u32) -> ! {
        crate::power_off_reset::power_off(wake)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_read64(addr: u32) -> u64 {
        crate::hw_primitives::read64_split(addr)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_write64(hi: u32, lo: u32, addr: u32) {
        crate::hw_primitives::write64_join(hi, lo, addr);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_get_eaddr(out: *mut u8) {
        crate::ds2502_onewire::ds2502_get_eaddr(out);
    }
    pub fn alt_hex_digit_char(n: i16) -> u8 {
        crate::ds2502_onewire::hex_digit_char(n)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_measure_count_rate(ticks: &mut u32) -> u32 {
        crate::cpu_clock::measure_count_rate(ticks)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_read_prid_normalised() -> u32 {
        crate::cpu_regs_access::read_prid_normalised()
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_create_initial_free_memory() {
        crate::memory_sizing::create_initial_free_memory();
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_memory_size_bytes() -> u32 {
        crate::memory_sizing::memory_size_bytes()
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_add_free_descriptor(addr: u32, pages: u32, ty: u32) {
        crate::memory_descriptors::add_free_descriptor(addr, pages, ty);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_split_descriptor_type(addr: u32, pages: u32, ty: u32) {
        crate::memory_descriptors::split_descriptor_type(addr, pages, ty);
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_add_child(parent: u32, template: u32) -> u32 {
        crate::config_tree_core::AddChild(parent, template, 0)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_next_segment_header(area: &FlashArea, cur: *const u8) -> *const u8 {
        crate::flash_segment_find::next_segment_header(area, cur)
    }
    #[cfg_attr(feature = "fixture", inline(never))]
    #[cfg_attr(feature = "fixture", unsafe(no_mangle))]
    pub fn alt_strcmp(a: u32, b: u32) -> i32 {
        crate::libc_string_mem::strcmp(a as usize as *const u8, b as usize as *const u8)
    }
}

/// The fixture build keeps the routines nothing in the image calls, so the comparison can enter each one.
#[cfg(feature = "fixture")]
struct Keep([*const (); 34]);
#[cfg(feature = "fixture")]
unsafe impl Sync for Keep {}
#[cfg(feature = "fixture")]
#[used]
static KEEP: Keep = Keep([
    ip32_alt_copy_fn_022c40 as *const (),
    ip32_alt_copy_fn_022c64 as *const (),
    unlisted_code_022c98 as *const (),
    console_name_serial0 as *const (),
    console_name_keyboard as *const (),
    console_name_pointer as *const (),
    ip32_alt_copy_fn_022cc8 as *const (),
    unlisted_code_022d00 as *const (),
    ip32_alt_copy_fn_022d30 as *const (),
    cpu_harreset_022ddc as *const (),
    cpu_softreset_022e08 as *const (),
    unlisted_return_stub_022e34 as *const (),
    ip32_alt_copy_fn_022e3c as *const (),
    ip32_alt_copy_fn_022eb8 as *const (),
    ip32_alt_copy_fn_022ff0 as *const (),
    ip32_alt_copy_fn_02308c as *const (),
    unlisted_code_02324c as *const (),
    unlisted_return_stub_0232bc as *const (),
    ip32_alt_copy_fn_0232c4 as *const (),
    ip32_alt_copy_fn_023330 as *const (),
    unlisted_code_023358 as *const (),
    ip32_alt_copy_fn_0233ac as *const (),
    ip32_alt_copy_fn_023478 as *const (),
    ip32_alt_copy_fn_023540 as *const (),
    ip32_alt_copy_fn_023574 as *const (),
    ip32_alt_copy_fn_023664 as *const (),
    ip32_alt_copy_fn_0236bc as *const (),
    ip32_alt_copy_fn_023888 as *const (),
    unlisted_code_023890 as *const (),
    ip32_alt_copy_fn_023ad4 as *const (),
    ip32_alt_copy_fn_023bac as *const (),
    ip32_alt_copy_fn_023c04 as *const (),
    ip32_alt_copy_fn_023c4c as *const (),
    ip32_alt_copy_fn_023cd4 as *const (),
]);
