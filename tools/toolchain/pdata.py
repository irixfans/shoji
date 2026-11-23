"""MIPS function-table (.pdata) entries from machine code.

NT's unwinder needs an entry per function that allocates a stack frame. An entry is
(begin, end, exception handler, handler data, prologue end), all virtual addresses. A
function with no frame is a leaf and gets none. Neither rustc nor LLVM emits these.
"""
import struct

SP, RA = 29, 31
SAVE_REGS = set(range(4, 8)) | set(range(16, 24)) | {30, 31}


def _f(w):
    return w >> 26, (w >> 21) & 31, (w >> 16) & 31, w & 0xffff


def _simm(v):
    return v - 0x10000 if v & 0x8000 else v


def is_frame_alloc(w):
    op, rs, rt, imm = _f(w)
    return op in (0x09, 0x19) and rs == SP and rt == SP and _simm(imm) < 0


def is_sp_store(w):
    op, rs, rt, imm = _f(w)
    return rs == SP and op in (0x2b, 0x3f, 0x39, 0x3d)  # sw sd swc1 sdc1


def _is_alu(w):
    """Register-only, non-branching instruction."""
    op, rs, rt, imm = _f(w)
    if op in (0x09, 0x19, 0x0c, 0x0d, 0x0e, 0x0f, 0x0a, 0x0b):
        return True
    return op == 0 and (w & 63) in (0x21, 0x23, 0x25, 0x24, 0x26, 0x27, 0x00, 0x02, 0x03, 0x04,
                                    0x06, 0x07, 0x2d, 0x2f, 0x2a, 0x2b, 0x2c, 0x2e)


def _is_load(w):
    return _f(w)[0] in (0x23, 0x37, 0x31, 0x35, 0x20, 0x24, 0x21, 0x25)


def _is_move(w):
    op, rs, rt, imm = _f(w)
    return op == 0 and (w & 63) in (0x21, 0x25, 0x2d) and (rt == 0 or rs == 0)


def prolog_end(words):
    """Index of the first instruction after the prologue, None if the function has no frame.

    The prologue is the stack allocation, the stores of ra, saved registers and argument
    home slots, and what the compiler interleaved with them. The Microsoft compiler also
    folds in argument copies and zero-extensions that follow the last store; the shipped
    Jazz and NEC HALs agree with this in 74 of 79 and 331 of 337 frames; the rest differ only
    by non-save instructions the scheduler hoisted into the prologue.
    """
    if not words or not is_frame_alloc(words[0]):
        return None
    size = -_simm(words[0] & 0xffff)
    last = i = 1
    written = set()
    ra_saved = False
    while i < len(words):
        w = words[i]
        op, rs, rt, imm = _f(w)
        if is_sp_store(w):
            fp = op in (0x39, 0x3d)
            if fp or (rt in SAVE_REGS and rt not in written and (rt not in range(4, 8) or _simm(imm) >= size)):
                ra_saved |= rt == RA
                last = i + 1
                i += 1
                continue
            break
        if _is_load(w):
            if rs != SP and ra_saved:
                break  # a load through another register, once ra is saved, is the body
            written.add(rt)
        elif _is_alu(w):
            written.add((w >> 11) & 31 if op == 0 else rt)
        else:
            break
        i += 1
    j = last
    while j < i:
        op, rs, rt, imm = _f(words[j])
        if (_is_move(words[j]) and (rs in range(4, 8) or rt in range(4, 8))) or \
                (op == 0x0c and rs in range(4, 8) and imm in (0xff, 0xffff)):
            j += 1
        else:
            break
    return j


def code_end(words, size):
    """Size of the code in a function whose tail may hold inline constants: through the
    delay slot of the last `jr ra`."""
    for k in range(len(words) - 1, -1, -1):
        if words[k] == 0x03e00008:
            return min(4 * (k + 2), size)
    return size


def words_of(data):
    return list(struct.unpack('<%dI' % (len(data) // 4), data[:len(data) // 4 * 4]))


def entry(code, trim=False):
    """(size, prologue offset) for a function's bytes, or None for a leaf."""
    w = words_of(code)
    pe = prolog_end(w)
    if pe is None:
        return None
    return (code_end(w, len(code)) if trim else len(code)), 4 * pe
