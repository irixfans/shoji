//! The one runtime symbol the code generator calls: the Windows x86 ABI grows a frame over 4 KiB through
//! `_alloca` (EAX = size). The PROM's stack is flat memory with no guard page, so nothing needs touching.
core::arch::global_asm!(
    ".globl __alloca",
    "__alloca:",
    "push ecx",
    "lea ecx, [esp + 8]",
    "sub ecx, eax",
    "mov eax, esp",
    "mov esp, ecx",
    "mov ecx, [eax]",
    "mov eax, [eax + 4]",
    "push eax",
    "ret",
);
