//! Unpacker for the Indy PROM's code in the one-image layout (`tools/pack/ip22dual.py`). The PROM's reset routine ends in `j 0x2000`,
//! the main routine, which is now in RAM; the flash there holds a veneer to this code. It decodes the code to RAM, with every register but
//! `at` as the reset routine left it, and jumps to the main routine's RAM copy.
//! The descriptor 0x40 bytes before the code (big-endian words) is the packer's: magic, the stream's flash offset, the RAM address of the
//! code and its length, the model's RAM address and the entry's RAM address. Output goes through the uncached alias, so no cache holds
//! the code before it runs, and the PROM at this point still runs uncached.
#![no_std]
#![no_main]
#![no_builtins]
#![feature(asm_experimental_arch)]

#[path = "../../../../ip27/prom/unpack/src/lzma.rs"]
mod lzma;

use core::arch::global_asm;

const MAGIC: u32 = u32::from_be_bytes(*b"IP22");
const FLASH: u32 = 0xbfc0_0000;
const UNCACHED: u32 = 0xa000_0000;

unsafe extern "C" {
    /// The descriptor's address, from the link (build.rs).
    static DESC_AT: u8;
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

// Saves $2..$31 but the stack pointer, runs the decoder and returns with them restored, entering the code it decoded through `at`.
global_asm!(
    r#"
    .set noreorder
    .set noat
    .section .text.start, "ax"
    .globl _start
    _start:
        addiu   $29, $29, -144
        sw      $2,  16($29)
        sw      $3,  20($29)
        sw      $4,  24($29)
        sw      $5,  28($29)
        sw      $6,  32($29)
        sw      $7,  36($29)
        sw      $8,  40($29)
        sw      $9,  44($29)
        sw      $10, 48($29)
        sw      $11, 52($29)
        sw      $12, 56($29)
        sw      $13, 60($29)
        sw      $14, 64($29)
        sw      $15, 68($29)
        sw      $16, 72($29)
        sw      $17, 76($29)
        sw      $18, 80($29)
        sw      $19, 84($29)
        sw      $20, 88($29)
        sw      $21, 92($29)
        sw      $22, 96($29)
        sw      $23, 100($29)
        sw      $24, 104($29)
        sw      $25, 108($29)
        sw      $26, 112($29)
        sw      $27, 116($29)
        sw      $28, 120($29)
        sw      $30, 124($29)
        sw      $31, 128($29)
        jal     unpack_main
        nop
        move    $1, $2
        lw      $2,  16($29)
        lw      $3,  20($29)
        lw      $4,  24($29)
        lw      $5,  28($29)
        lw      $6,  32($29)
        lw      $7,  36($29)
        lw      $8,  40($29)
        lw      $9,  44($29)
        lw      $10, 48($29)
        lw      $11, 52($29)
        lw      $12, 56($29)
        lw      $13, 60($29)
        lw      $14, 64($29)
        lw      $15, 68($29)
        lw      $16, 72($29)
        lw      $17, 76($29)
        lw      $18, 80($29)
        lw      $19, 84($29)
        lw      $20, 88($29)
        lw      $21, 92($29)
        lw      $22, 96($29)
        lw      $23, 100($29)
        lw      $24, 104($29)
        lw      $25, 108($29)
        lw      $26, 112($29)
        lw      $27, 116($29)
        lw      $28, 120($29)
        lw      $30, 124($29)
        lw      $31, 128($29)
        addiu   $29, $29, 144
        jr      $1
        nop
    "#
);

struct Flash(*const u8);

impl lzma::Input for Flash {
    #[inline(always)]
    unsafe fn byte(&mut self) -> u32 {
        unsafe {
            let b = *self.0 as u32;
            self.0 = self.0.add(1);
            b
        }
    }
}

unsafe fn word(at: usize) -> u32 {
    unsafe { core::ptr::read_volatile((core::ptr::addr_of!(DESC_AT) as usize + at) as *const u32) }
}

/// Decodes the code into RAM and returns the address of its main routine, as the uncached alias the reset path runs at. A stream that does
/// not decode, or a descriptor that is not ours, stops here: the PROM cannot run without its code.
#[unsafe(no_mangle)]
unsafe extern "C" fn unpack_main() -> u32 {
    unsafe {
        if word(0) != MAGIC {
            loop {}
        }
        let (stream, out, len, probs, entry) = (word(4), word(8), word(12), word(16), word(20));
        if !lzma::decode::<_, 1, 2, 2>(Flash((FLASH + stream) as *const u8), (UNCACHED | out) as *mut u8, len as usize, (UNCACHED | probs) as *mut u16) {
            loop {}
        }
        UNCACHED | entry
    }
}
