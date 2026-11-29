//! Interpreter for the bytecode of `tools/pack/elite/bytecode.py`: one op is an opcode byte, then the operands of the shape
//! the opcode names, bit-packed from the top. The host supplies memory (which holds the byte-order reversal) and native calls.
//! A prototype: it measures the interpreter's size and the cost of an op, and runs the tests' programs.
#![cfg_attr(not(test), no_std)]
#![cfg_attr(target_arch = "mips64", feature(asm_experimental_arch))]

#[cfg(target_arch = "mips64")]
pub mod native;

/// What the interpreter needs from its machine: guest memory as big-endian values, and a way to call native code.
pub trait Host {
    /// The `n`-byte big-endian value at `a` (n is 1, 2, 4 or 8).
    unsafe fn rd(&mut self, a: u64, n: u32) -> u64;
    unsafe fn wr(&mut self, a: u64, n: u32, v: u64);
    /// Calls the native function at `f` with a0 to a7 and returns v0. `sp` is the cold code's stack pointer, below which
    /// a nested `run` must put its own frames.
    unsafe fn call(&mut self, f: u64, a: [u64; 8], sp: u64) -> u64;
    /// Called before each op with its offset, mnemonic and the registers; a debugging hook that costs nothing unless used.
    #[inline(always)]
    fn trace(&mut self, _pc: u64, _mn: u8, _r: &[u64; 32]) {}
}

/// Where the bytecode is. `shapes` is 4 bytes per opcode (mnemonic, class << 1 | nslot, width, modes), `calls` the call table:
/// bit 31 set is a bytecode offset, else the word target of a native `jal`, whose top bits are `native`'s.
#[repr(C)]
pub struct Image {
    pub code: *const u8,
    pub len: u64,
    pub shapes: *const u8,
    pub calls: *const u32,
    pub native: u64,
}

// Register fields of each class, in operand order: 1 rd, 2 rs, 3 rt. Classes 2, 6 to 10 end in an immediate.
const REGS: [[u8; 3]; 13] =
    [[1, 2, 3], [1, 3, 2], [1, 3, 0], [2, 3, 0], [1, 0, 0], [2, 0, 0], [3, 2, 0], [3, 0, 0], [2, 3, 0], [2, 0, 0], [0; 3], [0; 3], [1, 2, 0]];
const IMM: u16 = 0b0_0111_1100_0100;

// Mnemonic numbers: the order of `MNEMONICS` in bytecode.py.
const ADD: u8 = 0;
const ADDU: u8 = 1;
const SUB: u8 = 2;
const SUBU: u8 = 3;
const AND: u8 = 4;
const OR: u8 = 5;
const XOR: u8 = 6;
const NOR: u8 = 7;
const SLT: u8 = 8;
const SLTU: u8 = 9;
const DADD: u8 = 10;
const DADDU: u8 = 11;
const DSUB: u8 = 12;
const DSUBU: u8 = 13;
const MOVZ: u8 = 14;
const MOVN: u8 = 15;
const SLLV: u8 = 16;
const SRLV: u8 = 17;
const SRAV: u8 = 18;
const DSLLV: u8 = 19;
const DSRLV: u8 = 20;
const DSRAV: u8 = 21;
const SLL: u8 = 22;
const SRL: u8 = 23;
const SRA: u8 = 24;
const DSLL: u8 = 25;
const DSRL: u8 = 26;
const DSRA: u8 = 27;
const DSLL32: u8 = 28;
const DSRL32: u8 = 29;
const DSRA32: u8 = 30;
const MULT: u8 = 31;
const MULTU: u8 = 32;
const DIV: u8 = 33;
const DIVU: u8 = 34;
const DMULT: u8 = 35;
const DMULTU: u8 = 36;
const DDIV: u8 = 37;
const DDIVU: u8 = 38;
const MFHI: u8 = 39;
const MFLO: u8 = 40;
const MTHI: u8 = 41;
const MTLO: u8 = 42;
const ADDI: u8 = 43;
const ADDIU: u8 = 44;
const DADDI: u8 = 45;
const DADDIU: u8 = 46;
const SLTI: u8 = 47;
const SLTIU: u8 = 48;
const ANDI: u8 = 49;
const ORI: u8 = 50;
const XORI: u8 = 51;
const LB: u8 = 52;
const LBU: u8 = 53;
const SB: u8 = 54;
const LH: u8 = 55;
const LHU: u8 = 56;
const SH: u8 = 57;
const LW: u8 = 58;
const LWU: u8 = 59;
const SW: u8 = 60;
const LWL: u8 = 61;
const LWR: u8 = 62;
const SWL: u8 = 63;
const SWR: u8 = 64;
#[allow(dead_code)] // the default arm of the loads
const LD: u8 = 65;
const SD: u8 = 66;
const LDL: u8 = 67;
const LDR: u8 = 68;
const SDL: u8 = 69;
const SDR: u8 = 70;
const LUI: u8 = 71;
const BEQ: u8 = 72;
const BNE: u8 = 73;
const BLEZ: u8 = 74;
const BGTZ: u8 = 75;
const BLTZ: u8 = 76;
const BGEZ: u8 = 77;
const J: u8 = 78;
const JAL: u8 = 79;
const JR: u8 = 80;
const JALR: u8 = 81;

/// The return address of the outermost call: `jr ra` to it leaves `run`.
const RET: u64 = 1;

/// A control transfer, taken after the delay slot. `Call`'s register gets the return address, 0 for a tail call.
enum Act {
    Jump(u64),
    Call(u64, usize),
    Ret(u64),
}

fn s32(x: u64) -> u64 {
    x as i32 as u64
}

/// The high 64 bits of an unsigned 64 by 64 bit product.
fn mulhu(a: u64, b: u64) -> u64 {
    let (al, ah, bl, bh) = (a & 0xffff_ffff, a >> 32, b & 0xffff_ffff, b >> 32);
    let m = ah * bl + ((al * bl) >> 32);
    ah * bh + (m >> 32) + ((m & 0xffff_ffff) + al * bh >> 32)
}

/// The size in bytes of a memory op's access, from its mnemonic.
fn width(mn: u8) -> u32 {
    match mn {
        LB | LBU | SB => 1,
        LH | LHU | SH => 2,
        LW | LWU | SW | LWL | LWR | SWL | SWR => 4,
        _ => 8,
    }
}

/// lwl, lwr, ldl, ldr and the stores (big-endian guest): the bytes of the aligned word at `a` from the address to its end
/// (left) or from its start to the address (right), which sit at the matching end of the register. Gives the new register,
/// sign-extended from 32 bits for lwl and lwr as QEMU and Unicorn do.
unsafe fn unaligned<H: Host>(h: &mut H, mn: u8, a: u64, v: u64) -> u64 {
    unsafe {
        let n = width(mn) as u64;
        let k = a % n;
        let left = matches!(mn, LWL | LDL | SWL | SDL);
        let (from, cnt) = if left { (a, n - k) } else { (a - k, k + 1) };
        let shift = if left { (n - cnt) * 8 } else { 0 };
        let ones = if cnt == 8 { !0 } else { (1u64 << (cnt * 8)) - 1 };
        if matches!(mn, SWL | SWR | SDL | SDR) {
            h.wr(from, cnt as u32, (v >> shift) & ones);
            return v;
        }
        let r = (v & !(ones << shift)) | (h.rd(from, cnt as u32) << shift);
        if n == 4 { s32(r) } else { r }
    }
}

/// Runs the function at byte offset `entry` of the bytecode with a0 to a7 = `args` and `sp` as its stack pointer, until it
/// returns, and gives v0. `sp` is the top of memory of the cold code's own: not the caller's stack.
pub unsafe fn run<H: Host>(h: &mut H, im: &Image, entry: u32, args: [u64; 8], sp: u64) -> u64 {
    unsafe {
        let code = im.code as u64;
        let mut r = [0u64; 32];
        r[4..12].copy_from_slice(&args);
        r[29] = sp;
        r[31] = RET;
        let (mut hi, mut lo) = (0u64, 0u64);
        let mut pc = entry as u64;
        let mut pend: Option<Act> = None;
        loop {
            let p = im.code.add(pc as usize);
            let sh = im.shapes.add(*p as usize * 4);
            let (mn, cls, nslot, w, mut modes) = (*sh, (*sh.add(1) >> 1) as usize, *sh.add(1) & 1 != 0, *sh.add(2) as u32, *sh.add(3));
            let mut acc = u64::from_be((p.add(1) as *const u64).read_unaligned());
            let mut used = 0u32;
            let mut take = |n: u32| -> u64 {
                used += n;
                let v = if n == 0 { 0 } else { acc >> (64 - n) };
                acc = if n == 0 { 0 } else { acc << n };
                v
            };
            let mut f = [0usize; 4];
            let mut prev = 0usize;
            for t in *REGS.get_unchecked(cls) {
                if t == 0 {
                    break;
                }
                prev = match modes % 5 {
                    0 => take(5) as usize,
                    1 => 0,
                    2 => 29,
                    3 => 31,
                    _ => prev,
                };
                modes /= 5;
                f[t as usize] = prev;
            }
            let raw = if IMM >> cls & 1 != 0 { take(w) } else { 0 };
            let next = pc + 1 + ((used + 7) / 8) as u64;
            let (rd, rt, a, b) = (f[1], f[3], *r.get_unchecked(f[2]), *r.get_unchecked(f[3]));
            // the immediate as the mnemonic reads it: unsigned, or signed and (for memory) scaled
            let sext = if w == 0 { 0 } else { ((raw << (64 - w)) as i64 >> (64 - w)) as u64 };
            let imm = match mn {
                SLL..=DSRA32 | ANDI..=XORI | LUI | J | JAL => raw,
                LB..=SDR if w < 16 => sext.wrapping_mul(width(mn) as u64),
                _ => sext,
            };
            let sa = raw as u32;
            h.trace(pc, mn, &r);
            let mut act = None;
            match mn {
                ADD | ADDU => *r.get_unchecked_mut(rd) = s32(a.wrapping_add(b)),
                SUB | SUBU => *r.get_unchecked_mut(rd) = s32(a.wrapping_sub(b)),
                AND => *r.get_unchecked_mut(rd) = a & b,
                OR => *r.get_unchecked_mut(rd) = a | b,
                XOR => *r.get_unchecked_mut(rd) = a ^ b,
                NOR => *r.get_unchecked_mut(rd) = !(a | b),
                SLT => *r.get_unchecked_mut(rd) = ((a as i64) < (b as i64)) as u64,
                SLTU => *r.get_unchecked_mut(rd) = (a < b) as u64,
                DADD | DADDU => *r.get_unchecked_mut(rd) = a.wrapping_add(b),
                DSUB | DSUBU => *r.get_unchecked_mut(rd) = a.wrapping_sub(b),
                MOVZ => *r.get_unchecked_mut(rd) = if b == 0 { a } else { *r.get_unchecked(rd) },
                MOVN => *r.get_unchecked_mut(rd) = if b != 0 { a } else { *r.get_unchecked(rd) },
                SLL | SLLV => *r.get_unchecked_mut(rd) = s32((b as u32).wrapping_shl(if mn == SLL { sa } else { a as u32 }) as u64),
                SRL | SRLV => *r.get_unchecked_mut(rd) = s32((b as u32).wrapping_shr(if mn == SRL { sa } else { a as u32 }) as u64),
                SRA | SRAV => *r.get_unchecked_mut(rd) = (b as i32).wrapping_shr(if mn == SRA { sa } else { a as u32 }) as u64,
                DSLL | DSLLV | DSLL32 => *r.get_unchecked_mut(rd) = b.wrapping_shl(if mn == DSLLV { a as u32 } else { sa + if mn == DSLL32 { 32 } else { 0 } }),
                DSRL | DSRLV | DSRL32 => *r.get_unchecked_mut(rd) = b.wrapping_shr(if mn == DSRLV { a as u32 } else { sa + if mn == DSRL32 { 32 } else { 0 } }),
                DSRA | DSRAV | DSRA32 => *r.get_unchecked_mut(rd) = (b as i64).wrapping_shr(if mn == DSRAV { a as u32 } else { sa + if mn == DSRA32 { 32 } else { 0 } }) as u64,
                MULT => {
                    let x = (a as i32 as i64).wrapping_mul(b as i32 as i64) as u64;
                    (lo, hi) = (s32(x), s32(x >> 32));
                }
                MULTU => {
                    let x = (a as u32 as u64) * (b as u32 as u64);
                    (lo, hi) = (s32(x), s32(x >> 32));
                }
                DIV if b as i32 != 0 => (lo, hi) = (s32((a as i32).wrapping_div(b as i32) as u64), s32((a as i32).wrapping_rem(b as i32) as u64)),
                DIVU if b as u32 != 0 => (lo, hi) = (s32((a as u32 / b as u32) as u64), s32((a as u32 % b as u32) as u64)),
                DMULT | DMULTU => {
                    lo = a.wrapping_mul(b);
                    hi = mulhu(a, b);
                    if mn == DMULT {
                        hi = hi.wrapping_sub(if (a as i64) < 0 { b } else { 0 }).wrapping_sub(if (b as i64) < 0 { a } else { 0 });
                    }
                }
                DDIV if b != 0 => (lo, hi) = ((a as i64).wrapping_div(b as i64) as u64, (a as i64).wrapping_rem(b as i64) as u64),
                DDIVU if b != 0 => (lo, hi) = (a / b, a % b),
                MFHI => *r.get_unchecked_mut(rd) = hi,
                MFLO => *r.get_unchecked_mut(rd) = lo,
                MTHI => hi = a,
                MTLO => lo = a,
                ADDI | ADDIU => *r.get_unchecked_mut(rt) = s32(a.wrapping_add(imm)),
                DADDI | DADDIU => *r.get_unchecked_mut(rt) = a.wrapping_add(imm),
                SLTI => *r.get_unchecked_mut(rt) = ((a as i64) < imm as i64) as u64,
                SLTIU => *r.get_unchecked_mut(rt) = (a < imm) as u64,
                ANDI => *r.get_unchecked_mut(rt) = a & imm,
                ORI => *r.get_unchecked_mut(rt) = a | imm,
                XORI => *r.get_unchecked_mut(rt) = a ^ imm,
                LUI => *r.get_unchecked_mut(rt) = s32(imm << 16),
                LB..=SDR => {
                    let ea = a.wrapping_add(imm);
                    let n = width(mn);
                    match mn {
                        SB | SH | SW | SD => h.wr(ea, n, b),
                        LWL | LWR | LDL | LDR | SWL | SWR | SDL | SDR => {
                            let v = unaligned(h, mn, ea, b);
                            if matches!(mn, LWL | LWR | LDL | LDR) {
                                *r.get_unchecked_mut(rt) = v;
                            }
                        }
                        _ => {
                            let v = h.rd(ea, n);
                            *r.get_unchecked_mut(rt) = match mn {
                                LB => v as i8 as u64,
                                LH => v as i16 as u64,
                                LW => s32(v),
                                _ => v,
                            }
                        }
                    }
                }
                BEQ..=BGEZ => {
                    let c = match mn {
                        BEQ => a == b,
                        BNE => a != b,
                        BLEZ => a as i64 <= 0,
                        BGTZ => a as i64 > 0,
                        BLTZ => (a as i64) < 0,
                        _ => a as i64 >= 0,
                    };
                    if c {
                        act = Some(Act::Jump(next.wrapping_add(imm)));
                    }
                }
                J | JAL => {
                    let e = *im.calls.add(raw as usize);
                    let t = if e >> 31 != 0 { code + (e & 0x7fff_ffff) as u64 } else { im.native | (e as u64) << 2 };
                    act = Some(Act::Call(t, if mn == JAL { 31 } else { 0 }));
                }
                JR => act = Some(Act::Ret(r[31])),
                JALR => act = Some(Act::Call(a, rd)),
                _ => {}
            }
            r[0] = 0;
            let ctl = matches!(mn, BEQ..=JALR);
            if ctl && !nslot {
                pend = act;
                pc = next;
                continue;
            }
            pc = next;
            match if ctl { act } else { pend.take() } {
                None => {}
                Some(Act::Jump(t)) => pc = t,
                Some(Act::Call(t, link)) if t.wrapping_sub(code) < im.len => {
                    if link != 0 {
                        *r.get_unchecked_mut(link) = code + pc;
                    }
                    pc = t - code;
                }
                Some(Act::Call(t, link)) => {
                    let mut args = [0u64; 8];
                    args.copy_from_slice(&r[4..12]);
                    r[2] = h.call(t, args, r[29]);
                    if link == 0 {
                        if r[31] == RET {
                            return r[2];
                        }
                        pc = r[31] - code;
                    }
                }
                Some(Act::Ret(t)) => {
                    if t == RET {
                        return r[2];
                    }
                    pc = t - code;
                }
            }
        }
    }
}
