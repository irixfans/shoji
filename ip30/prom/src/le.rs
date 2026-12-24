//! The little-endian reset path of the Octane (feature `nt-handover`, little-endian build only): the code a little-endian CPU runs from
//! the reset vector, in place of the big-endian PROM it cannot run. It does what the layer's own reset code did on the model, then
//! hands over to the layer (`handover.rs`). Nothing here is SGI's code; the sequence is devarc's `ip30` front-end's, proven on QEMU's
//! `octane` with the little-endian restart (`x-cpu-byte-order`), not on hardware.
use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

use crate::nvram;

/// Uncached RAM and flash windows, sign-extended as a 64-bit CPU forms them from `lui`.
pub const KSEG1: u64 = 0xffff_ffff_a000_0000;
const FLASH: u64 = 0xffff_ffff_bfc0_0000;
const VA_BRIDGE: u64 = 0xffff_ffff_bf00_0000;
const HEART_BANKS: u64 = 0xffff_ffff_aff0_0020;
const HEART_PRID: u32 = 0xaff5_0000;
/// Status.CU1 and BEV: exceptions land in this flash, which the handlers below fill.
const STATUS_HI: u32 = 0x2040;

/// The IOC3 is device 2 of the onboard Bridge, reached through window 2; BAR0 as a PCI address (devarc `ip30`, `crates/ioc3`).
const IOC3_DEV: u64 = 2;
const IOC3_WIN: u64 = 0x60_0000;
const IOC3_BAR: u32 = 0x1000_0000;
const UART_A: u64 = VA_BRIDGE + IOC3_WIN + 0x2_0178;
/// HEART's widget and the Bridge direct-map offset that reaches a wrapped bank (the layer sets the same word).
const HEART_WIDGET: u32 = 8;
const DIRECT_OFFSET_WRAPPED: u32 = 8;

global_asm!(
    ".set noreorder",
    ".section .text.reset,\"ax\"",
    ".globl _start",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, {status}",
    "  mtc0 $8, $12",
    // Config.K0 = 5, coherent, on every processor: NT copies it into its PTEs, and QEMU resets with 3 (noncoherent).
    "  mfc0 $9, $16",
    "  ori $9, $9, 7",
    "  xori $9, $9, 2",
    "  mtc0 $9, $16",
    // A processor whose HEART processor ID is not 0 parks. The register reads as a big-endian doubleword, so a little-endian `ld`
    // gets the number in the top byte. 64-bit loads need Status.KX. $24 becomes the restart block this processor takes.
    "  .set mips3",
    "  ori $9, $8, 0x80",
    "  mtc0 $9, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  lui $10, {prid_hi}",
    "  ld $12, 0($10)",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  dsrl32 $24, $12, 24",
    "  bnez $24, secondary",
    "  nop",
    // RAM answers at physical 0 only after HEART's four bank descriptors (32-bit words at 0x20) carry the wrapped base: each valid
    // one gets 0x1f0 added to its base, 9 bits in 32 MiB units (QEMU's x-heart-bank-wrap, not hardware). The words are big-endian,
    // so each is reversed to add and back to store. No RAM is touched before this, so it uses no stack.
    "  lui $9, {banks_hi}",
    "  ori $9, $9, {banks_lo}",
    "  li $10, 4",
    "1: lw $11, 0($9)",
    "  srl $12, $11, 24",
    "  srl $13, $11, 8",
    "  andi $13, $13, 0xff00",
    "  or $12, $12, $13",
    "  sll $13, $11, 8",
    "  lui $14, 0xff",
    "  and $13, $13, $14",
    "  or $12, $12, $13",
    "  sll $13, $11, 24",
    "  or $12, $12, $13",
    "  bgez $12, 2f",
    "  nop",
    "  andi $13, $12, 0x1ff",
    "  addiu $13, $13, 0x1f0",
    "  andi $13, $13, 0x1ff",
    "  srl $12, $12, 9",
    "  sll $12, $12, 9",
    "  or $12, $12, $13",
    "  srl $11, $12, 24",
    "  srl $13, $12, 8",
    "  andi $13, $13, 0xff00",
    "  or $11, $11, $13",
    "  sll $13, $12, 8",
    "  and $13, $13, $14",
    "  or $11, $11, $13",
    "  sll $13, $12, 24",
    "  or $11, $11, $13",
    "  sw $11, 0($9)",
    "  sync",
    "2: addiu $10, $10, -1",
    "  bnez $10, 1b",
    "  addiu $9, $9, 4",
    "  lui $29, 0xa006",
    "  j nt_boot",
    "  nop",
    // The restart blocks the layer builds: wait for the SPB's signature, take this processor's block, mark it ready and wait for
    // the HAL to set ProcessorStart (bit 8 of BootStatus), then load a0 and the entry from the save area and jump with interrupts
    // off. The check repeats until START, and READY is set only while START is clear (a store over START would lose the HAL's).
    "secondary:",
    "  lui $9, 0xa000",
    "  lw $10, 0x1000($9)",
    "  lui $11, 0x5343",
    "  ori $11, $11, 0x5241",
    "  bne $10, $11, secondary",
    "  lw $10, 0x100c($9)",
    "  beqz $10, secondary",
    "  sll $11, $24, 6",
    "  addu $10, $10, $11",
    "  lw $10, -52($10)",
    "  beqz $10, secondary",
    "  nop",
    "  lw $11, 28($10)",
    "  andi $12, $11, 0x100",
    "  bnez $12, 3f",
    "  andi $12, $11, 0x40",
    "  bnez $12, secondary",
    "  ori $11, $11, 0x40",
    "  b secondary",
    "  sw $11, 28($10)",
    "3: lw $4, 40($10)",
    "  lw $9, 44($10)",
    "  lui $8, 0x2000",
    "  mtc0 $8, $12",
    "  nop", "  nop", "  nop", "  nop",
    "  jr $9",
    "  nop",
    ".section .text.exc200,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc280,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc300,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    ".section .text.exc380,\"ax\"",
    "  j nt_exception",
    "  lui $29, 0xa005",
    status = const STATUS_HI,
    prid_hi = const HEART_PRID >> 16,
    banks_hi = const (HEART_BANKS as u32) >> 16,
    banks_lo = const (HEART_BANKS as u32) & 0xffff,
);

/// The four bank descriptors as the reset path left them, in the CPU's order (HEART's words are big-endian).
pub fn bank_descriptors() -> [u32; 4] {
    let mut d = [0u32; 4];
    for (i, w) in d.iter_mut().enumerate() {
        *w = unsafe { read_volatile((HEART_BANKS + 4 * i as u64) as *const u32) }.swap_bytes();
    }
    d
}

pub fn flash_byte(off: u32) -> u8 {
    unsafe { read_volatile((FLASH + u64::from(off)) as *const u8) }
}

/// A 32-bit word of the onboard Bridge's register space, at the register's own offset once the Bridge is little-endian.
unsafe fn bridge32(off: u64, v: u32) {
    unsafe { write_volatile((VA_BRIDGE + off) as *mut u32, v) }
}

/// The Bridge out of reset is in big-endian system mode, so its registers sit at slot offset 4 and are byte-reversed. Clears the
/// devices' byte swapping and then SYS_END, after which the model answers at the slot offset (devarc `ip30`'s `hand_off_bridge`).
unsafe fn hand_off_bridge() {
    const SYS_END: u32 = 1 << 9;
    const DEV_SWAPS: u32 = (1 << 20) | (1 << 19) | (1 << 13);
    let rd = |at: u64| unsafe { read_volatile((VA_BRIDGE + at + 4) as *const u32).swap_bytes() };
    let wr = |at: u64, v: u32| unsafe { write_volatile((VA_BRIDGE + at + 4) as *mut u32, v.swap_bytes()) };
    for dev in 0..8 {
        let at = 0x200 + 8 * dev;
        let v = rd(at);
        if v & DEV_SWAPS != 0 {
            wr(at, v & !DEV_SWAPS);
        }
    }
    wr(0x20, rd(0x20) & !SYS_END);
}

fn cfg(dev: u64, reg: u64) -> u64 {
    0x2_0000 + dev * 0x1000 + reg
}

/// The model's IOC3 byte registers sit at the address XOR 3 once the Bridge is little-endian (measured on the model).
fn uart(n: u64) -> *mut u8 {
    (UART_A + (n ^ 3)) as *mut u8
}

/// The onboard Bridge and the IOC3 console, as the layer's reset code did: the Bridge handed off, the direct map to HEART's wrapped
/// bank, the IOC3's BAR0, bus master, a device window, chip control, and 8N1. The layer skips all of it when it is entered from here.
fn console_init() {
    unsafe {
        hand_off_bridge();
        bridge32(0x80, HEART_WIDGET << 20 | DIRECT_OFFSET_WRAPPED);
        bridge32(cfg(IOC3_DEV, 0x10), IOC3_BAR);
        bridge32(cfg(IOC3_DEV, 0x04), 0x6);
        bridge32(0x200 + 8 * IOC3_DEV, 0x1100);
        bridge32(IOC3_WIN + 0x28, 0x0007_ae5e);
        write_volatile(uart(3), 0x03);
    }
}

fn put(b: u8) {
    unsafe {
        while read_volatile(uart(5)) & 0x20 == 0 {}
        write_volatile(uart(0), b);
    }
}

/// A NUL-ended line of the hand-over, or a plain byte string.
pub fn say(text: &[u8]) {
    for b in text.iter().take_while(|b| **b != 0) {
        put(*b);
    }
}

/// The DS1687's two ports on the IOC3's byte bus, as the layer and the HAL's `bootvars` reach them (a software expectation: a wrong lane reads
/// as an invalid store and is rewritten, never a fault). Store offset n is register 0x0e + n up to 113; the rest is the extended RAM behind
/// registers 0x50 and 0x53, selected by Control A's bank bit.
const DS_ADDRESS: u64 = VA_BRIDGE + IOC3_WIN + 0x0a_0000;
const DS_DATA: u64 = VA_BRIDGE + IOC3_WIN + 0x0c_0000;
const DS_CONTROL_A: u8 = 0x0a;
const DS_BANK1: u8 = 0x10;
const DS_FIRST_REG: u8 = 0x0e;
const DS_EXT_FROM: usize = 114;

unsafe fn ds_read(reg: u8) -> u8 {
    unsafe {
        write_volatile(DS_ADDRESS as *mut u8, reg);
        read_volatile(DS_DATA as *const u8)
    }
}

unsafe fn ds_write(reg: u8, v: u8) {
    unsafe {
        write_volatile(DS_ADDRESS as *mut u8, reg);
        write_volatile(DS_DATA as *mut u8, v);
    }
}

/// Fills `img` from the part.
fn nvram_read(img: &mut [u8; nvram::LEN]) {
    unsafe {
        // Control A as found, minus the read-only update-in-progress bit, is put back after the bank bit changes
        let a = ds_read(DS_CONTROL_A) & 0x7f;
        for (off, b) in img.iter_mut().enumerate() {
            *b = if off < DS_EXT_FROM {
                ds_write(DS_CONTROL_A, a & !DS_BANK1);
                ds_read(DS_FIRST_REG + off as u8)
            } else {
                ds_write(DS_CONTROL_A, a | DS_BANK1);
                ds_write(0x50, (off - DS_EXT_FROM) as u8);
                ds_read(0x53)
            };
        }
        ds_write(DS_CONTROL_A, a);
    }
}

/// Writes offsets 2 up and the checksum last, so a store cut short fails its check and is written again.
fn nvram_write(img: &[u8; nvram::LEN]) {
    unsafe {
        let a = ds_read(DS_CONTROL_A) & 0x7f;
        ds_write(DS_CONTROL_A, a & !DS_BANK1);
        for (off, b) in img.iter().enumerate().take(DS_EXT_FROM).skip(2) {
            ds_write(DS_FIRST_REG + off as u8, *b);
        }
        ds_write(DS_CONTROL_A, a | DS_BANK1);
        for (off, b) in img.iter().enumerate().skip(DS_EXT_FROM) {
            ds_write(0x50, (off - DS_EXT_FROM) as u8);
            ds_write(0x53, *b);
        }
        ds_write(DS_CONTROL_A, a & !DS_BANK1);
        ds_write(DS_FIRST_REG + 1, img[1]);
        ds_write(DS_CONTROL_A, a);
    }
}

/// A store the PROM rejects is written over with its defaults before anything reads it, as the stock PROM's start-up does.
fn nvram_check() {
    // not `[0; LEN]`: the PROM build has no `memset`
    let mut store = core::mem::MaybeUninit::<[u8; nvram::LEN]>::uninit();
    let first = store.as_mut_ptr().cast::<u8>();
    for i in 0..nvram::LEN {
        unsafe { write_volatile(first.add(i), 0) };
    }
    // SAFETY: every byte was just written.
    let img = unsafe { &mut *store.as_mut_ptr() };
    nvram_read(img);
    if !nvram::valid(img) {
        say(b"NVRAM checksum is incorrect: reinitializing.\n\0");
        nvram::reinitialise(img);
        nvram_write(img);
    }
}

/// Leaves the PROM for `entry` with the record's KSEG1 address in a0. The layer sets its own Status and stack.
pub fn jump(entry: u32, arg: u32) -> ! {
    // sign-extended, as the layer's `lui` forms the same addresses
    let (entry, arg) = (entry as i32 as i64, arg as i32 as i64);
    unsafe { asm!(".set noreorder", "jr $25", "nop", in("$4") arg, in("$25") entry, options(noreturn)) }
}

/// The boot processor's reset path ends here, with HEART's banks wrapped and a stack in RAM.
#[unsafe(no_mangle)]
extern "C" fn nt_boot() -> ! {
    console_init();
    nvram_check();
    #[cfg(feature = "vpro")]
    crate::v12::install();
    say(b"\nshoji PROM (Octane, little-endian): handing over to the ARC layer\n\0");
    crate::handover::enter_layer();
    say(b"halted\n\0");
    loop {}
}

#[unsafe(no_mangle)]
extern "C" fn nt_exception() -> ! {
    let (c, e): (u64, u64);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", ".set pop", out(reg) c, out(reg) e, options(nomem, nostack)) };
    say(b"\nshoji PROM: exception, Cause \0");
    hex(c);
    say(b" EPC \0");
    hex(e);
    say(b"\n\0");
    loop {}
}

/// Sixteen hex digits.
pub fn hex(v: u64) {
    for i in (0..16).rev() {
        let n = (v >> (4 * i) & 0xf) as u8;
        put(if n < 10 { b'0' + n } else { b'a' + n - 10 });
    }
}

/// `v` in decimal.
pub fn dec(v: u32) {
    let mut d = 1_000_000_000;
    while d > 1 && v / d == 0 {
        d /= 10;
    }
    while d > 0 {
        put(b'0' + (v / d % 10) as u8);
        d /= 10;
    }
}
