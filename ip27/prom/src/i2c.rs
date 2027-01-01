//! i2c subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use core::arch::asm;
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};
use crate::names::{self, acquire_lock, clear_perf_cnt0_bit as release_lock, read_junk_uart_byte as wait_bus_free, string_length, usec_now};

// A node's Hub registers are an uncached XKPHYS window: the local Hub at +0x100_0000, any node's
// (the local one too) at `nasid << 32` plus +0x180_0000.
const HUB_UNCACHED: u64 = 0x9200_0000_0000_0000;
const LOCAL_HUB: u64 = HUB_UNCACHED + 0x0100_0000;
const REMOTE_HUB: u64 = HUB_UNCACHED + 0x0180_0000;
/// Processor interface: which processor of the node is reading.
const PI_CPU_NUM: u64 = LOCAL_HUB + 0x20;
/// The memory/directory user registers; the node's PCF8584 sits in them.
const MD_USER: u64 = 0x22_0000;
const LOCAL_I2C: u64 = LOCAL_HUB + MD_USER;
const NODE_I2C: u64 = REMOTE_HUB + MD_USER;

// PCF8584 registers at the controller base (public datasheet): S0 data, S1 control and status.
const S0: u64 = 0;
const S1: u64 = 8;

// S1 control bits (writes).
const CTRL_PIN: u64 = 0x80; // clears a pending interrupt, or resets the controller
const CTRL_ESO: u64 = 0x40; // serial output on
const CTRL_ES1: u64 = 0x20; // the next S0 access reaches the clock register
const CTRL_STA: u64 = 0x04; // start
const CTRL_STO: u64 = 0x02; // stop
const CTRL_ACK: u64 = 0x01;

// S1 status bits (reads).
const STAT_PIN: u64 = 0x80; // reads 0 when the byte transfer is complete
const STAT_BER: u64 = 0x10; // bus error
const STAT_LRB: u64 = 0x08; // last received bit: the slave did not acknowledge
const STAT_AAS: u64 = 0x04;
const STAT_LAB: u64 = 0x02; // lost arbitration
const STAT_ERROR: u64 = STAT_BER | STAT_AAS | STAT_LAB;

const START: u64 = CTRL_PIN | CTRL_ESO | CTRL_STA | CTRL_ACK;
const REPEAT_START: u64 = CTRL_ESO | CTRL_STA | CTRL_ACK;
const NEXT_IS_LAST: u64 = CTRL_ESO; // ACK off: the next byte read is the last
const STOP: u64 = CTRL_PIN | CTRL_ESO | CTRL_STO;
/// SGI's driver ends a transfer with a start and this address byte before the stop.
const FINAL_ADDRESS: u64 = 0xfe;

// Set-up values the node writes to its own controller.
const OWN_ADDRESS: u64 = 0x7f;
const CLOCK_REGISTER: u64 = 0x1c;

// Results, shared by the transfer routines.
const BUS_ERROR: i64 = -2;
const NO_ACK: i64 = -3;
const ADDRESS_TIMEOUT: i64 = -6;
const SEND_TIMEOUT: i64 = -7;
const RECEIVE_TIMEOUT: i64 = -9;
const BUS_BUSY: i64 = -10;

/// Lock 15 serialises the node's I2C controller; 5 s to get it, 1 s per transfer.
const I2C_LOCK: u64 = 15;
const I2C_LOCK_WAIT: u64 = 5_000_000;
const I2C_XFER_TIMEOUT: u64 = 1_000_000;
const SLAVE20: u64 = 0x20;

// gp slots: the base of the PROM's static data in RAM and the bases of two message pools in flash.
const GOT_STATICS: i64 = -31152;
const GOT_TEXT_POOL: i64 = -32744;
const GOT_TEXT_POOL_B: i64 = -32720;

// Offsets of the I2C messages in the pools.
const TEXT_NONE: u64 = 32336; // pool B
const TEXT_UNKNOWN_CODE: u64 = 32456; // pool B
const TEXT_INIT: u64 = 26456;
const TEXT_STATE: u64 = 26488;
const TEXT_NO_ACK: u64 = 26512;
const TEXT_CODE_4: u64 = 26544;
const TEXT_BUSY: u64 = 26584;
const TEXT_ADDRESS_SEND_TIMEOUT: u64 = 26608;
const TEXT_DATA_SEND_TIMEOUT: u64 = 26640;
const TEXT_ADDRESS_RECEIVE_TIMEOUT: u64 = 26672;
const TEXT_DATA_RECEIVE_TIMEOUT: u64 = 26712;
const TEXT_NO_MESSAGE: u64 = 26744;

/// The PROM keeps a RAM copy of the EEPROM's 16 bytes at 0x700, valid while its first byte is 55.
const SHADOW_EEPROM_START: i32 = 0x700;
const SHADOW_LEN: u32 = 16;
const SHADOW_VALID: u8 = 55;
const SHADOW_OFFSET: u64 = 28824; // from the static data's base
/// The EEPROM answers at slave 0x50 plus address bits 10:8.
const EEPROM_SLAVE: u64 = 0x50;

/// One doubleword of the PROM's global pointer table, read in place.
#[inline(always)]
unsafe fn gp_slot<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

/// Address of a message in the pool that gp slot `SLOT` points to.
#[inline(always)]
unsafe fn text<const SLOT: i64>(offset: u64) -> u64 {
    unsafe { gp_slot::<SLOT>() + offset }
}

/// 0x18a18: `(code)`: the I2C driver's message for error `code` (-10 to 0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a18")]
#[unsafe(link_section = ".text.ovf.fn_18a18")]
pub unsafe extern "C" fn i2c_error_text(code: i64) -> u64 {
    unsafe {
        match code {
            0 => names::i2c_text_none(),
            -1 => names::i2c_text_init(),
            -2 => names::i2c_text_state(),
            -3 => names::i2c_text_no_ack(),
            -4 => text::<GOT_TEXT_POOL>(TEXT_CODE_4),
            -5 => names::i2c_text_busy(),
            -6 => names::i2c_text_addr_send_timeout(),
            -7 => names::i2c_text_data_send_timeout(),
            -8 => names::i2c_text_addr_receive_timeout(),
            -9 => names::i2c_text_data_receive_timeout(),
            -10 => names::i2c_text_no_message(),
            _ => text::<GOT_TEXT_POOL_B>(TEXT_UNKNOWN_CODE),
        }
    }
}

/// 0x18a50: the I2C message for no error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a50")]
#[unsafe(link_section = ".text.fn_18a50")]
pub unsafe extern "C" fn i2c_text_none() -> u64 {
    unsafe { text::<GOT_TEXT_POOL_B>(TEXT_NONE) }
}

/// 0x18a5c: the I2C message for error -1 (controller initialisation).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a5c")]
#[unsafe(link_section = ".text.fn_18a5c")]
pub unsafe extern "C" fn i2c_text_init() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_INIT) }
}

/// 0x18a68: the I2C message for error -2 (unexpected controller state).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a68")]
#[unsafe(link_section = ".text.fn_18a68")]
pub unsafe extern "C" fn i2c_text_state() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_STATE) }
}

/// 0x18a74: the I2C message for error -3 (addressed slave not responding).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a74")]
#[unsafe(link_section = ".text.fn_18a74")]
pub unsafe extern "C" fn i2c_text_no_ack() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_NO_ACK) }
}

/// 0x18a80: the I2C message for error -5 (timeout on a busy bus).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a80")]
#[unsafe(link_section = ".text.fn_18a80")]
pub unsafe extern "C" fn i2c_text_busy() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_BUSY) }
}

/// 0x18a8c: the message for error -6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a8c")]
#[unsafe(link_section = ".text.fn_18a8c")]
pub unsafe extern "C" fn i2c_text_addr_send_timeout() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_ADDRESS_SEND_TIMEOUT) }
}

/// 0x18a98: the message for error -7.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18a98")]
#[unsafe(link_section = ".text.fn_18a98")]
pub unsafe extern "C" fn i2c_text_data_send_timeout() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_DATA_SEND_TIMEOUT) }
}

/// 0x18aa4: the message for error -8.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18aa4")]
#[unsafe(link_section = ".text.fn_18aa4")]
pub unsafe extern "C" fn i2c_text_addr_receive_timeout() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_ADDRESS_RECEIVE_TIMEOUT) }
}

/// 0x18ab0: the message for error -9.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18ab0")]
#[unsafe(link_section = ".text.fn_18ab0")]
pub unsafe extern "C" fn i2c_text_data_receive_timeout() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_DATA_RECEIVE_TIMEOUT) }
}

/// 0x18abc: the message for error -10.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18abc")]
#[unsafe(link_section = ".text.fn_18abc")]
pub unsafe extern "C" fn i2c_text_no_message() -> u64 {
    unsafe { text::<GOT_TEXT_POOL>(TEXT_NO_MESSAGE) }
}

/// The address byte for writing to `slave`, sign-extended from 32 bits as SGI's shift leaves it.
#[inline(always)]
fn write_address(slave: u64) -> u64 {
    ((slave as u32) << 1) as i32 as i64 as u64
}

/// Waits until the byte transfer finishes (PIN clears) and returns S1. Fails with `BUS_ERROR` on an error
/// bit and with `late` once the clock passes `deadline`.
#[inline(always)]
unsafe fn wait_done(c: u64, deadline: u64, late: i64) -> Result<u64, i64> {
    unsafe {
        loop {
            let status = rd64(c + S1) & 0xff;
            if status & STAT_ERROR != 0 {
                return Err(BUS_ERROR);
            }
            if !status & STAT_PIN != 0 {
                return Ok(status);
            }
            if deadline < usec_now() {
                return Err(late);
            }
        }
    }
}

/// The start of every transfer: waits for the bus, and returns the node's controller once S1 shows no error.
#[inline(always)]
unsafe fn claim_bus(nasid: u64, timeout: u64, need_idle: u64) -> Result<u64, i64> {
    unsafe {
        let idle = wait_bus_free(nasid, timeout, 0);
        if idle < 0 {
            return Err(idle);
        }
        if need_idle != 0 && idle == 0 {
            return Err(BUS_BUSY);
        }
        let c = (nasid << 32).wrapping_add(NODE_I2C);
        if rd64(c + S1) & STAT_ERROR != 0 {
            return Err(BUS_ERROR);
        }
        Ok(c)
    }
}

/// Waits for the address byte just sent and fails when the slave did not acknowledge it.
#[inline(always)]
unsafe fn address_acked(c: u64, deadline: u64) -> Result<(), i64> {
    unsafe {
        if wait_done(c, deadline, ADDRESS_TIMEOUT)? & STAT_LRB != 0 {
            return Err(NO_ACK);
        }
        Ok(())
    }
}

/// Sends up to `len` bytes, stopping at the first one the slave does not acknowledge, and counts them at `count`.
#[inline(always)]
unsafe fn send_bytes(c: u64, deadline: u64, data: u64, len: i64, count: u64) -> Result<(), i64> {
    unsafe {
        let mut p = data;
        let mut left = len;
        while left > 0 {
            wr64(c + S0, rd8(p) as u64);
            let status = wait_done(c, deadline, SEND_TIMEOUT)?;
            wr32(count, rd32(count).wrapping_add(1));
            p += 1;
            left -= 1;
            if status & STAT_LRB != 0 {
                break;
            }
        }
        Ok(())
    }
}

/// Reads `rx_max` bytes and counts them at `rx_count`. When `rx_extra` is not negative the first byte is a
/// length and the read ends after that plus `rx_extra` bytes.
#[inline(always)]
unsafe fn receive_bytes(c: u64, deadline: u64, rx: u64, rx_max: i32, rx_count: u64, rx_extra: i32) -> Result<(), i64> {
    unsafe {
        let mut rx_max = rx_max;
        if rx_max == 1 {
            wr64(c + S1, NEXT_IS_LAST);
        }
        let _ = rd64(c + S0); // dummy read: it only starts the first byte's transfer
        let mut i: i32 = 0;
        while i < rx_max {
            wait_done(c, deadline, RECEIVE_TIMEOUT)?;
            if i == rx_max.wrapping_sub(2) {
                wr64(c + S1, NEXT_IS_LAST);
            }
            wr8(rx + i as u64, rd64(c + S0) as u8);
            if i == 0 && rx_extra >= 0 {
                rx_max = rx_extra.wrapping_add(rd8(rx) as i32);
            }
            i += 1;
            wr32(rx_count, rd32(rx_count).wrapping_add(1));
        }
        Ok(())
    }
}

/// Ends the data phase with a start and `FINAL_ADDRESS`, and waits for it.
#[inline(always)]
unsafe fn final_address(c: u64, deadline: u64) -> Result<(), i64> {
    unsafe {
        wr64(c + S1, REPEAT_START);
        wr64(c + S0, FINAL_ADDRESS);
        wait_done(c, deadline, ADDRESS_TIMEOUT)?;
        Ok(())
    }
}

/// 0x3958c: one PCF8584 write on `nasid`'s controller: the slave address, then `len` bytes, each acknowledged within `timeout`; the bytes sent are
/// counted at `count`. Returns 0 or a negative result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3958c")]
#[unsafe(link_section = ".text.ovf.fn_3958c")]
pub unsafe extern "C" fn i2c_write(nasid: u64, slave: u64, data: u64, len: i64, count: u64, timeout: u64, need_idle: u64) -> i64 {
    unsafe {
        let start = usec_now();
        wr32(count, 0);
        let c = match claim_bus(nasid, timeout, need_idle) {
            Ok(c) => c,
            Err(e) => return e,
        };
        wr64(c + S0, write_address(slave));
        let deadline = start.wrapping_add(timeout);
        wr64(c + S1, START);
        let result = (|| {
            address_acked(c, deadline)?;
            send_bytes(c, deadline, data, len, count)?;
            final_address(c, deadline)
        })();
        wr64(c + S1, STOP);
        result.err().unwrap_or(0)
    }
}

/// 0x39954: `(nasid, slave, rx, rx_max, rx_count, rx_extra, timeout, need_idle)`: one PCF8584 read of `rx_max`
/// bytes from `slave`; a first-byte length adds `rx_extra` to the count when `rx_extra` >= 0. Returns 0 or a
/// negative result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39954")]
#[unsafe(link_section = ".text.ovf.fn_39954")]
pub unsafe extern "C" fn i2c_read(
    nasid: u64,
    slave: u64,
    rx: u64,
    rx_max: i32,
    rx_count: u64,
    rx_extra: i64,
    timeout: u64,
    need_idle: u64,
) -> i64 {
    unsafe {
        let start = usec_now();
        wr32(rx_count, 0);
        let c = match claim_bus(nasid, timeout, need_idle) {
            Ok(c) => c,
            Err(e) => return e,
        };
        wr64(c + S0, write_address(slave) | 1);
        let deadline = start.wrapping_add(timeout);
        wr64(c + S1, START);
        let result = (|| {
            address_acked(c, deadline)?;
            receive_bytes(c, deadline, rx, rx_max, rx_count, rx_extra as i32)?;
            final_address(c, deadline)
        })();
        wr64(c + S1, STOP);
        result.err().unwrap_or(0)
    }
}

/// 0x5435c: one PCF8584 transaction on `nasid`'s controller: write `tx` to `slave`, then read up to
/// `rx_max` bytes (a first-byte length when `rx_extra` >= 0). Returns 0, -2 bus error, -3 no
/// acknowledge, -6/-7/-9 timeout (address, written byte, read byte), -10 bus busy, or the bus wait's error.
#[unsafe(export_name = "rb_fn_5435c")]
#[unsafe(link_section = ".text.ovf.fn_5435c")]
#[inline(never)]
pub unsafe extern "C" fn i2c_transfer(
    nasid: u64,
    slave: u64,
    tx: u64,
    tx_len: i64,
    tx_count: *mut i32,
    rx: u64,
    rx_max: i32,
    rx_count: *mut i32,
    rx_extra: i32,
    timeout: u64,
    need_idle: i32,
) -> i32 {
    unsafe {
        let start = usec_now();
        wr32(tx_count as u64, 0);
        wr32(rx_count as u64, 0);
        let c = match claim_bus(nasid, timeout, need_idle as u64) {
            Ok(c) => c,
            Err(e) => return e as i32,
        };
        let address = write_address(slave);
        wr64(c + S0, address);
        // The bus wait may take all of SGI's single timeout, and a STOP inside a byte then keeps the bus busy for good.
        let deadline = start.wrapping_add(timeout).wrapping_add(timeout);
        wr64(c + S1, START);
        let result = (|| {
            address_acked(c, deadline)?;
            send_bytes(c, deadline, tx, tx_len, tx_count as u64)?;
            wr64(c + S1, REPEAT_START);
            wr64(c + S0, address | 1);
            address_acked(c, deadline)?;
            receive_bytes(c, deadline, rx, rx_max, rx_count as u64, rx_extra)?;
            final_address(c, deadline)
        })();
        wr64(c + S1, STOP);
        result.err().unwrap_or(0) as i32
    }
}

/// 0x39bac: `(nasid_ptr, byte)`: writes one byte to slave 0x20 on the node `nasid_ptr` names, under lock 15.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39bac")]
#[unsafe(link_section = ".text.ovf.fn_39bac")]
pub unsafe extern "C" fn i2c_write_slave20_byte(nasid_ptr: u64, byte: u8) -> i64 {
    unsafe {
        let mut byte = byte;
        let mut count = 0i32;
        acquire_lock(I2C_LOCK, I2C_LOCK_WAIT);
        let nasid = rd16(nasid_ptr) as i16 as i64 as u64;
        let rc = names::i2c_write(nasid, SLAVE20, &mut byte as *mut u8 as u64, 1, &mut count as *mut i32 as u64, I2C_XFER_TIMEOUT, 0);
        release_lock(I2C_LOCK);
        rc
    }
}

/// 0x39c14: `(nasid_ptr, out)`: reads one byte from slave 0x20 on the node `nasid_ptr` names under lock 15,
/// and stores it at `out` whether or not the read worked.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39c14")]
#[unsafe(link_section = ".text.ovf.fn_39c14")]
pub unsafe extern "C" fn i2c_read_slave20_byte(nasid_ptr: u64, out: u64) -> i64 {
    unsafe {
        let mut byte = 0u8;
        let mut count = 0i32;
        acquire_lock(I2C_LOCK, I2C_LOCK_WAIT);
        let nasid = rd16(nasid_ptr) as i16 as i64 as u64;
        let rc = names::i2c_read(nasid, SLAVE20, &mut byte as *mut u8 as u64, 1, &mut count as *mut i32 as u64, -1, I2C_XFER_TIMEOUT, 0);
        release_lock(I2C_LOCK);
        wr8(out, byte);
        rc
    }
}

/// 0x3a64c: writes `len` bytes to the node's EEPROM from address `addr`, one at a time under lock 15;
/// a negative `len` means the string at `data`, at most `-len` bytes with its end. Keeps the RAM copy of the
/// block at 0x700 current. Returns the last write's result, or the first negative one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a64c")]
#[unsafe(link_section = ".text.fn_3a64c")]
pub unsafe extern "C" fn eeprom_write(rec: u64, addr: i32, data: u64, len: i64) -> i64 {
    unsafe {
        let mut len = len;
        if len < 0 {
            let with_end = (string_length(data) as i32).wrapping_add(1);
            len = len.wrapping_neg().min(with_end as i64);
        }
        if len <= 0 {
            return 0; // SGI's code returns an uninitialised stack word here
        }
        let shadow = gp_slot::<GOT_STATICS>() + SHADOW_OFFSET;
        let end = addr.wrapping_add(len as i32);
        let mut at = addr;
        let mut p = data;
        loop {
            let byte = rd8(p);
            acquire_lock(I2C_LOCK, I2C_LOCK_WAIT);
            let frame = [at as u8, byte];
            let mut count = 0i32;
            let nasid = rd16(rec) as i16 as i64 as u64;
            let slave = EEPROM_SLAVE | ((at >> 8) & 7) as u64;
            let rc = names::i2c_write(nasid, slave, frame.as_ptr() as u64, 2, &mut count as *mut i32 as u64, I2C_XFER_TIMEOUT, 0);
            release_lock(I2C_LOCK);
            if rc < 0 {
                return rc;
            }
            let shadow_valid = rd8(shadow) == SHADOW_VALID;
            let index = at.wrapping_sub(SHADOW_EEPROM_START) as u32;
            if shadow_valid && index < SHADOW_LEN {
                wr8(shadow + index as u64, rd8(p));
            }
            at = at.wrapping_add(1);
            p += 1;
            if at == end {
                return rc;
            }
        }
    }
}

/// A wait of 129 passes of a two-instruction loop when `run` is not zero.
#[inline(always)]
unsafe fn settle_if_nonzero(run: u64) {
    unsafe {
        asm!(
            ".set push",
            ".set noreorder",
            "beqz {run}, 2f",
            "addiu {t}, $zero, 128",
            "1:",
            "bnez {t}, 1b",
            "addi {t}, {t}, -1",
            "2:",
            ".set pop",
            run = in(reg) run, t = out(reg) _,
            options(nomem, nostack),
        )
    }
}

/// 0x2334: waits, then programs the node's PCF8584 (own address, clock, enable) and waits again; each wait
/// depends on the processor number the Hub reports. Not run before the banner.
#[inline(never)]
#[unsafe(export_name = "rb_fn_02334")]
#[unsafe(link_section = ".text.k1.fn_02334")]
pub unsafe extern "C" fn init_node_i2c_controller() {
    unsafe {
        // The waits are timed by instruction count, so their shape stays as SGI's.
        settle_if_nonzero(1);
        settle_if_nonzero(rd64(PI_CPU_NUM));
        wr64(LOCAL_I2C + S1, CTRL_PIN);
        wr64(LOCAL_I2C + S0, OWN_ADDRESS);
        wr64(LOCAL_I2C + S1, CTRL_PIN | CTRL_ES1);
        wr64(LOCAL_I2C + S0, CLOCK_REGISTER);
        wr64(LOCAL_I2C + S1, CTRL_PIN | CTRL_ESO);
        settle_if_nonzero(rd64(PI_CPU_NUM) ^ 1);
        settle_if_nonzero(1);
    }
}
