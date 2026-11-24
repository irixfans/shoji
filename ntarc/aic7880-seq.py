#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Make src/aic7880_seq.rs: the AIC-7880 sequencer program as the OpenBSD ahc driver downloads it.

    aic7880-seq.py aic7xxx_seq.h aic7xxx.seq > src/aic7880_seq.rs

aic7xxx_seq.h is OpenBSD's generated firmware (sys/dev/microcode/aic7xxx); aic7xxx.seq supplies the
copyright notice. The script does what ahc_loadseq and ahc_download_instr do for one configuration:
an Ultra wide initiator on a chip with no command channel and no queue registers, host SCBs paged
(AHC_PAGESCBS), no PCI cache line set. It applies the patch table, rebases jump targets, fills in the
downloadable constants and compresses each instruction for the pre-Ultra2 sequencer.

It also writes SEQ_FIFO_FIRST: the same program with the command phase filling the data FIFO before
SCSIEN is set (the order the firmware uses for AHC_SCB_BTT chips). QEMU's model refuses the stock
order (DFDAT written with SCSIEN set), so the stage's `aic-fifo-first` feature selects this one.
"""
import re
import sys

# the configuration (ahc_aic7880_setup for revision 0, then ahc_init)
FEATURES = {"ULTRA", "WIDE", "AUTOPAUSE"}
FLAGS = {"INITIATORROLE", "PAGESCBS"}
BUGS = {"TMODE_WIDEODD_BUG", "CACHETHEN_BUG", "PCI_MWI_BUG"}
PCI_CACHESIZE = 0

# ahc_patchN_func in aic7xxx_seq.h
PATCH = {
    0: lambda: False,
    1: lambda: "ULTRA2" in FEATURES,
    2: lambda: "TWIN" in FEATURES,
    3: lambda: "QUEUE_REGS" in FEATURES,
    4: lambda: "PAGESCBS" in FLAGS,
    5: lambda: "SEQUENCER_DEBUG" in FLAGS,
    6: lambda: "DT" not in FEATURES,
    7: lambda: "TARGETROLE" in FLAGS,
    8: lambda: "INITIATORROLE" in FLAGS,
    9: lambda: "CMD_CHAN" in FEATURES,
    10: lambda: "MULTI_TID" in FEATURES,
    11: lambda: "ULTRA" in FEATURES,
    12: lambda: "HS_MAILBOX" in FEATURES,
    13: lambda: "39BIT_ADDRESSING" in FLAGS,
    14: lambda: "PCI_MWI_BUG" in BUGS and PCI_CACHESIZE != 0,
    15: lambda: "ULTRA2" not in FEATURES,
    16: lambda: "AUTOFLUSH_BUG" in BUGS,
    17: lambda: "TMODE_WIDEODD_BUG" in BUGS,
    18: lambda: "PCI_2_1_RETRY_BUG" in BUGS,
    19: lambda: "SCB_BTT" in FLAGS,
    20: lambda: "WIDE" in FEATURES,
    21: lambda: "QUEUE_REGS" not in FEATURES,
    22: lambda: "CMD_CHAN" not in FEATURES,
    23: lambda: "SCBCHAN_UPLOAD_BUG" in BUGS,
}

# the downloadable constants, indexed as in aic7xxx.reg
SG_PREFETCH = max(PCI_CACHESIZE, 2 * 8)
CONSTS = [0, 1, (PCI_CACHESIZE - 1) & 0xff, ~(PCI_CACHESIZE - 1) & 0xff, SG_PREFETCH,
          ~(SG_PREFETCH - 1) & 0xff, (SG_PREFETCH - 1) & 0xff]

OP_AND, OP_ROL, OP_BMOV, OP_JMP = 1, 5, 6, 8


def load(path):
    text = open(path).read()
    prog = bytes(int(x, 16) for x in re.findall(r"0x([0-9a-f]{2})", text.split("seqprog[] = {")[1].split("};")[0]))
    patches = [(int(n), int(b), int(s), int(p)) for n, b, s, p in
               re.findall(r"\{\s*ahc_patch(\d+)_func,\s*(\d+),\s*(\d+),\s*(\d+)\s*\}", text)]
    return prog, patches


def check_patch(patches, cur, instr, skip):
    """ahc_check_patch: returns (cur, skip, keep)."""
    while cur < len(patches) and instr == patches[cur][1]:
        n, begin, skip_instr, skip_patch = patches[cur]
        if not PATCH[n]():
            skip = instr + skip_instr
            cur += skip_patch
        else:
            cur += 1
    return cur, skip, instr >= skip


def main():
    prog, patches = load(sys.argv[1])
    out = []
    cur, skip = 0, 0
    for i in range(len(prog) // 4):
        cur, skip, keep = check_patch(patches, cur, i, skip)
        if not keep:
            continue
        v = int.from_bytes(prog[4 * i:4 * i + 4], "little")
        imm, src = v & 0xff, v >> 8 & 0x1ff
        op, parity = v >> 27 & 0xf, v >> 31
        if op >= OP_JMP:
            addr = v >> 17 & 0x3ff
            c, s, off, j = 0, 0, 0, 0
            while j < addr:
                c, s, _ = check_patch(patches, c, j, s)
                if s > j:
                    end = min(addr, s)
                    off += end - j
                    j = s
                else:
                    j += 1
            addr -= off
            if parity:
                imm = CONSTS[imm]
            w = imm | src << 8 | addr << 16 | op << 25
        else:
            dst, ret = v >> 17 & 0x1ff, v >> 26 & 1
            if op != OP_ROL:
                if parity:
                    imm = CONSTS[imm]
                if op == OP_BMOV:
                    assert imm == 1, "BMOV of more than one byte"
                    op, imm = OP_AND, 0xff
            w = imm | src << 8 | dst << 16 | ret << 24 | op << 25
        assert src < 256 and w < 1 << 32
        out.append(w)
    # p_command_embedded: mvi DFCNTRL SCSIEN|SDMAEN|DIRECTION|FIFORESET; copy_to_fifo_6 x2; or DFCNTRL FIFOFLUSH
    DFCNTRL, ALLZEROS = 0x93, 0x6a
    i = out.index(0x35 | ALLZEROS << 8 | DFCNTRL << 16)
    assert out[i + 3] == 0x02 | DFCNTRL << 8 | DFCNTRL << 16 and out[i + 1] == out[i + 2]
    first = list(out)
    first[i] = 0x05 | ALLZEROS << 8 | DFCNTRL << 16
    first[i + 3] = 0x32 | DFCNTRL << 8 | DFCNTRL << 16
    seq = open(sys.argv[2]).read()
    lic = seq[seq.index("Copyright"):seq.index("$FreeBSD")]
    lic = "\n".join(l[3:].rstrip() if l.startswith(" * ") else l.lstrip(" *").rstrip() for l in lic.split("\n")).rstrip()
    print("//! The AIC-7880 sequencer program: the OpenBSD ahc driver's firmware (aic7xxx.seq, assembled)")
    print("//! after its patch table is applied for this stage's configuration, one little-endian word an")
    print("//! instruction as ahc_download_instr writes it. Generated by `ntarc/aic7880-seq.py`; do not edit.")
    print("//!")
    for l in lic.split("\n"):
        print(("//! " + l).rstrip())
    print()
    for name, words in (("SEQ", out), ("SEQ_FIFO_FIRST", first)):
        if name != "SEQ":
            print()
        print(f"pub const {name}: [u32; {len(words)}] = [")
        for k in range(0, len(words), 6):
            print("    " + ", ".join(f"{w:#010x}" for w in words[k:k + 6]) + ",")
        print("];")


main()
