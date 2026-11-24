//! The Adaptec driver's chip-level handlers: the sequencer pause and the scratch RAM, the SCB
//! queues, the interrupt handlers and the phase handlers for message-in, selection and bus free.
//! SGI's own names (`Ph_*`, the Optima routines) are kept where the firmware gives them.

use crate::scsi_adaptec::{adp_scb_completed, verbose, CURRENT_TARGET};
use crate::scsi_adaptec_negotiate::*;
use crate::scsi_adaptec_ext::*;
use crate::scsi_adaptec_regs::*;
use crate::scsi_adaptec_text::*;
use crate::rt::Global;

/// The second debug switch, for the negotiation handlers.
#[unsafe(no_mangle)]
pub static ADP_VERBOSE_PH: Global<u32> = Global::new(0);

pub(crate) fn verbose_ph() -> bool {
    *ADP_VERBOSE_PH.get() != 0
}

pub(crate) fn rd(base: u32, reg: u32) -> u32 {
    adp_read_u8(base + reg)
}

pub(crate) fn wr(base: u32, reg: u32, v: u32) {
    adp_write_u8(base + reg, v)
}

/// The chip register `reg` of the per-target area, reached through the runtime swap.
pub(crate) fn target_reg(r: u32, index: u32) -> u32 {
    adp_swizzle_helper((adp_swizzle_helper(r) + index) & 0xff)
}

/// A non-initiator-mode command: not supported.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01afe8(_block: u32) -> u32 {
    printf(MSG_NON_INITIATOR, &[]);
    0
}

/// Set the chip's sequencer-interrupt mask bit 1 in the control register, through the pause logic.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01af78(config: u32) {
    let base = rw(config + C_BASE);
    scsi_adaptec_fn_01d2b8(base, adp_read_u8(base + HCNTRL) | 2);
}

/// Clear it again.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01afb0(config: u32) {
    let base = rw(config + C_BASE);
    scsi_adaptec_fn_01d2b8(base, adp_read_u8(base + HCNTRL) & 0xfd);
}

/// Hook slots stock fills with a routine that only returns 0 or 1.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_01b014() -> u32 {
    0
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01ba20() -> u32 {
    0
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_01ba30() -> u32 {
    0
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_01deec() -> u32 {
    1
}

/// Reset controller `number`'s channel and bus with the sequencer paused, if it is attached.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_019868(number: u32) {
    let adapter = crate::scsi_adaptec::adapter(number);
    if adapter != 0 {
        scsi_adaptec_fn_024c08(rw(adapter + A_CONFIG), 1);
    }
}

/// Routines of the tables nothing rebuilt calls yet, and which do nothing.
pub fn scsi_adaptec_fn_019914(_a: u32, _b: u32) {}
pub fn unlisted_code_01dc9c(_a: u32, _b: u32) {}
pub fn unlisted_return_stub_01dd28(_a: u32) {}

/// The word at `p`.
pub fn unlisted_return_stub_025874(p: u32) -> u32 {
    rw(p)
}

/// Set the bits of `value` in the transfer control register, bits 3 and 4 first cleared, pausing the
/// sequencer around the write when it runs.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01cea4(config: u32, value: u32) {
    let base = rw(config + C_BASE);
    let control = rd(base, HCNTRL);
    let paused_here = control & 4 == 0;
    if paused_here {
        scsi_adaptec_fn_01d2b8(base, (control | 4) & 0xff);
    }
    wr(base, SXFRCTL1, ((rd(base, SXFRCTL1) & 0xe7) | value) & 0xff);
    if paused_here {
        scsi_adaptec_fn_01d2b8(base, control);
    }
}

/// Reset the SCSI bus: the external-device-signalled-reset recovery.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01b030(config: u32) {
    let base = rw(config + C_BASE);
    let clear = base + CLRSINT1;
    if adp_read_u8(clear) & 0x20 != 0 {
        loop {
            adp_write_u8(clear, 0x20);
            if adp_read_u8(clear) & 0x20 == 0 {
                break;
            }
        }
    }
    adp_write_u8(base + SCSISEQ, 0);
    if adp_read_u8(base) != 0 {
        adp_reset_bus_helper(base);
    }
    adp_reset_channel(config);
    adp_write_u8(base + SEQADDR0, 0);
    adp_write_u8(base + SEQADDR1, 0);
}

/// Reset the chip's channel: set the registers, say which targets need negotiation and clear the
/// SCB scratch areas.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_reset_channel(config: u32) {
    let base = rw(config + C_BASE);
    wr(base, SCSISEQ, 0);
    wr(base, CLRSINT0, 0xff);
    wr(base, CLRSINT1, 0xff);
    wr(base, SXFRCTL0, 0x12);
    let flags = rw(config + C_FLAGS_0);
    let wide = u32::from(((flags << 12) as i32 >> 31) & 0xff != 0);
    wr(base, SXFRCTL1, ((wide + 6) | (flags & 0x38)) & 0xff);
    wr(base, DFCNTRL, 1);
    wr(base, SIMODE1, 0xa4);
    if verbose_ph() {
        printf(MSG_SETTING_NEGO, &[rb(config + C_MAX_TARGETS)]);
    }
    let mut target: u32 = 0;
    if (rb(config + C_MAX_TARGETS) as i32) > 0 {
        loop {
            if verbose_ph() {
                printf(MSG_TARGET_OPTION, &[target, rb(config + C_OPTIONS + target)]);
            }
            if rb(config + C_OPTIONS + target) & 0x81 != 0 {
                ph_setneednego(target & 0xff, base);
            } else {
                adp_write_u8(base + target_reg(0x23, target), 0);
            }
            target = (target + 1) & 0xff;
            if (target as i32) >= rb(config + C_MAX_TARGETS) as i32 {
                break;
            }
        }
        target = 0;
    }
    let count: u32 = if (rb(config + C_FLAGS_1) as u8 as i8) < 0 { 0x80 } else { 0x10 };
    while (target as i32) < count as i32 {
        adp_helper_k(config, target & 0xff);
        target = (target + 1) & 0xff;
    }
    wr(base, SCBPTR, 0);
}

/// Pulse the SCSI bus reset line, keeping the interrupt masks and the selection registers around it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_reset_bus_helper(base: u32) {
    let simode_b3 = adp_read_u8(base + SCB_SAVE_B3);
    let simode_b2 = adp_read_u8(base + SCB_SAVE_B2);
    let simode0 = adp_read_u8(base + SIMODE0);
    let simode1 = adp_read_u8(base + SIMODE1);
    adp_write_u8(base + SIMODE0, 0);
    adp_write_u8(base + SIMODE1, 0);
    adp_write_u8(base + CLRINT, 0xf);
    adp_write_u8(base + SCSISEQ, 1);
    delay_us(0xfa00);
    adp_write_u8(base + SCSISEQ, 0);
    adp_write_u8(base + CLRSINT1, 0x20);
    adp_write_u8(base + CLRINT, 1);
    adp_write_u8(base + SIMODE0, simode0);
    adp_write_u8(base + SIMODE1, simode1);
    adp_write_u8(base + SCB_SAVE_B3, simode_b3);
    adp_write_u8(base + SCB_SAVE_B2, simode_b2);
    delay_us(0x3e800);
}

/// Mark target `target` as needing negotiation at its next command.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_setneednego(target: u32, base: u32) {
    if verbose_ph() {
        printf(MSG_SET_NEED_NEGO, &[target]);
    }
    adp_write_u8(base + target_reg(0x23, target), 0x8f);
}

/// Selection timed out for the command in `block`: tell the sequencer and end the command.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_int_selto(config: u32, block: u32) {
    let queue = rw(config + C_QUEUE);
    if verbose() {
        printf(MSG_SELTO, &[config, block]);
    }
    let base = rw(config + C_BASE);
    let selected = adp_read_u8(base + SELECTED_TARGET);
    let mut target = selected & 0xff;
    let mut block = block;
    if *CURRENT_TARGET.get() != selected {
        printf(MSG_SELTO_MISMATCH, &[target, *CURRENT_TARGET.get()]);
        target = *CURRENT_TARGET.get() & 0xff;
        block = rw(queue + Q_BLOCKS + target * 4);
        printf(MSG_NEW_SCB, &[target, block]);
    }
    adp_write_u8(base + SCSISEQ, adp_read_u8(base + SCSISEQ) & 0xb7);
    adp_helper_k(config, rb(block + B_TARGET_LUN) >> 4);
    adp_write_u8(base + CLRSINT1, 0x88);
    adp_helper_j(block);
    wb(block + B_SCB_STATUS, 0x11);
    adp_helper_e(block, target & 0xff);
}

/// The bus went free: end the command that was running.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_intfree(config: u32, _block: u32) {
    let base = rw(config + C_BASE);
    let target = *CURRENT_TARGET.get();
    let block = rw(rw(config + C_QUEUE) + Q_BLOCKS + target * 4);
    if verbose() {
        printf(MSG_INT_FREE, &[target & 0xff, block]);
    }
    adp_write_u8(base + DFCNTRL, 1);
    adp_write_u8(base + SXFRCTL0, adp_read_u8(base + SXFRCTL0) | 0x1a);
    adp_write_u8(base + SIMODE1, adp_read_u8(base + SIMODE1) & 0xf7);
    adp_write_u8(base + SXFRCTL_7, 0);
    adp_write_u8(base + CLRSINT1, 8);
    adp_write_u8(base + SEQADDR0, 0);
    adp_write_u8(base + SEQADDR1, 0);
    if block != 0 {
        adp_helper_j(block);
        scsi_adaptec_fn_01dce8(config, target);
        wb(block + B_SCB_STATUS, 0x13);
        adp_helper_e(block, target);
    }
}

/// Clear bit 5 of the selection register after waiting for the bus.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d048(base: u32) {
    scsi_adaptec_fn_01d088(base);
    adp_write_u8(base + SXFRCTL1, adp_read_u8(base + SXFRCTL1) & 0xdf);
}

/// Wait for the bus phase the sequencer left it in; the phase bits, or 0xff when the bus error
/// bits come up first.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d088(base: u32) -> u32 {
    let status = base + SSTAT1;
    loop {
        if adp_read_u8(base) & 1 != 0 {
            while adp_read_u8(base) & 1 != 0 {}
        }
        let mut v = adp_read_u8(status);
        if v & 1 == 0 {
            loop {
                if v & 0x28 != 0 {
                    return 0xff;
                }
                v = adp_read_u8(status);
                if v & 1 != 0 {
                    break;
                }
            }
        }
        adp_write_u8(status, 4);
        let phase = adp_read_u8(base) & 0xe0;
        if phase & 0x40 != 0 {
            if phase == 0x40 {
                return phase;
            }
            if adp_read_u8(status) & 4 != 0 {
                adp_write_u8(base, phase);
                adp_read_u8(base + SCSIDATL);
                continue;
            }
        }
        return phase;
    }
}

/// Fill `n` bytes at `p` with `v`; the count is a halfword counter.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_01d198(p: u32, v: u32, n: u32) {
    let mut i: i32 = 0;
    if (n as i32) > 0 {
        loop {
            i = ((i + 1) << 16) >> 16;
            wb(p + (i as u32).wrapping_sub(1), v & 0xff);
            if i >= n as i32 {
                break;
            }
        }
    }
}

/// Pause the sequencer; say so when it will not stop.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_pause_sequencer(base: u32) {
    let control = base + HCNTRL;
    let v = adp_read_u8(control);
    if v & 4 != 0 {
        return;
    }
    adp_write_u8(control, (v & 0xff) | 4);
    let mut tries: i32 = 0;
    loop {
        delay_us(0x32);
        let v = adp_read_u8(control) & 0xff;
        let timed_out = tries >= 0x9c41;
        tries += 1;
        if timed_out {
            printf(MSG_CANNOT_PAUSE, &[v]);
            return;
        }
        if v & 4 != 0 {
            return;
        }
    }
}

/// Let the sequencer run again if it is paused.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_clear_error_bit(base: u32) {
    let control = base + HCNTRL;
    let v = adp_read_u8(control);
    if v & 4 != 0 {
        adp_write_u8(control, v & 0xff & 0xfb);
        delay_us(0x32);
    }
}

/// Write `v` to the control register, pausing first when the write does not itself pause.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d2b8(base: u32, v: u32) {
    let mut v = v & 0xff;
    if v & 4 == 0 {
        let control = base + HCNTRL;
        let now = adp_read_u8(control);
        if now & 4 == 0 {
            adp_write_u8(control, (now & 0xff) | 4);
            while adp_read_u8(control) & 4 == 0 {}
        }
        if adp_read_u8(base + INTSTAT) & 0xd != 0 {
            v |= 4;
        }
    }
    adp_write_u8(base + HCNTRL, v);
}

/// The interrupt status; 0 and a message when the sequencer is not paused.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_read_intstat(base: u32) -> u32 {
    let control = adp_read_u8(base + HCNTRL);
    if control & 4 != 0 {
        delay_us(0x32);
        adp_read_u8(base + INTSTAT) & 0xff
    } else {
        printf(MSG_NOT_PAUSED, &[control & 0xff]);
        0
    }
}

/// Mark `block`'s target's SCB as in use in the chip's per-target table.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_helper_j(block: u32) {
    let base = rw(rw(block + B_CONFIG) + C_BASE);
    let target = rb(block + B_TARGET_LUN) >> 4;
    let reg = target_reg(0x45, target);
    let v = adp_read_u8(base + reg);
    if v & 0x80 == 0 && v != 0x7f {
        adp_write_u8(base + reg, (v & 0xff) | 0x80);
    }
}

/// Clear target `block`'s bit in the chip's synchronous-negotiation mask and bit 5 of the selection control
/// register.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d458(config: u32, block: u32) {
    if rb(block + B_NEGO_STATE) != 1 {
        return;
    }
    let base = rw(config + C_BASE);
    let target = (rb(block + B_TARGET_LUN) & 0xf0) >> 4;
    if target < 8 {
        let reg = base + NEGO_MASK_LOW;
        adp_write_u8(reg, adp_read_u8(reg) & !(1 << target) & 0xff);
    } else {
        let reg = base + NEGO_MASK_HIGH;
        adp_write_u8(reg, adp_read_u8(reg) & !(1 << (target + 0x18)) & 0xff);
    }
    let reg = base + SXFRCTL0;
    adp_write_u8(reg, adp_read_u8(reg) & 0xdf);
}

/// Select the chip's SCB `index` for the scratch accesses that follow.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_helper_k(config: u32, index: u32) {
    let base = rw(config + C_BASE);
    adp_write_u8(base + SCBPTR, index & 0xff);
    adp_write_u8(base + SCB_BASE_1F, 0xff);
}

/// Mirror of `adp_helper_k` for the hook table.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01dce8(config: u32, index: u32) {
    let index = index & 0xff;
    let block = rw(rw(config + C_QUEUE) + Q_BLOCKS + index * 4);
    adp_helper_k(config, rb(block + B_TARGET_LUN) >> 4);
    let _ = index;
}

/// The queue entry point of the sequencer's work list: hand `block` to the chip as SCB `target`.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_optima_enque(target: u32, block: u32) -> u32 {
    let config = rw(block + B_CONFIG);
    let base = rw(config + C_BASE);
    let queue = rw(config + C_QUEUE);
    let target = target & 0xff;
    let bus = ((block + B_HW_SCB) & PHYS_MASK) | BUS_MEMORY;
    if verbose() {
        printf(MSG_ENQUE, &[target, bus, block]);
        let mut i = 0;
        while i != 0x20 {
            printf(FMT_HEX_WORD, &[rw(block + B_HW_SCB + i)]);
            i += 4;
        }
        printf(MSG_NEWLINE_C, &[]);
    }
    cache_wb_inval_range(block + B_HW_SCB, 0x20);
    cache_wb_inval_range(block + B_CDB_COPY, 0xc);
    flush_all_caches();
    let mut i = 0;
    while i != 0x100 {
        for k in 0..4 {
            wb(rw(queue + Q_QOUT) + i + k, 0xff);
        }
        i += 4;
    }
    ww(rw(queue + Q_SCB_ARRAY) + target * 4, bus);
    ww(queue + Q_BLOCKS + target * 4, block);
    adp_write_u8(base + QINFIFO, target);
    0
}

/// Locate the SCB pointer array and the queue-out array and tell the sequencer where they are.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_optima_ptr_arrays(config: u32) {
    let base = rw(config + C_BASE);
    let queue = rw(config + C_QUEUE);
    let mut i: u32 = 0;
    loop {
        ww(queue + Q_BLOCKS + i * 4, 0);
        wb(queue + Q_FREE_LIST + i, i);
        let limit = rh(config + C_HALF_46);
        i += 1;
        if limit < i {
            break;
        }
    }
    wb(queue + Q_COUNT_1A, 0);
    wb(queue + Q_BYTE_17, 4);
    wb(queue + Q_BYTE_16, 1);
    wb(queue + Q_SCB_COUNT, rh(config + C_HALF_46));
    let count = rh(config + C_HALF_46);
    let mut i: u32 = 0;
    if (count as i32) > 0 {
        loop {
            adp_helper_k(config, i & 0xff);
            i += 1;
            if (i as i32) >= count as i32 {
                break;
            }
        }
    }
    adp_write_u8(base + SCB_COUNT_REG, 0);
    adp_write_u8(base + QOUT_SEL_A, 0xff);
    adp_write_u8(base + QOUT_SEL_B, 0xff);
    adp_mov_ptr_to_scratch(SCRATCH_SCB_ARRAY, (rw(queue + Q_SCB_ARRAY) & PHYS_MASK) | BUS_MEMORY, config);
    adp_mov_ptr_to_scratch(SCRATCH_QOUT_ARRAY, (rw(queue + Q_QOUT) & PHYS_MASK) | BUS_MEMORY, config);
    adp_mov_ptr_to_scratch(SCRATCH_MARK_A, MARK_A, config);
    adp_mov_ptr_to_scratch(SCRATCH_MARK_B, MARK_B, config);
    for &slot in &SCRATCH_FILL {
        adp_mov_ptr_to_scratch(slot, FILL_WORD, config);
    }
    if verbose() {
        printf(MSG_PTR_ARRAYS, &[rw(queue + Q_SCB_ARRAY), rw(queue + Q_QOUT)]);
    }
}

/// Write the word `value` into the chip's scratch RAM, a byte at a time, least significant first, at
/// the register `offset` names and the three after it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_mov_ptr_to_scratch(offset: u32, value: u32, config: u32) {
    let base = rw(config + C_BASE);
    let mut at = offset & 0xffff;
    if verbose() {
        printf(MSG_MOV_PTR, &[at, value]);
    }
    adp_write_u8(base + at, value & 0xff);
    for shift in [8, 16, 24] {
        at = if at & 3 == 0 { (at + 7) & 0xffff } else { (at - 1) & 0xffff };
        adp_write_u8(base + at, (value >> shift) & 0xff);
    }
}

/// Initialise the queue block: the hook table, the SCB pointer array and the queue-out array.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_isr_helper(config: u32) {
    let queue = rw(config + C_QUEUE);
    ww(queue + Q_WORD_10, u32::MAX);
    ww(queue + Q_WORD_0C, u32::MAX);
    wb(queue + Q_BYTE_18, rh(config + C_HALF_42));
    wb(queue + Q_BYTE_19, rh(config + C_HALF_44));
    ww(queue + Q_HOOK_ENQUE, code_addr(adp_optima_enque_hook as *const () as usize));
    ww(queue + Q_HOOK_E4, code_addr(scsi_adaptec_fn_01d870_hook as *const () as usize));
    ww(queue + Q_HOOK_C4, 0);
    ww(queue + Q_HOOK_C8, code_addr(unlisted_code_01deec_hook as *const () as usize));
    ww(queue + Q_HOOK_CC, 0);
    ww(queue + Q_HOOK_D0, code_addr(scsi_adaptec_fn_01e028_hook as *const () as usize));
    ww(queue + Q_HOOK_D4, code_addr(adp_helper_k_hook as *const () as usize));
    ww(queue + Q_HOOK_D8, code_addr(scsi_adaptec_fn_01dce8_hook as *const () as usize));
    ww(queue + Q_HOOK_DC, code_addr(optimarequestsense_hook as *const () as usize));
    ww(queue + Q_SCB_ARRAY, malloc(0x40));
    let raw = malloc(0x400);
    ww(queue + Q_QOUT_RAW, raw);
    ww(queue + Q_QOUT, raw.wrapping_add(0x100) & QOUT_ALIGN_MASK);
    let mut i = 0;
    while i != 0x100 {
        for k in 0..4 {
            wb(rw(queue + Q_QOUT) + i + k, 0xff);
        }
        i += 4;
    }
    cache_wb_inval_range(rw(queue + Q_QOUT), 0x100);
    ww(queue + Q_SCB_ARRAY, rw(queue + Q_SCB_ARRAY) | KSEG1);
    ww(queue + Q_QOUT, rw(queue + Q_QOUT) | KSEG1);
    adp_optima_ptr_arrays(config);
}

// The hook table stores code addresses; these take the table's two words and call the routine.
extern "C" fn adp_optima_enque_hook(target: u32, block: u32) -> u32 {
    adp_optima_enque(target, block)
}
extern "C" fn scsi_adaptec_fn_01d870_hook(target: u32, block: u32, base: u32) -> u32 {
    scsi_adaptec_fn_01d870(target, block, base);
    0
}
extern "C" fn unlisted_code_01deec_hook() -> u32 {
    unlisted_code_01deec()
}
extern "C" fn scsi_adaptec_fn_01e028_hook(block: u32) -> u32 {
    scsi_adaptec_fn_01e028(block)
}
extern "C" fn adp_helper_k_hook(config: u32, index: u32) {
    adp_helper_k(config, index)
}
extern "C" fn scsi_adaptec_fn_01dce8_hook(config: u32, index: u32) {
    scsi_adaptec_fn_01dce8(config, index)
}
extern "C" fn optimarequestsense_hook(block: u32, target: u32) {
    optimarequestsense(block, target)
}

/// Queue a command and run it: the dispatch the poll loop starts commands with.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_scb_dispatch(block: u32) {
    let config = rw(block + B_CONFIG);
    let queue = rw(config + C_QUEUE);
    let kind = rb(block + B_KIND) as u8 as i8;
    if kind == 2 || kind == 0 {
        adp_stub_c(config, block);
        adp_stub_d(queue, block);
    } else {
        scsi_adaptec_fn_01afe8(block);
    }
}

/// Command interrupt: find the command the chip finished and complete it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_0245d0(config: u32) -> u32 {
    let queue = rw(config + C_QUEUE);
    let array = rw(queue + Q_QOUT);
    let mut p = array;
    let mut found = false;
    let mut i = 0;
    while i != 0x100 {
        i += 1;
        if rb(p) != 0xff {
            found = true;
            break;
        }
        p += 1;
    }
    if !found {
        printf(MSG_NO_QOUT, &[]);
    } else if *CURRENT_TARGET.get() != rb(p) {
        printf(MSG_CURR_SCB_MISMATCH, &[*CURRENT_TARGET.get(), array]);
    }
    ph_optimacmdcomplete(config, *CURRENT_TARGET.get());
    adp_helper_f(config);
    2
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_c(_config: u32, block: u32) {
    wb(block + B_STATE, 0);
    wb(block + B_FLAGS_B, 0x10);
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_d(queue: u32, block: u32) {
    wb(block + B_FLAGS_B, 0x40);
    call2(rw(queue + Q_HOOK_ENQUE), rb(block + B_TARGET), block);
}

/// Put `target` on the done list and mark `block`'s status.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_helper_e(block: u32, target: u32) {
    if block == u32::MAX {
        return;
    }
    let queue = rw(rw(block + B_CONFIG) + C_QUEUE);
    if target & 0xff != 0xff {
        let n = rb(queue + Q_COUNT_1A);
        wb(queue + Q_DONE_LIST + n, target);
        wb(queue + Q_COUNT_1A, rb(queue + Q_COUNT_1A) + 1);
    }
    adp_helper_g(block);
}

/// Complete every command on the done list.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_helper_f(config: u32) {
    let queue = rw(config + C_QUEUE);
    let mut n = rb(queue + Q_COUNT_1A);
    while n != 0 {
        n = (n - 1) & 0xff;
        wb(queue + Q_COUNT_1A, n);
        let index = rb(queue + Q_DONE_LIST + n);
        let block = rw(queue + Q_BLOCKS + index * 4);
        ww(rw(queue + Q_SCB_ARRAY) + index * 4, u32::MAX);
        ww(queue + Q_BLOCKS + index * 4, 0);
        wb(block + B_STATE, rb(block + B_FLAGS_B));
        adp_scb_completed(block);
        n = rb(queue + Q_COUNT_1A);
    }
}

/// Pick the block's state from its chip status.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_helper_g(block: u32) {
    wb(block + B_FLAGS_B, 1);
    if rb(block + B_SCB_STATUS) as u8 as i8 != 0 {
        wb(block + B_FLAGS_B, 4);
    }
    match rb(block + B_STATUS_A) as u8 as i8 {
        0 | 4 | 0x10 | 0x14 => {}
        _ => wb(block + B_FLAGS_B, 4),
    }
}

/// Set one SCB's state and complete it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_024b84(_unused: u32, block: u32) {
    wb(block + B_STATE, rb(block + B_FLAGS_B));
    adp_scb_completed(block);
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_024bb0(config: u32, block: u32) {
    scsi_adaptec_fn_024b84(config, block);
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_024bd0(block: u32) {
    let config = rw(block + B_CONFIG);
    adp_helper_e(block, 0xff);
    scsi_adaptec_fn_024b84(config, block);
}

/// Reset the chip's channel and bus; with `pause` set stop the sequencer around it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_024c08(config: u32, pause: u32) {
    let base = rw(config + C_BASE);
    if pause != 0 {
        adp_pause_sequencer(base);
        adp_write_u8(base + CLRINT, 0xf);
    }
    adp_reset_bus_helper(base);
    adp_reset_channel(config);
    adp_optima_ptr_arrays(config);
    adp_write_u8(base + SEQADDR0, 0);
    adp_write_u8(base + SEQADDR1, 0);
    if pause != 0 {
        adp_clear_error_bit(base);
    }
}

/// Mark target `block[0xf] >> 4` for negotiation, or clear its state, and give the count of SCBs.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn unlisted_code_024dd0(config: u32, tag: u32) -> u32 {
    let target = ((tag & 0xf0) as i32 >> 4) as u32 & 0xff;
    let base = rw(config + C_BASE);
    if rb(config + C_OPTIONS + target) & 0x81 != 0 {
        ph_setneednego(target & 0xff, base);
    } else {
        adp_write_u8(base + target_reg(0x23, target), 0);
    }
    0x10
}

/// An abnormal interrupt: a sequencer interrupt, a SCSI interrupt (selection timeout, bus free, bus
/// reset) or a chip break. Dispatches on what the sequencer reports; returns the status the poll
/// loop tests.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_abnormal_interrupt(config: u32, status: u32) -> u32 {
    let base = rw(config + C_BASE);
    let queue = rw(config + C_QUEUE);
    if verbose() {
        printf(MSG_ABNORMAL, &[]);
    }
    let mut status = status & 0xff;
    let mut result = status & 0xf;
    let sstat = adp_read_u8(base + SSTAT1) & 0xff;
    if verbose() {
        printf(MSG_LOOP, &[1, status, sstat]);
    }
    let index;
    if sstat & 0x20 != 0 {
        printf(MSG_EXT_RESET, &[]);
        scsi_adaptec_fn_01b030(config);
        status = 4;
        index = 0xff;
    } else if sstat & 0x80 != 0 {
        index = adp_read_u8(base + SELECTED_TARGET) & 0xff;
    } else {
        index = adp_read_u8(base + SELECTING_TARGET) & 0xff;
    }
    let block = if index == 0xff { 0 } else { rw(queue + Q_BLOCKS + index * 4) };
    if status & 1 != 0 {
        adp_write_u8(base + CLRINT, 1);
        let mut code = if block != 0 { status & 0xf0 } else { 0x80 };
        if verbose() {
            printf(MSG_SEQ_INT, &[code, index, block]);
        }
        status = code;
        code &= 0xff;
        match code {
            0x30 => scsi_adaptec_fn_01b2a0(block, base),
            0x10 => scsi_adaptec_fn_01b424(block, base),
            0x20 => scsi_adaptec_fn_01ba4c(block, base),
            0x00 => ph_negotiate(block, base),
            0x50 => {
                scsi_adaptec_fn_01b6e0(block, base);
                result = 2;
            }
            0x60 => scsi_adaptec_fn_01b654(config, base),
            0x70 => ph_extmsgi(block, base),
            0x40 => ph_handlemsgi(block, base),
            0x80 | 0x90 => {
                ph_targetabort(config, block, base);
            }
            _ => {}
        }
    }
    if status & 4 != 0 {
        if verbose() {
            printf(MSG_SCSI_INT, &[sstat]);
        }
        if sstat & 0x80 != 0 {
            adp_int_selto(config, block);
        } else if sstat & 8 != 0 {
            ph_intfree(config, block);
        } else if sstat & 4 != 0 {
            scsi_adaptec_fn_01d048(base);
        }
        adp_write_u8(base + CLRINT, 4);
    }
    if status & 8 != 0 {
        printf(MSG_BRKINT, &[]);
        adp_write_u8(base + CLRINT, 8);
        adp_write_u8(base + REG_68, 0x80);
        adp_write_u8(base + SEQCTL, adp_read_u8(base + SEQCTL) & 0xf7);
    }
    adp_helper_f(config);
    result & 0xff
}
