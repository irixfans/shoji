//! The last step: keep the PROM's page directory, GDT and IDT (the kernel starts from that state under SGI's loader), change
//! the PCR pages, two descriptors and which KSEG0 aliases stay mapped, then call the kernel.
use crate::heap::get32;
use crate::place::{KSEG0, PAGE};

/// Virtual addresses of the PCR and the shared-data page, in the directory entry 0x3ff region.
const PCR_VA: u32 = 0xffdf_f000;
const SHARED_VA: u32 = 0xffdf_0000;
/// Present, writable, accessed, dirty.
const PTE_RW: u32 = 0x63;
const GDT_TSS: u32 = 0x28;
const GDT_PCR: u32 = 0x30;

/// Descriptor types whose KSEG0 alias is unmapped: memory nothing will use through it (free, the loader's own image and
/// stack), and the PROM's temporary memory below 16 MB (observed under SGI's loader, whose page tables this reproduces).
fn unmapped(kind: u32, base_page: u32) -> bool {
    matches!(kind, 2 | 4 | 8) || (kind == 5 && base_page < 0x1000)
}

fn cr3() -> u32 {
    let v: u32;
    unsafe { core::arch::asm!("mov {}, cr3", out(reg) v, options(nomem, nostack)) };
    v & !0xfff
}

/// The page-table entry of the KSEG0 or PCR address `va`, if its directory entry is present.
fn pte(va: u32) -> Option<*mut u32> {
    let pde = get32(cr3() + 4 * (va >> 22));
    (pde & 1 != 0).then(|| ((pde & !0xfff) + 4 * ((va >> 12) & 0x3ff)) as *mut u32)
}

/// Install the PCR and shared-data pages (`pcr_page` and the page after it), clearing the table behind directory entry 0x3ff
/// first, and unmap the KSEG0 alias of every page of `mdl` that `unmapped` says to. False if a table is missing.
pub fn map_pages(pcr_page: u32, mdl: u32) -> bool {
    let Some(first) = pte(0xffc0_0000) else { return false };
    unsafe {
        core::ptr::write_bytes(first as *mut u8, 0, PAGE as usize);
        *pte(PCR_VA).unwrap() = pcr_page * PAGE | PTE_RW;
        *pte(SHARED_VA).unwrap() = (pcr_page + 1) * PAGE | PTE_RW;
    }
    let mut d = get32(mdl);
    while d != mdl {
        let (kind, base, pages) = (get32(d + 8), get32(d + 12), get32(d + 16));
        if unmapped(kind, base) {
            for p in base..base + pages {
                if let Some(e) = pte(KSEG0 + p * PAGE) {
                    unsafe { *e = 0 };
                }
            }
        }
        d = get32(d);
    }
    true
}

#[repr(C, packed)]
struct Dtr {
    limit: u16,
    base: u32,
}

/// Point GDT entries 0x28 (task state) and 0x30 (PCR) at `tss` and the PCR, and reload GDTR and IDTR with the KSEG0 aliases of
/// the PROM's tables (limits unchanged). The segment registers keep what they cache.
pub fn load_tables(tss: u32) {
    let mut gdt = Dtr { limit: 0, base: 0 };
    let mut idt = Dtr { limit: 0, base: 0 };
    unsafe {
        core::arch::asm!("sgdt [{}]", "sidt [{}]", in(reg) &mut gdt, in(reg) &mut idt, options(nostack));
        let base = gdt.base;
        for (sel, at) in [(GDT_TSS, tss), (GDT_PCR, PCR_VA)] {
            let d = (base + sel) as usize;
            let (lo, mid, hi) = (at as u16, (at >> 16) as u8, (at >> 24) as u8);
            core::ptr::write_unaligned((d + 2) as *mut u16, lo);
            *((d + 4) as *mut u8) = mid;
            *((d + 7) as *mut u8) = hi;
        }
        gdt.base |= KSEG0;
        idt.base |= KSEG0;
        core::arch::asm!("lgdt [{}]", "lidt [{}]", in(reg) &gdt, in(reg) &idt, options(nostack));
        // the table walk above changed mappings: flush the TLB
        core::arch::asm!("mov {t}, cr3", "mov cr3, {t}", t = out(reg) _, options(nostack));
    }
}

/// Call the kernel with the loader block as its one argument. Returns only if the kernel does.
pub fn call_kernel(entry: u32, block: u32) {
    let f: extern "system" fn(u32) = unsafe { core::mem::transmute(entry as usize) };
    unsafe { core::arch::asm!("cli", options(nomem, nostack)) };
    f(block);
}
