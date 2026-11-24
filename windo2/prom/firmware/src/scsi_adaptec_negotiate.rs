//! The Adaptec driver's sequencer-interrupt handlers: message-in and extended messages, the
//! synchronous and wide negotiation, target abort, and the Optima queue's completion, request-sense and
//! abort routines. SGI's own names (`Ph_*`, `Optima*`) are kept where the firmware gives them.
//!
//! The negotiation message sits in the block at `B_MSG`: the first byte, the length, the code and two
//! parameter bytes. Code 1 is a synchronous request (length 3), code 3 a wide request (length 2).
//! `base` is the chip's register window.

use crate::scsi_adaptec::verbose;
use crate::scsi_adaptec_ext::*;
use crate::scsi_adaptec_phases::*;
use crate::scsi_adaptec_regs::*;
use crate::scsi_adaptec_text::*;

/// The block's wide-capable flag (bit 6 of `B_FLAGS_A`) as stock hands it to `printf`: -1 or 0.
fn flag_a_word(block: u32) -> u32 {
    (((rw(block + B_KIND) << 17) as i32) >> 31) as u32
}

/// The target number in the block's target/lun byte.
fn target_of(block: u32) -> u32 {
    (rb(block + B_TARGET_LUN) & 0xf0) >> 4
}

/// The synchronous period the target's option byte asks for: the fast-20 table when the controller
/// supports it, the ordinary one otherwise, where bit 6 of the option adds one.
fn sync_period(config: u32, option: u32) -> u32 {
    if rw(config + C_FLAGS_0) & 0x4000 != 0 {
        (((option & 0x70) >> 4) * 4 + 0xc) & 0xff
    } else {
        let period = (((option & 0x70) >> 4) * 6 + 0x19) & 0xff;
        if option & 0x40 != 0 {
            period + 1
        } else {
            period
        }
    }
}

/// Restart the sequencer at address 0 (the two address registers, low then high).
fn restart_sequencer(base: u32) {
    wr(base, SEQADDR0, 0);
    wr(base, SEQADDR1, 0);
}

/// Pulse the transfer-control reset bit (0x20) of the first transfer register.
fn pulse_sxfrctl1(base: u32, value: u32) {
    wr(base, SXFRCTL1, value & 0xdf);
    wr(base, SXFRCTL1, (value | 0x20) & 0xff);
}

/// Something went wrong on the bus: reset it unless the chip says it is already free, and restart.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01b654(config: u32, base: u32) {
    if adp_read_intstat(base) & 4 == 0 || rd(base, CLRSINT1) & 8 == 0 {
        printf(MSG_RESETTING_BUS, &[]);
        adp_reset_bus_helper(base);
        adp_reset_channel(config);
    }
    printf(MSG_RESTARTING, &[]);
    restart_sequencer(base);
}

/// Sequencer interrupt 0x30: the data phase ended. Take the residual from the chip's counter, or mark
/// the block as having had no data phase.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01b2a0(block: u32, base: u32) {
    let mut set_status = true;
    let opcode = rb(block + B_CDB_COPY);
    if opcode != 0x28 && opcode != 0x2a && opcode != 8 && opcode != 0xa {
        if rb(block + B_STATUS_A) != 2 {
            wb(block + B_STATUS_A, 0);
            wb(block + B_STATE, 1);
        }
        set_status = false;
    }
    let phase = rd(base, SCSISIG) & 0xe0;
    if phase == 0xc0 {
        let mut residual = 0;
        for i in 0..4 {
            residual = residual << 8 | rd(base, RESIDUAL_BYTES + i);
        }
        ww(block + B_DONE_WORD, residual);
        if rb(block + B_STATUS_A) == 2 {
            return;
        }
    } else if phase & 0x80 == 0 {
        ww(block + B_DONE_WORD, u32::MAX);
        wr(base, SCSISIG, phase);
        let control = rd(base, SXFRCTL1);
        wr(base, SXFRCTL1, (control | 0x80) & 0xff);
        while rd(base, CLRSINT1) & 0x10 == 0 {}
        wr(base, SXFRCTL1, control);
    }
    if set_status {
        wb(block + B_SCB_STATUS, 0x12);
    }
}

/// Sequencer interrupt 0x10: a message-out phase ended; go on to the next phase.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01b424(block: u32, base: u32) {
    let config = rw(block + B_CONFIG);
    if rd(base, SCSISIG) & 0xe0 != 0xe0 {
        scsi_adaptec_fn_01b654(config, base);
        return;
    }
    if rd(base, SCSIBUSL) == 3 {
        wr(base, SCSISIG, 0xe0);
        rd(base, SCSIDATL);
        wr(base, SEQADDR0, 2);
        wr(base, SEQADDR1, 0);
        return;
    }
    wr(base, SCSISIG, 0xf0);
    let phase = loop {
        rd(base, SCSIDATL);
        let phase = scsi_adaptec_fn_01d088(base);
        if phase != 0xe0 {
            break phase;
        }
    };
    if phase != 0xa0 {
        scsi_adaptec_fn_01b654(config, base);
        return;
    }
    wr(base, SCSISIG, 0xa0);
    wr(base, CLRSINT1, 0x40);
    wr(base, SCSIDATL, 7);
    scsi_adaptec_fn_01d088(base);
    wr(base, SEQADDR0, 3);
    wr(base, SEQADDR1, 0);
}

/// Sequencer interrupt 0x50: the command finished. Take the status byte from the chip, tell the queue
/// the SCB is free and make the target negotiate again if its options say so.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01b6e0(block: u32, base: u32) {
    let config = rw(block + B_CONFIG);
    let status;
    if rb(block + B_STATUS_A) == 2 {
        wb(block + B_SCB_STATUS, 0x1b);
        status = 0;
    } else {
        status = rd(base, SEQ_ARG);
        wb(block + B_STATUS_A, status);
    }
    let active = rd(base, SELECTING_TARGET);
    if status == 2 && rw(block + B_KIND) & 0x100 != 0 {
        wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) & 0xbf);
        call2(rw(rw(config + C_QUEUE) + Q_HOOK_DC), block, active);
    } else {
        call2(rw(rw(config + C_QUEUE) + Q_HOOK_D8), config, active);
        adp_helper_e(block, active);
    }
    let target = target_of(block);
    if rb(config + C_OPTIONS + target) & 0x81 != 0 {
        wr(base, target_reg(0x23, target), 0x8f);
    }
    wr(base, SXFRCTL0, rd(base, SXFRCTL0) | 2);
    wr(base, SIMODE1, rd(base, SIMODE1) & 0xd7);
    rd(base, SCSIDATL);
    restart_sequencer(base);
}

/// Sequencer interrupt 0x80 or 0x90: the target aborted or the bus misbehaved. Returns 0 when the block
/// was dealt with and 1 when the bus was reset.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_targetabort(config: u32, block: u32, base: u32) -> u32 {
    if adp_read_intstat(base) & 0xf0 == 0x90 {
        wr(base, SCSISIG, 0xf0);
        rd(base, SCSIDATL);
    }
    if scsi_adaptec_fn_01d088(base) == 0xa0 {
        let active = rd(base, SELECTING_TARGET);
        if active != 0xff && block == 0 {
            printf(MSG_ABORT_NULL, &[active]);
            return 0;
        }
        let state = rb(block + B_FLAGS_B) as u8 as i8;
        if state == 0x44 {
            wb(block + B_FLAGS_B, 2);
            return 0;
        }
        if state == 0x41 {
            return 0;
        }
        // The block's controller and the kind of abort (6, or 0xd when the chip's bit 5 is set) go to
        // a hook slot that holds a routine returning 0, so the branch below is never taken.
        let _kind = if rd(base, REG_A1) & 0x20 != 0 { 0xd } else { 6 };
        let _ = rw(block + B_CONFIG);
        if scsi_adaptec_fn_01ba20() & 8 != 0 {
            wr(base, CLRSINT1, 8);
            wr(base, CLRINT, 4);
            let index = rd(base, SCBPTR);
            if rw(rw(config + C_QUEUE) + Q_BLOCKS + index * 4) != u32::MAX {
                wr(base, REG_A1, 0);
                wb(block + B_SCB_STATUS, 5);
                wb(block + B_FLAGS_B, 2);
                adp_helper_e(block, index);
                adp_helper_f(config);
                restart_sequencer(base);
            }
            return 0;
        }
    }
    scsi_adaptec_fn_01b654(config, base);
    1
}

/// Sequencer interrupt 0x20: the target asked for a message-out. Carry on a negotiation, or send a
/// no-op or a reject.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01ba4c(block: u32, base: u32) {
    let target = target_of(block);
    let rate = target_reg(0x23, target);
    wr(base, SCSISIG, 0xa0);
    let mut wait_for_free = true;
    if rd(base, SCSISIG) & 0x10 != 0 {
        if rb(block + B_FLAGS_A) & 0x40 != 0 {
            let state = rb(block + B_MSG);
            if state == 0xff {
                wb(block + B_MSG, 1);
                if scsi_adaptec_fn_01ca30(block, base) == 0xe0 && rd(base, SCSIBUSL) == 7 {
                    let value = if rb(block + B_NEGO_STATE) == 1 { rd(base, rate) & 0x80 } else { 0 };
                    wr(base, rate, value);
                    wr(base, SCSIRATE, value);
                    rd(base, SCSIDATL);
                }
            } else {
                wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) & 0xbf);
                if state == 1 {
                    ph_syncnego(block, base);
                    return;
                }
                if rd(base, rate) == 0x8f {
                    ph_negotiate(block, base);
                }
            }
            wait_for_free = false;
        } else {
            pulse_sxfrctl1(base, rd(base, SXFRCTL1));
            wr(base, CLRSINT1, 0x44);
            wr(base, CLRINT, 4);
            wr(base, SCSIDATL, 5);
        }
    } else {
        wr(base, SCSIDATL, 8);
    }
    if wait_for_free && rd(base, SCSISIG) & 1 != 0 {
        while rd(base, SCSISIG) & 1 != 0 {}
    }
}

/// Start a negotiation with the target of `block`: a wide request if the option asks for it, otherwise a
/// synchronous one.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_negotiate(block: u32, base: u32) {
    let config = rw(block + B_CONFIG);
    wr(base, SEQADDR0, 2);
    wr(base, SEQADDR1, 0);
    let target = target_of(block);
    let rate = target_reg(0x23, target);
    if rd(base, SCSISIG) & 0xe0 != 0xa0 {
        wr(base, rate, 0);
        wr(base, SCSIRATE, 0);
        scsi_adaptec_fn_01d458(config, block);
        return;
    }
    if rd(base, rate) != 0x8f {
        scsi_adaptec_fn_01ba4c(block, base);
        return;
    }
    wr(base, rate, 0);
    wr(base, SCSIRATE, 0);
    scsi_adaptec_fn_01d458(config, block);
    if verbose_ph() {
        printf(MSG_NEGOTIATE, &[target, rb(config + C_OPTIONS + target), flag_a_word(block)]);
    }
    wb(block + B_MSG, 1);
    let option = rb(config + C_OPTIONS + target);
    match option & 0x81 {
        1 => {
            wb(block + B_MSG_LENGTH, 3);
            wb(block + B_NEGO_STATE, 1);
            wb(block + B_MSG_PARAM_0, sync_period(config, option));
            let allowed = rh(config + C_SYNC_MASK) & (1 << target) != 0;
            wb(block + B_MSG_PARAM_1, if allowed { 0xf } else { 0 });
            ph_syncnego(block, base);
        }
        0x80 | 0x81 => {
            wb(block + B_MSG_LENGTH, 2);
            wb(block + B_NEGO_STATE, 3);
            wb(block + B_MSG_PARAM_0, 1);
            ph_widenego(block, base);
        }
        _ => {}
    }
}

/// The offset bits of the SCSI rate byte for the block's period.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01bf20(block: u32) -> u32 {
    let period = rb(block + B_MSG_PARAM_0);
    if period == 0xc {
        return 0;
    }
    match period {
        0..=0x10 => 0x10,
        0x11..=0x14 => 0x20,
        0x15..=0x19 => 0,
        0x1a..=0x1f => 0x10,
        0x20..=0x25 => 0x20,
        0x26..=0x2b => 0x30,
        0x2c..=0x32 => 0x40,
        0x33..=0x38 => 0x50,
        0x39..=0x3e => 0x60,
        _ => 0x70,
    }
}

/// Send the synchronous request and read the answer: a reject marks the block, an extended message
/// is taken as the agreement.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_syncnego(block: u32, base: u32) {
    if verbose_ph() {
        printf(MSG_SYNC_NEGO, &[]);
    }
    if scsi_adaptec_fn_01ca30(block, base) != 0xe0 {
        // Stock passes a byte of stale stack as the phase here.
        console_log(4, MSG_SYNC_PHASE, 0, 0, 0, 0);
        return;
    }
    match rd(base, SCSIBUSL) {
        1 => wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40),
        7 => {
            if verbose_ph() {
                printf(MSG_SYNC_REJECTED, &[flag_a_word(block)]);
            }
            loop {
                wr(base, SCSISIG, 0xe0);
                rd(base, SCSIDATL);
                if scsi_adaptec_fn_01d088(base) == 0xe0 && rd(base, SCSIBUSL) == 7 {
                    continue;
                }
                break;
            }
            let rate = target_reg(0x23, target_of(block));
            let value = rd(base, rate) & 0x80;
            wr(base, rate, value);
            wr(base, SCSIRATE, value);
            let config = rw(block + B_CONFIG);
            scsi_adaptec_fn_01d458(config, block);
            wb(block + B_MSG_PARAM_0, 0x46);
            ph_logfast20map(config, block);
        }
        _ => {}
    }
}

/// Send the wide request and read the answer; a reject falls back to a synchronous request.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_widenego(block: u32, base: u32) {
    if verbose_ph() {
        printf(MSG_WIDE_SENDING, &[]);
    }
    let phase = scsi_adaptec_fn_01ca30(block, base);
    if phase != 0xe0 {
        console_log(4, MSG_WIDE_PHASE, phase & 0xff, 0, 0, 0);
        return;
    }
    match rd(base, SCSIBUSL) {
        1 => wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40),
        7 => {
            if verbose_ph() {
                printf(MSG_WIDE_REJECTED, &[flag_a_word(block)]);
            }
            let config = rw(block + B_CONFIG);
            let option = rb(config + C_OPTIONS + target_of(block));
            if option & 1 != 0 {
                wr(base, SCSISIG, 0xf0);
                rd(base, SCSIDATL);
                if scsi_adaptec_fn_01d088(base) == 0xa0 {
                    wr(base, SCSISIG, 0xb0);
                    wb(block + B_MSG_LENGTH, 3);
                    wb(block + B_NEGO_STATE, 1);
                    wb(block + B_MSG_PARAM_0, sync_period(config, option));
                    wb(block + B_MSG_PARAM_1, 0xf);
                    ph_syncnego(block, base);
                }
            } else {
                wr(base, SCSISIG, 0xe0);
                rd(base, SCSIDATL);
            }
        }
        _ => {}
    }
}

/// Send the message the block holds a byte at a time, then put the rate bytes and the transfer counter
/// back. Returns the bus phase after the last byte.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01ca30(block: u32, base: u32) -> u32 {
    let mut sent = 0;
    let saved_b = rd(base, STCNT0);
    let saved_a = rd(base, STCNT1);
    let saved_9 = rd(base, STCNT2);
    let config = rw(block + B_CONFIG);
    let mut left = (rb(block + B_MSG_LENGTH) + 1) & 0xff;
    let mut remaining = left;
    let mut index = 0;
    if remaining != 0 {
        loop {
            let byte = rb(block + B_MSG + index);
            index = (index + 1) & 0xff;
            wr(base, SCSIDATL, byte);
            let phase = scsi_adaptec_fn_01d088(base);
            remaining = remaining.wrapping_sub(1);
            if phase != 0xa0 {
                wr(base, CLRSINT1, 0x40);
                break;
            }
            remaining &= 0xff;
            left = remaining;
            if remaining == 0 {
                break;
            }
        }
    }
    if left == 0 {
        let mut flag = flag_a_word(block);
        if flag != 0 {
            let rate_at = base + target_reg(0x23, target_of(block));
            if rb(block + B_NEGO_STATE) == 3 {
                if rb(block + B_MSG_PARAM_0) != 0 {
                    sent = 0x80;
                }
            } else {
                let steps = scsi_adaptec_fn_01bf20(block) & 0xff;
                sent = (rb(block + B_MSG_PARAM_1) + rb(rate_at) + steps) & 0xff;
                ph_logfast20map(config, block);
            }
            wb(rate_at, sent);
            wr(base, SCSIRATE, sent);
            flag = flag_a_word(block);
        }
        wb(block + B_FLAGS_A, ((flag ^ 1) << 6 & 0x40) | (rb(block + B_FLAGS_A) & 0xbf));
        wr(base, CLRSINT1, 0x40);
        wr(base, SCSIDATL, rb(block + B_MSG + index));
    }
    wr(base, STCNT0, saved_b);
    wr(base, STCNT1, saved_a);
    wr(base, STCNT2, saved_9);
    scsi_adaptec_fn_01d088(base)
}

/// Sequencer interrupt 0x70: an extended message came in. Read it, then agree with a synchronous or
/// wide request as far as the options allow, or reject anything else.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_extmsgi(block: u32, base: u32) {
    let mut accept: u32 = 0;
    let mut sync_flag: u32 = 0;
    let mut wide_limit: u32 = 0xf;
    let config = rw(block + B_CONFIG);
    let mut target = target_of(block);
    let setneednego_target = target;
    let length = rd(base, SEQ_ARG);
    wb(block + B_MSG, 1);
    wb(block + B_MSG_LENGTH, length);
    let mut remaining = length.wrapping_sub(1) & 0xff;
    wb(block + B_NEGO_STATE, rd(base, SCSIBUSL));
    let mut index = 3;
    let mut reject = false;
    if remaining > 0 {
        loop {
            rd(base, SCSIDATL);
            let phase = scsi_adaptec_fn_01d088(base);
            if phase != 0xe0 {
                if rd(base, SCSISIG) & 0xf0 == 0xb0 {
                    if rb(block + B_FLAGS_A) & 0x40 != 0 {
                        wr(base, SCSISIG, 0xb0);
                        ph_setneednego(setneednego_target, base);
                    } else {
                        wr(base, CLRSINT1, 0x40);
                        wr(base, SCSISIG, 0xa0);
                    }
                    let control = rd(base, SXFRCTL0);
                    pulse_sxfrctl1(base, rd(base, SXFRCTL1));
                    wr(base, CLRINT, 4);
                    wr(base, SXFRCTL0, control & 0xf7);
                    wr(base, SCSIDATL, 9);
                    wr(base, SXFRCTL0, (control | 8) & 0xff);
                    return;
                }
                if phase & 0xff != 0xff {
                    scsi_adaptec_fn_01b654(config, base);
                }
                return;
            }
            if index < 5 {
                wb(block + B_MSG + index, rd(base, SCSIBUSL));
                index = (index + 1) & 0xff;
            }
            remaining = remaining.wrapping_sub(1) & 0xff;
            if remaining == 0 {
                break;
            }
        }
    }
    target = target_of(block);
    let option = rb(config + C_OPTIONS + target);
    let mut period = sync_period(config, option);
    if rb(config + C_FLAGS_2) & 0x80 != 0 && rb(block + B_FLAGS_A) & 0x40 == 0 {
        wide_limit = 0;
        period = 0;
    } else if rd(base, SBLKCTL) != 0 {
        sync_flag = 1;
    }
    let rate = target_reg(0x23, target);
    if verbose_ph() {
        printf(MSG_EXT_TARGET, &[target]);
        let mut i = 0;
        while i < rb(block + B_MSG_LENGTH) + 2 {
            printf(MSG_EXT_BYTE, &[i, rb(block + B_MSG + i)]);
            i += 1;
        }
    }
    let code = rb(block + B_NEGO_STATE);
    if code != 1 {
        if code != 3 {
            reject = true;
        } else if rb(block + B_MSG_LENGTH) == 2 {
            wr(base, rate, 0);
            wr(base, SCSIRATE, 0);
            if sync_flag < rb(block + B_MSG_PARAM_0) {
                wb(block + B_MSG_PARAM_0, sync_flag);
                accept = 0x8f;
            }
            if rb(block + B_FLAGS_A) & 0x40 == 0 {
                wb(block + B_MSG, 0xff);
                wr(base, SCSISIG, 0xf0);
                wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40);
                return;
            }
            wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) & 0xbf);
            if accept == 0 {
                if rb(block + B_MSG_PARAM_0) != 0 {
                    wr(base, rate, 0x80);
                    wr(base, SCSIRATE, 0x80);
                    wide_limit = 8;
                }
                if rb(config + C_OPTIONS + target) & 1 != 0 {
                    wb(block + B_MSG_LENGTH, 3);
                    wb(block + B_NEGO_STATE, 1);
                    wb(block + B_MSG_PARAM_0, period);
                    wb(block + B_MSG_PARAM_1, wide_limit);
                    wr(base, SCSISIG, 0xf0);
                    wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40);
                }
                return;
            }
            wb(block + B_MSG_LENGTH, 2);
        } else {
            wb(block + B_MSG_LENGTH, 2);
        }
    }
    if !reject && rb(block + B_MSG_LENGTH) == 3 {
        let current = rd(base, rate);
        let mut agreed = if current == 0x8f { 0 } else { current & 0x80 };
        wr(base, rate, agreed);
        wr(base, SCSIRATE, agreed);
        let offset = rb(block + B_MSG_PARAM_1);
        let mut had_offset = false;
        if offset != 0 {
            had_offset = true;
            if agreed != 0 {
                wide_limit = 8;
            }
            if wide_limit < offset {
                wb(block + B_MSG_PARAM_1, wide_limit);
                accept = 0x8f;
            }
            let requested = rb(block + B_MSG_PARAM_0);
            if requested < period {
                wb(block + B_MSG_PARAM_0, period);
                accept = 0x8f;
            } else if requested >= 0x45 {
                wb(block + B_MSG_PARAM_1, 0);
                wr(base, SCSISIG, 0xf0);
                wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40);
                return;
            }
        } else {
            wb(block + B_MSG_PARAM_0, 0x19);
            agreed &= 0x80;
        }
        if rb(block + B_FLAGS_A) & 0x40 == 0 {
            wb(block + B_MSG, 0xff);
            wr(base, SCSISIG, 0xf0);
            wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) | 0x40);
            return;
        }
        wb(block + B_FLAGS_A, rb(block + B_FLAGS_A) & 0xbf);
        if accept == 0 {
            if had_offset {
                agreed = (agreed + scsi_adaptec_fn_01bf20(block) + rb(block + B_MSG_PARAM_1)) & 0xff;
            }
            if verbose_ph() {
                printf(MSG_EXT_DONE, &[target, agreed]);
            }
            wr(base, rate, agreed);
            wr(base, SCSIRATE, agreed);
            ph_logfast20map(config, block);
            return;
        }
    }
    // Anything else, or a request the options refuse: ask for message-out and send a reject.
    wr(base, SCSISIG, 0xf0);
    rd(base, SCSIDATL);
    let phase = scsi_adaptec_fn_01d088(base);
    if phase == 0xa0 {
        wr(base, SCSISIG, 0xa0);
        wr(base, CLRSINT1, 0x40);
        wr(base, SXFRCTL0, rd(base, SXFRCTL0) & 0xf7);
        wr(base, SCSIDATL, 7);
        wr(base, SXFRCTL0, (rd(base, SXFRCTL0) | 8) & 0xff);
        return;
    }
    if phase != 0xff {
        scsi_adaptec_fn_01b654(config, base);
    }
}

/// Sequencer interrupt 0x40: a message came in. A reject or a no-op is taken, anything else is rejected.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_handlemsgi(block: u32, base: u32) {
    let config = rw(block + B_CONFIG);
    if verbose_ph() {
        printf(MSG_HANDLE_MSGI, &[]);
    }
    if rd(base, SCSISIG) & 0x10 == 0 {
        if rd(base, SCSIBUSL) == 7 {
            if rd(base, SEQ_ARG) & 0xa0 != 0 {
                wr(base, SCSISIG, 0xf0);
                rd(base, SCSIDATL);
                ph_targetabort(config, block, base);
                return;
            }
        } else {
            wr(base, SCSISIG, 0xf0);
            let phase = loop {
                rd(base, SCSIDATL);
                let phase = scsi_adaptec_fn_01d088(base);
                if phase != 0xe0 {
                    break phase;
                }
            };
            if phase != 0xa0 {
                scsi_adaptec_fn_01b654(config, base);
                return;
            }
            wr(base, SCSISIG, 0xa0);
            wr(base, CLRSINT1, 0x40);
            wr(base, SCSIDATL, 7);
            return;
        }
    }
    rd(base, SCSIDATL);
}

/// Record in the chip's fast-20 mask whether the block's target now runs at a fast-20 period, and set
/// or clear the matching bit of the first transfer register.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_logfast20map(config: u32, block: u32) {
    if rb(block + B_NEGO_STATE) != 1 {
        return;
    }
    let base = rw(config + C_BASE);
    let target = target_of(block);
    let fast = rb(block + B_MSG_PARAM_0) < 0x19;
    let (mask_reg, bit) = if target < 8 {
        (base + NEGO_MASK_LOW, 1u32.wrapping_shl(target))
    } else {
        (base + NEGO_MASK_HIGH, 1u32.wrapping_shl(target + 0x18))
    };
    let mask = rb(mask_reg);
    let control = base + SXFRCTL0;
    let (mask, control_value) = if fast {
        ((mask | bit) & 0xff, (rb(control) | 0x20) & 0xff)
    } else {
        (mask & !bit & 0xff, rb(control) & 0xdf)
    };
    wb(mask_reg, mask);
    wb(control, control_value);
    if verbose_ph() {
        printf(MSG_FAST20_MAP, &[mask, control_value, control_value]);
    }
}

/// The queue's hook for starting a command: write the block's address into the SCB pointer array, then
/// mark the target's slot in the chip.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d870(target: u32, block: u32, base: u32) {
    let queue = rw(rw(block + B_CONFIG) + C_QUEUE);
    cache_wb_inval_range(block + B_HW_SCB, 0x20);
    cache_wb_inval_range(block + B_CDB_COPY, 0xc);
    let slot = rw(queue + Q_SCB_ARRAY) + (target & 0xff) * 4;
    ww(slot, block & PHYS_MASK);
    cache_wb_inval_range(slot, 4);
    scsi_adaptec_fn_01d904(target, block, base);
}

/// Tell the chip which SCB the target's slot holds: clear the slot's previous entry out of the queue-in
/// FIFO the chip keeps, then put this one in.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01d904(target: u32, block: u32, base: u32) {
    let slot_reg = target_reg(0x45, rb(block + B_TARGET_LUN) >> 4);
    cache_wb_inval_range(block + B_HW_SCB, 0x20);
    cache_wb_inval_range(block + B_CDB_COPY, 0xc);
    let slot = base + slot_reg;
    let previous = rb(slot);
    if previous != 0x7f {
        wb(slot, 0x7f);
        wb(base + QINFIFO, previous & 0x7f);
        feed_queue(base);
    }
    wb(base + QINFIFO, target & 0xff);
    feed_queue(base);
}

/// Rewrite the queue-in FIFO's last-written value as many times as the chip's counter says it holds
/// entries, less one, which makes the chip take it in.
fn feed_queue(base: u32) {
    let mut n = rb(base + QINCNT).wrapping_sub(1) & 0xff;
    if n != 0 {
        loop {
            wb(base + QINFIFO, rb(base + QINFIFO) & 0xff);
            n = (n - 1) & 0xff;
            if n == 0 {
                break;
            }
        }
    }
}

/// The chip says command `target` completed: free its slot and complete the block, or say why not.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn ph_optimacmdcomplete(config: u32, target: u32) {
    let queue = rw(config + C_QUEUE);
    let base = rw(config + C_BASE);
    let target = target & 0xff;
    if target != 0xff {
        wb(queue + Q_BYTE_17, rb(queue + Q_BYTE_17).wrapping_sub(4));
        if target >= rh(config + C_HALF_46) {
            printf(MSG_CMD_COMPLETE_BAD, &[target]);
        } else {
            let block = rw(queue + Q_BLOCKS + target * 4);
            if block == 0 {
                printf(MSG_CMD_COMPLETE_NULL, &[target]);
            } else {
                if rb(block + B_KIND) == 4 {
                    ph_setneednego(target, base);
                }
                let state = rb(block + B_FLAGS_B) as u8 as i8;
                // Stock's test for a bit of the word at 0x18 compares a shifted value with 1, which
                // it never equals, so a block in state 0x44 is completed like any other.
                if state == 8 {
                    wb(block + B_SCB_STATUS, 0);
                    wb(block + B_FLAGS_B, 4);
                    wb(block + B_STATUS_A, 2);
                }
                adp_helper_e(block, target);
            }
        }
    }
    wr(base, CLRINT, 2);
}

/// Ask the target for sense data: build a request-sense command in the block, hand it to the chip and
/// mark the block as waiting for it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn optimarequestsense(block: u32, target: u32) {
    let config = rw(block + B_CONFIG);
    let base = rw(config + C_BASE);
    if verbose() {
        printf(MSG_REQUEST_SENSE, &[rw(block + B_SG_COUNT), rw(block + B_SG_LIST)]);
    }
    for i in 0..8 {
        wb(block + B_CDB_COPY + i, 0);
    }
    wb(block + B_FLAGS_E, rb(block + B_FLAGS_E) | 0x80);
    wb(block + B_CDB_COPY + 4, rw(block + B_SG_LIST) & 0xff);
    wb(block + B_FLAGS_E, rb(block + B_FLAGS_E) & 0xbf);
    wb(block + B_CDB_COPY, 3);
    wb(block + B_FLAGS_E, rb(block + B_FLAGS_E) & 0xdf);
    wb(block + B_COUNT, 1);
    wb(block + B_CDB_LEN, 6);
    wb(block + B_STATUS_A, 0);
    ww(block + B_DONE_WORD, 0);
    ww(block + B_DATA_BUS, rw(block + B_SG_BUS));
    cache_wb_inval_range(block + B_SG_COUNT, 8);
    cache_range_op_a(rw(block + B_SENSE_AREA), rw(block + B_SG_LIST) & RESIDUAL_MASK);
    for i in 4..8 {
        ww(block + 0xc + i * 4, 0);
    }
    scsi_adaptec_fn_01d904(target & 0xff, block, base);
    adp_helper_k(config, rb(block + B_TARGET_LUN) >> 4);
    wb(block + B_FLAGS_B, 8);
}

/// Abort the command `block` is running: pause the chip, take the block out of the queue-out array and
/// the chip's lists, and end it. Returns 1 when the block was ended here, 0 when it was found in a
/// list, 2 when it was not known.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01e028(block: u32) -> u32 {
    let config = rw(block + B_CONFIG);
    let base = rw(config + C_BASE);
    let queue = rw(config + C_QUEUE);
    let mut result = 2;
    console_log(4, MSG_ABORT_ACTIVE, block, 0, 0, 0);
    let control = base + HCNTRL;
    scsi_adaptec_fn_01d2b8(base, (rb(control) | 4) & 0xff);
    while rb(control) & 4 == 0 {}
    rb(base + DFSTATUS_97);
    let count = rh(config + C_HALF_46) + 1;
    let mut found = 0;
    let mut i = 1;
    if count >= 2 {
        loop {
            if block == rw(queue + Q_BLOCKS + i * 4) {
                found = i;
                break;
            }
            i += 1;
            if i >= count {
                break;
            }
        }
    }
    if i != count {
        let qout = rw(queue + Q_QOUT);
        let first = adp_swizzle_helper(rb(queue + Q_BYTE_17));
        let mut at = first & 0xff;
        let mut is_first = true;
        if rb(qout + first) != 0xff {
            let mut value = rb(qout + at);
            loop {
                if value == found && !is_first {
                    result = 0;
                    let mut to = (at.wrapping_sub(4)) & 0xff;
                    if at != to {
                        loop {
                            let from = to;
                            wb(rw(queue + Q_QOUT) + to + 4, rb(rw(queue + Q_QOUT) + from));
                            if first == to {
                                break;
                            }
                            to = to.wrapping_sub(4) & 0xff;
                            if at == to {
                                break;
                            }
                        }
                    }
                    wb(rw(queue + Q_QOUT) + first, 0xff);
                    wb(queue + Q_BYTE_17, rb(queue + Q_BYTE_17).wrapping_add(4));
                }
                at = at.wrapping_add(4) & 0xff;
                value = rb(rw(queue + Q_QOUT) + at);
                is_first = false;
                if value == 0xff {
                    break;
                }
            }
        }
        if result == 2 {
            let mut n = rb(base + QINCNT);
            if n != 0 {
                let list = base + QINFIFO;
                loop {
                    let entry = rb(list);
                    if found == entry {
                        result = 0;
                    } else {
                        wb(list, entry & 0xff);
                    }
                    n = n.wrapping_sub(1) & 0xff;
                    if n == 0 {
                        break;
                    }
                }
            }
            if result == 2 {
                let target = rb(block + B_TARGET_LUN) >> 4;
                let slot = base + target_reg(0x45, target);
                if found == rb(slot) {
                    result = 1;
                    wb(block + B_STATUS_B, rb(block + B_STATUS_B) | 8);
                } else {
                    if found == rb(base + SELECTING_TARGET) {
                        let index = base + SCBPTR;
                        let saved = rb(index);
                        wb(index, 1);
                        let extra = base + REG_AD;
                        wb(extra, (rb(extra) | 2) & 0xff);
                        wb(base + SCBCNT, 0);
                        wb(index, saved);
                    }
                    wb(block + B_FLAGS_B, 0x44);
                    wb(block + B_FLAGS_E, rb(block + B_FLAGS_E) | 8);
                    wb(block + B_COUNT, 0);
                    wb(block + B_STATUS_B, rb(block + B_STATUS_B) | 8);
                    if rw(block + B_COUNT) & 0x2000 != 0 {
                        ww(block + B_DATA_BUS, 0xd);
                    } else {
                        ww(block + B_DATA_BUS, 6);
                    }
                    if rb(base + SCSISEQ) & 0x40 == 0 || found != rb(base + SELECTED_TARGET) {
                        call3(rw(queue + Q_HOOK_E4), found & 0xff, block, base);
                    }
                    result = 1;
                }
            }
        }
    }
    scsi_adaptec_fn_01d2b8(base, rb(control) & 0xfb);
    rb(control);
    result
}

/// The block's state says what the sequencer left unfinished: end it with the status the state implies.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_024eac(block: u32) {
    let config = rw(block + B_CONFIG);
    let queue = rw(config + C_QUEUE);
    let state = rb(block + B_FLAGS_B) as u8 as i8 as i32;
    if state > 0x40 {
        return;
    }
    if state > 0x20 {
        if state == 0x40 {
            wb(block + B_FLAGS_B, 2);
            wb(block + B_SCB_STATUS, 4);
            if call1(rw(queue + Q_HOOK_D0), block) == 0 {
                scsi_adaptec_fn_024bd0(block);
            }
        }
        return;
    }
    match state {
        0x10 => {
            wb(block + B_SCB_STATUS, 4);
            wb(block + B_FLAGS_B, 2);
            scsi_adaptec_fn_024bd0(block);
        }
        0x20 => {
            wb(block + B_SCB_STATUS, 4);
            wb(block + B_FLAGS_B, 2);
            scsi_adaptec_fn_024bb0(config, block);
        }
        _ => {}
    }
}

/// The fixture build keeps the routines nothing in the image calls, so the fixture can enter them.
#[cfg(feature = "fixture")]
struct Keep([*const (); 11]);
#[cfg(feature = "fixture")]
unsafe impl Sync for Keep {}
#[cfg(feature = "fixture")]
#[used]
static KEEP: Keep = Keep([
    scsi_adaptec_fn_024eac as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_024b84 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_024bb0 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_024bd0 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_024c08 as *const (),
    crate::scsi_adaptec_phases::unlisted_code_024dd0 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_01af78 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_01afb0 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_01d2b8 as *const (),
    crate::scsi_adaptec_phases::unlisted_code_019868 as *const (),
    crate::scsi_adaptec_phases::scsi_adaptec_fn_01cea4 as *const (),
]);
