//! The 32-bit ELF loader the boot loader calls once it has seen the ELF magic and class 1: an
//! executable is loaded by its program headers, a relocatable object by its section headers
//! (placed at the end of the largest free area, then relocated). Byte order and machine are not
//! checked; a file of another type is refused.

mod sys;
#[cfg(all(test, not(target_arch = "mips")))]
mod sim;
#[cfg(all(test, not(target_arch = "mips")))]
mod tests;

use crate::env_core::{ENV_DEBUG, ENV_VERBOSE};
use crate::loader_elf32_regs::*;
use crate::rt::Global;
use sys::*;

// Messages, with the stock address of the first copy.
// 0x810513d0, 0x810513e0, 0x810513f4, 0x81051420
const MSG_DEBUGGING: &[u8] = b"debugging on!\n\0";
const MSG_LOADING_32: &[u8] = b"loading 32 bit ELF\n\0";
const MSG_HEADER_READ: &[u8] = b"Problem reading ELF header, err %d cnt %d.\0";
const MSG_HEADER_AT: &[u8] = b"elfhdr is 0x%x\n\0";
// 0x81051430, 0x81051450, 0x81051474, 0x8105148c, 0x810514a0
const MSG_ABOUT_PHDRS: &[u8] = b"about to load program headers\n\0";
const MSG_PHDRS_AT: &[u8] = b"load pgm headers at file offset %x\n\0";
const MSG_PHENTSIZE: &[u8] = b"header entry size %d\n\0";
const MSG_PHNUM: &[u8] = b"%d entries in file\n\0";
const MSG_PHDR: &[u8] = b"%d: type %x, offset %x, vaddr %x, file size %x, mem size %x, flags %x, align %x\n\0";
// 0x81050f20, 0x81050f5c, 0x81050f68, 0x81050fbc, 0x81050fe4, 0x81050ffc, 0x81051028
const MSG_STRUCT_AT: &[u8] = b"loading ELF structure at offset 0x%x into memory at 0x%x\n\0";
const MSG_GOT_IOB: &[u8] = b"got iob\n\0";
const MSG_SEEK_BACK: &[u8] = b"need to seek backward to offset %d (currently at %d).\n  Closing and reopening file\n\0";
const MSG_REOPEN: &[u8] = b"Error reopening file in reverse seek.\0";
const MSG_SEEK: &[u8] = b"Error seeking to %d.\0";
const MSG_READ: &[u8] = b"Problem reading ELF structure at offset %d.\0";
const MSG_SHORT: &[u8] = b"Problem reading ELF structure. %d read of %d.\0";
// 0x81051058 and again 0x81051278, 0x81051098
const MSG_NO_FIT: &[u8] = b"Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.\0";
const MSG_OVERLAP: &[u8] =
    b"Range check failure: Section start 0x%x, size 0x%x.\nSection would overwrite an already loaded program.\0";
// 0x81051100 and 0x81051220, 0x81051104 and 0x810512f8, 0x81051108, 0x8105112c and 0x810513ac
const MSG_D: &[u8] = b"%d\0";
const MSG_PLUS_D: &[u8] = b"+%d\0";
const MSG_LOADED_SEGMENT: &[u8] = b"loaded segment %d at %x, length %x\n\0";
const MSG_ENTRY: &[u8] = b" entry: 0x%x\n\0";
// 0x8105113c, 0x81051148 and 0x810513bc
#[cfg_attr(not(target_arch = "mips"), allow(dead_code))]
const NAME_KERNNAME: &[u8] = b"kernname\0";
const MSG_LIST_INIT: &[u8] = b"list init %x %x %x\n\0";
// 0x81051174, 0x81051190, 0x810511d0, 0x810511e4, 0x81051224, 0x8105123c, 0x81051250
const MSG_LOADING_REL: &[u8] = b"loading Elf32 relocatable\n\0";
const MSG_PHDR_IN_REL: &[u8] = b"Elf Program header shows some segments in a relocatable file.\0";
const MSG_NO_MEMORY: &[u8] = b"Ran out of memory.\0";
const MSG_ABOUT_TO_READ: &[u8] = b"about to read 0x%x bytes from ELF header at offset 0x%x\n\0";
const MSG_ADDING: &[u8] = b"adding up image size\n\0";
const MSG_IMAGE_SIZE: &[u8] = b"imagesize = 0x%x\n\0";
const MSG_NO_DESCRIPTOR: &[u8] = b"No free memory descriptors available.\0";
// 0x810512b8, 0x810512cc, 0x810512ec, 0x810512fc and 0x81051334, 0x81051318
const MSG_ALIGNMENT: &[u8] = b"alignment is 0x%x \0";
const MSG_ROUNDING: &[u8] = b"rounding addr up from 0x%llx \0";
const MSG_ROUNDED: &[u8] = b"to 0x%llx \0";
const MSG_LOAD_FAILED: &[u8] = b"Load failed from offset %d.\0";
const MSG_RAW_ADDRESS: &[u8] = b"ks[%d].ks_raw == 0x%llx\n\0";
// 0x81051350, 0x8105136c, 0x81051388, 0x8105139c
const MSG_STRTAB_FAILED: &[u8] = b"String table load failed.\0";
const MSG_SYMTAB_FAILED: &[u8] = b"Symbol table load failed.\0";
const MSG_RELOC_FAILED: &[u8] = b"Relocation failed.\0";
const MSG_ERR_IS: &[u8] = b"err is 0x%x\n\0";
// 0x810515f0
const MSG_SIZE_TABLE: &[u8] = b"val_rel_size table inconsistent with number of relocation entries\0";
// The names the loader takes as the entry point when the header has none: 0x8105115c, 0x81051164, 0x8105116c
const ENTRY_NAMES: [&[u8]; 3] = [b"__start\0", b"startsc\0", b"start\0"];

/// Where the last read ended: the next structure is read without a seek when it starts there.
static FILE_POSITION: Global<u32> = Global::new(0);
/// The entry symbol found in a relocatable file's symbols: whether, its value and its section.
static ENTRY_FOUND: Global<u32> = Global::new(0);
static ENTRY_VALUE: Global<u32> = Global::new(0);
static ENTRY_SECTION: Global<u32> = Global::new(0);
/// Set once a section marked executable has been placed.
static EXEC_SEEN: Global<u32> = Global::new(0);
/// Where that section went. Stock stores both words of the pair to the first and never writes the
/// second, which is what a header entry is moved by: 0.
static EXEC_BASE_HIGH: Global<u32> = Global::new(0);
static EXEC_BASE_LOW: Global<u32> = Global::new(0);
/// The table of where each section was placed, 16 bytes a section.
static LOAD_TABLE: Global<u32> = Global::new(0);
/// The relocation engine's state: the section header table, the symbol table, the running addend,
/// whether the symbol is local, and the address of the field being patched.
static SECTIONS: Global<u32> = Global::new(0);
static SYMBOLS: Global<u32> = Global::new(0);
static ADDEND: Global<u32> = Global::new(0);
static SYMBOL_LOCAL: Global<u32> = Global::new(0);
static RELOC_ADDRESS: Global<u32> = Global::new(0);
/// The field being patched, read from the image: a word at 0, a halfword at 4 and a doubleword at 8.
static FIELD: Global<[u8; 16]> = Global::new([0; 16]);
const AT_WORD: usize = 0;
const AT_HALF: usize = 4;
const AT_DOUBLE: usize = 8;
const AT_DOUBLE_LOW: usize = 12;

#[inline(always)]
fn debug() -> bool {
    *ENV_DEBUG.get() != 0
}

#[inline(always)]
fn verbose() -> bool {
    *ENV_VERBOSE.get() != 0
}

#[inline(always)]
fn divide(n: u32, d: u32) -> u32 {
    match n.checked_div(d) {
        Some(q) => q,
        None => divide_by_zero(),
    }
}

/// Stock divides without a check and the trap the compiler left takes over.
#[inline(always)]
fn divide_by_zero() -> ! {
    #[cfg(target_arch = "mips")]
    unsafe {
        core::arch::asm!("break 7, 0", options(noreturn))
    }
    #[cfg(not(target_arch = "mips"))]
    panic!("divide by zero");
}

#[inline(always)]
fn field_word(at: usize) -> u32 {
    let f = FIELD.get();
    u32::from_be_bytes([f[at], f[at + 1], f[at + 2], f[at + 3]])
}

#[inline(always)]
fn set_field_word(at: usize, v: u32) {
    FIELD.get()[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

#[inline(always)]
fn field_half(at: usize) -> u32 {
    let f = FIELD.get();
    u32::from(u16::from_be_bytes([f[at], f[at + 1]]))
}

#[inline(always)]
fn sign16(v: u32) -> u32 {
    v as u16 as i16 as i32 as u32
}

/// Read `count` bytes at file offset `offset` into `dest`. A file read through the network
/// driver cannot seek back, so it is closed and opened again first. The descriptor may change.
#[inline(never)]
fn read_at(path: u32, fd: &mut u32, count: u32, offset: u32, dest: u32) -> u32 {
    let mut position = *FILE_POSITION.get();
    if debug() {
        printf(MSG_STRUCT_AT, &[offset, dest]);
    }
    let driver = match fs_driver(*fd) {
        Some(d) => d,
        None => return EBADF,
    };
    if debug() {
        printf(MSG_GOT_IOB, &[]);
    }
    if driver == tftp_driver() && offset < position {
        let saved_verbose = *ENV_VERBOSE.get();
        if debug() {
            printf(MSG_SEEK_BACK, &[offset, position]);
        }
        close(*fd);
        *ENV_VERBOSE.get() = 0;
        let (rc, new_fd) = open(path, 0);
        *fd = new_fd;
        position = 0;
        *ENV_VERBOSE.get() = saved_verbose;
        *FILE_POSITION.get() = 0;
        if rc != 0 {
            report(path, MSG_REOPEN, 0, 0);
            return rc;
        }
    }
    if offset != position {
        let rc = seek(*fd, 0, offset);
        if rc != 0 {
            report(path, MSG_SEEK, offset, 0);
            return rc;
        }
    }
    let mut got = 0;
    let rc = read(*fd, dest, count, &mut got);
    if rc != 0 {
        report(path, MSG_READ, offset, 0);
        return rc;
    }
    if count != got {
        report(path, MSG_SHORT, got, count);
        return EIO;
    }
    *FILE_POSITION.get() = offset.wrapping_add(count);
    0
}

/// `read_at` into a new buffer, whose address goes to `out` (0 when there is no memory).
#[inline(never)]
fn read_alloc(path: u32, fd: &mut u32, count: u32, offset: u32, out: &mut u32) -> u32 {
    *out = malloc_aligned_dma(count);
    if *out == 0 {
        return ENOMEM;
    }
    read_at(path, fd, count, offset, *out)
}

/// The loader for an executable: each loadable segment goes to its address, header and program
/// header table included when the segment starts at file offset 0.
#[inline(never)]
fn load_segments(path: u32, fd: u32, entry_out: u32, hdr: u32, phdrs: u32) -> u32 {
    let mut fd = fd;
    let mut lowest = u32::MAX;
    let mut highest = 0;
    let mut count = r16(hdr + EH_PHNUM);
    let mut printed = 0;
    let mut index = 0;
    let mut ph = phdrs;
    while count != 0 {
        if r32(ph + PH_TYPE) == PT_LOAD {
            let vaddr = r32(ph + PH_VADDR);
            let memsz = r32(ph + PH_MEMSZ);
            let filesz = r32(ph + PH_FILESZ);
            let phys = vaddr & PHYS_MASK;
            if !fits_free(phys, memsz) {
                report(path, MSG_NO_FIT, phys, memsz);
                close(fd);
                free_dma(phdrs);
                return ENOMEM;
            }
            if overlaps_loaded(vaddr, memsz) != 0 {
                report(path, MSG_OVERLAP, vaddr, memsz);
                free_dma(phdrs);
                close(fd);
                return ENOMEM;
            }
            if verbose() && filesz != 0 {
                if printed != 0 {
                    putchar(u32::from(b'+'));
                }
                printed += 1;
                printf(MSG_D, &[filesz]);
            }
            let mut dest = vaddr;
            let mut file_offset = r32(ph + PH_OFFSET);
            if file_offset == 0 {
                let first = if filesz < 0x35 { filesz } else { 0x34 };
                memmove(hdr, vaddr, first);
                dest = vaddr.wrapping_add(first);
                file_offset = dest.wrapping_sub(vaddr);
                if file_offset == r32(hdr + EH_PHOFF) {
                    let table = r16(hdr + EH_PHENTSIZE) * r16(hdr + EH_PHNUM);
                    let n = if filesz < first.wrapping_add(table) { filesz.wrapping_sub(first) } else { table };
                    memmove(phdrs, dest, n);
                    dest = dest.wrapping_add(n);
                    file_offset = dest.wrapping_sub(vaddr);
                }
            }
            let rc = read_at(path, &mut fd, filesz.wrapping_sub(dest).wrapping_add(vaddr), file_offset, dest);
            if rc != 0 {
                free_dma(phdrs);
                close(fd);
                return rc;
            }
            let zero = memsz.wrapping_sub(filesz);
            if (zero as i32) > 0 {
                if verbose() {
                    printf(MSG_PLUS_D, &[zero]);
                }
                memset_zero(filesz.wrapping_add(vaddr), zero);
            }
            if phys < lowest {
                lowest = phys;
            }
            let end = memsz.wrapping_add(phys);
            if highest < end {
                highest = end.wrapping_sub(1);
            }
            if debug() {
                printf(MSG_LOADED_SEGMENT, &[index, vaddr, memsz]);
            }
            count = r16(hdr + EH_PHNUM);
        }
        index += 1;
        if (index as i32) >= (count as i32) {
            break;
        }
        ph += PH_SIZE;
    }
    if verbose() {
        printf(MSG_ENTRY, &[r32(hdr + EH_ENTRY)]);
    }
    w32(entry_out, r32(hdr + EH_ENTRY));
    free_dma(phdrs);
    close(fd);
    set_kernname(path);
    flush_all();
    if debug() {
        printf(MSG_LIST_INIT, &[lowest, highest, highest.wrapping_sub(lowest)]);
    }
    list_init(lowest, highest)
}

/// Whether the section was placed by its address already: allocated, and with contents or without.
#[inline(always)]
fn placed(section: u32) -> bool {
    let ty = r32(section + SH_TYPE);
    r32(section + SH_FLAGS) & SHF_ALLOC != 0 && (ty == SHT_PROGBITS || ty == SHT_NOBITS)
}

/// A table section the relocations need (symbols, then strings): keep the one of the section
/// being relocated, freeing the previous one unless it is a placed section.
#[inline(always)]
fn switch_section(
    path: u32, fd: &mut u32, secs: u32, index: u32, current: &mut i32, data: &mut u32, message: &'static [u8],
) -> u32 {
    if *current == index as i32 {
        return 0;
    }
    if *current >= 0 {
        let old = secs.wrapping_add((*current as u32).wrapping_mul(SH_SIZE));
        if !placed(old) {
            free_dma(*data);
            *data = 0;
            let row = *LOAD_TABLE.get() + (*current as u32) * LT_SIZE;
            w32(row + LT_LOW, 0);
            w32(row + LT_HIGH, 0);
        }
    }
    let sec = secs + index * SH_SIZE;
    *current = index as i32;
    if placed(sec) {
        *data = r32(*LOAD_TABLE.get() + index * LT_SIZE + LT_LOW) | KSEG0;
        return 0;
    }
    let rc = read_alloc(path, fd, r32(sec + SH_BYTES), r32(sec + SH_OFFSET), data);
    if rc != 0 {
        report(path, message, 0, 0);
    }
    rc
}

/// Release what a relocatable load holds that it did not place: the index says which section a
/// buffer stands for.
#[inline(always)]
fn release_table(secs: u32, index: i32, data: u32, error: u32) {
    if index >= 0 {
        let sec = secs.wrapping_add((index as u32).wrapping_mul(SH_SIZE));
        if !placed(sec) || error != 0 {
            free_dma(data);
        }
    }
}

/// The loader for a relocatable object: the allocated sections go one after another in the largest
/// free area, ending at its end, then each relocation section is applied to its target.
#[inline(never)]
fn load_relocatable(path: u32, fd: u32, entry_out: u32, hdr: u32) -> u32 {
    let mut fd = fd;
    *ENTRY_FOUND.get() = 0;
    let mut image_size = 0u32;
    let mut current_symtab: i32 = -1;
    let mut current_rel: i32 = -1;
    let mut current_strtab: i32 = -1;
    let mut rel_data = 0;
    let mut symtab_data = 0;
    let mut strtab_data = 0;
    *EXEC_SEEN.get() = 0;
    let mut secs = 0;
    let mut top = 0;
    let mut error;
    if debug() {
        printf(MSG_LOADING_REL, &[]);
    }
    'work: {
        if r16(hdr + EH_PHNUM) != 0 {
            report(path, MSG_PHDR_IN_REL, 0, 0);
            error = 4;
            break 'work;
        }
        let shnum = r16(hdr + EH_SHNUM);
        *LOAD_TABLE.get() = malloc_aligned_dma(shnum * LT_SIZE);
        if *LOAD_TABLE.get() == 0 {
            report(path, MSG_NO_MEMORY, 0, 0);
            error = ENOMEM;
            break 'work;
        }
        memset_zero(*LOAD_TABLE.get(), shnum * LT_SIZE);
        let bytes = r16(hdr + EH_SHENTSIZE) * shnum;
        if debug() {
            printf(MSG_ABOUT_TO_READ, &[bytes, r32(hdr + EH_SHOFF)]);
        }
        // A failure before the headers are read frees an unset stack word in stock; nothing here.
        secs = 0;
        if verbose() {
            printf(MSG_D, &[bytes]);
        }
        error = read_alloc(path, &mut fd, bytes, r32(hdr + EH_SHOFF), &mut secs);
        if error != 0 {
            if secs != 0 {
                free_dma(secs);
            }
            close(fd);
            return error;
        }
        if debug() {
            printf(MSG_ADDING, &[]);
        }
        let mut sec = secs;
        for _ in 0..shnum {
            let ty = r32(sec + SH_TYPE);
            if r32(sec + SH_FLAGS) & SHF_ALLOC != 0 && (ty == SHT_PROGBITS || ty == SHT_NOBITS) {
                image_size = image_size.wrapping_add(r32(sec + SH_BYTES)).wrapping_add(r32(sec + SH_ALIGN)).wrapping_sub(1);
                if debug() {
                    printf(MSG_IMAGE_SIZE, &[image_size]);
                }
            }
            sec += SH_SIZE;
        }
        let area = top_free_descriptor();
        if area == 0 {
            report(path, MSG_NO_DESCRIPTOR, 0, 0);
            error = ENOMEM;
            break 'work;
        }
        top = (r32(area + MD_BASE_PAGE).wrapping_add(r32(area + MD_PAGE_COUNT)) << PAGE_SHIFT).wrapping_sub(image_size);
        if !fits_free(top, image_size) {
            report(path, MSG_NO_FIT, top, image_size);
            error = ENOMEM;
            break 'work;
        }
        let mut high = 0u32;
        let mut low = top | KSEG0;
        let mut sec = secs;
        for i in 0..shnum {
            if placed(sec) {
                let align = r32(sec + SH_ALIGN);
                if debug() {
                    printf(MSG_ALIGNMENT, &[align]);
                }
                if debug() {
                    printf(MSG_ROUNDING, &[0, high, low]);
                }
                // The mask has no high word, so the address's high word is lost.
                let mask = align.wrapping_sub(1);
                low = low.wrapping_add(mask) & !mask;
                high = 0;
                if debug() {
                    printf(MSG_ROUNDED, &[0, high, low]);
                }
                if *EXEC_SEEN.get() == 0 && r32(sec + SH_FLAGS) & SHF_EXEC == SHF_EXEC {
                    *EXEC_SEEN.get() = 1;
                    // Both stores go to the same word, as in stock.
                    *EXEC_BASE_HIGH.get() = high;
                    *EXEC_BASE_HIGH.get() = low;
                }
                if r32(sec + SH_TYPE) == SHT_NOBITS {
                    memset_zero(low | KSEG0, r32(sec + SH_BYTES));
                } else {
                    if verbose() && r32(sec + SH_BYTES) != 0 {
                        printf(MSG_PLUS_D, &[r32(sec + SH_BYTES)]);
                    }
                    error = read_at(path, &mut fd, r32(sec + SH_BYTES), r32(sec + SH_OFFSET), low | KSEG0);
                    if error != 0 {
                        report(path, MSG_LOAD_FAILED, r32(sec + SH_OFFSET), 0);
                        break 'work;
                    }
                }
                let row = *LOAD_TABLE.get() + i * LT_SIZE;
                w32(row + LT_HIGH, high);
                w32(row + LT_LOW, low);
                if debug() {
                    printf(MSG_RAW_ADDRESS, &[i, r32(row + LT_HIGH), r32(row + LT_LOW)]);
                }
                low = low.wrapping_add(r32(sec + SH_BYTES));
            }
            sec += SH_SIZE;
        }
        let mut sec = secs;
        let mut i = 0;
        if shnum != 0 {
            loop {
                let ty = r32(sec + SH_TYPE);
                if (ty == SHT_RELA || ty == SHT_REL) && placed(secs.wrapping_add(r32(sec + SH_INFO).wrapping_mul(SH_SIZE))) {
                    current_rel = i as i32;
                    if placed(sec) {
                        rel_data = r32(*LOAD_TABLE.get() + i * LT_SIZE + LT_LOW) | KSEG0;
                    } else {
                        error = read_alloc(path, &mut fd, r32(sec + SH_BYTES), r32(sec + SH_OFFSET), &mut rel_data);
                        if error != 0 {
                            report(path, MSG_LOAD_FAILED, r32(sec + SH_OFFSET), 0);
                            break 'work;
                        }
                    }
                    let symtab_index = r32(sec + SH_LINK);
                    let strtab_index = r32(secs + symtab_index * SH_SIZE + SH_LINK);
                    let (cs, sd) = (&mut current_strtab, &mut strtab_data);
                    error = switch_section(path, &mut fd, secs, strtab_index, cs, sd, MSG_STRTAB_FAILED);
                    if error != 0 {
                        break 'work;
                    }
                    let (cs, sd) = (&mut current_symtab, &mut symtab_data);
                    error = switch_section(path, &mut fd, secs, symtab_index, cs, sd, MSG_SYMTAB_FAILED);
                    if error != 0 {
                        break 'work;
                    }
                    find_entry_symbol(secs, i, symtab_data, strtab_data);
                    let base = r32(*LOAD_TABLE.get() + r32(sec + SH_INFO) * LT_SIZE + LT_LOW);
                    error = relocate_section(secs, i, rel_data, symtab_data, base);
                    if error != 0 {
                        report(path, MSG_RELOC_FAILED, 0, 0);
                        break 'work;
                    }
                    if !placed(sec) {
                        free_dma(rel_data);
                        let row = *LOAD_TABLE.get() + i * LT_SIZE;
                        w32(row + LT_HIGH, 0);
                        w32(row + LT_LOW, 0);
                    }
                    current_rel = -1;
                    rel_data = 0;
                }
                i += 1;
                sec += SH_SIZE;
                if i >= shnum {
                    break;
                }
            }
        }
    }
    if debug() {
        printf(MSG_ERR_IS, &[error]);
    }
    if secs != 0 {
        free_dma(secs);
    }
    if *LOAD_TABLE.get() != 0 {
        free_dma(*LOAD_TABLE.get());
    }
    if current_rel >= 0 {
        // Stock tests the section of the symbol table here, not the relocation section.
        let sec = secs.wrapping_add((current_symtab as u32).wrapping_mul(SH_SIZE));
        if !placed(sec) || error != 0 {
            free_dma(rel_data);
        }
    }
    release_table(secs, current_symtab, symtab_data, error);
    release_table(secs, current_strtab, strtab_data, error);
    close(fd);
    flush_all();
    if error != 0 {
        return error;
    }
    let entry = r32(hdr + EH_ENTRY);
    if entry != 0 {
        w32(hdr + EH_ENTRY, entry.wrapping_add(*EXEC_BASE_LOW.get()));
    } else if *ENTRY_FOUND.get() != 0 {
        let section_base = r32(*LOAD_TABLE.get() + *ENTRY_SECTION.get() * LT_SIZE + LT_LOW);
        w32(hdr + EH_ENTRY, section_base.wrapping_add(*ENTRY_VALUE.get()));
    } else {
        w32(hdr + EH_ENTRY, *EXEC_BASE_LOW.get());
    }
    if verbose() {
        printf(MSG_ENTRY, &[r32(hdr + EH_ENTRY)]);
    }
    w32(entry_out, r32(hdr + EH_ENTRY));
    let last = image_size.wrapping_add(top).wrapping_sub(1);
    if debug() {
        printf(MSG_LIST_INIT, &[top, last, last.wrapping_sub(top)]);
    }
    list_init(top, last)
}

/// Take the symbol the program starts at, once, from the first of the three names that matches.
#[inline(never)]
fn find_entry_symbol(secs: u32, rel_index: u32, symbols: u32, strings: u32) {
    if *ENTRY_FOUND.get() != 0 {
        return;
    }
    let symtab = secs + r32(secs + rel_index * SH_SIZE + SH_LINK) * SH_SIZE;
    let count = divide(r32(symtab + SH_BYTES), r32(symtab + SH_ENTSIZE));
    if (count as i32) <= 0 {
        return;
    }
    let mut sym = symbols;
    let mut index = 0i32;
    loop {
        for name in ENTRY_NAMES {
            if strcmp(strings.wrapping_add(r32(sym + SYM_NAME)), static_addr(name)) == 0 {
                *ENTRY_VALUE.get() = r32(sym + SYM_VALUE);
                *ENTRY_FOUND.get() = 1;
                *ENTRY_SECTION.get() = r16(sym + SYM_SHNDX);
            }
            if *ENTRY_FOUND.get() != 0 {
                break;
            }
        }
        index += 1;
        sym += SYM_SIZE;
        if index >= count as i32 || *ENTRY_FOUND.get() != 0 {
            return;
        }
    }
}

/// The relocation that follows `index` for the same symbol with type LO16: the partner of a high half.
#[inline(never)]
fn find_paired_lo16(index: i32, count: i32, table: u32) -> u32 {
    let symbol = r32(table.wrapping_add((index as u32) * REL_SIZE) + R_INFO) >> 8;
    let mut i = index + 1;
    while i < count {
        let entry = table.wrapping_add((i as u32) * REL_SIZE);
        let info = r32(entry + R_INFO);
        if info & 0xff == R_MIPS_LO16 && info >> 8 == symbol {
            return entry;
        }
        i += 1;
    }
    0
}

/// Whether a jump to `target` from the delay slot after `at` leaves the 256 MiB region.
#[inline(always)]
fn jump_leaves_region(target: u32, at: u32) -> bool {
    (at.wrapping_add(4)) & JUMP_REGION != target & JUMP_REGION
}

/// Stock abandons a relocation by a long jump to the start of `relocate_section`; the code is
/// what that call returns.
#[inline(always)]
fn relocation_abort(code: u32) -> u32 {
    code
}

/// Copy the field a relocation patches into the buffer of its size.
#[inline(always)]
fn read_field(size: u32, base: u32, offset: u32) {
    let at = match size {
        0 => return,
        2 => AT_HALF,
        4 => AT_WORD,
        8 => AT_DOUBLE,
        // Stock then copies to an uninitialised address; no table row has such a size.
        _ => {
            printf(MSG_SIZE_TABLE, &[]);
            return;
        }
    };
    let src = base.wrapping_add(offset);
    for i in 0..size {
        FIELD.get()[at + i as usize] = r8(src.wrapping_add(i)) as u8;
    }
}

/// The reverse of `read_field`.
#[inline(always)]
fn write_field(size: u32, base: u32, offset: u32) -> Result<(), u32> {
    let at = match size {
        0 => return Ok(()),
        2 => AT_HALF,
        4 => AT_WORD,
        8 => AT_DOUBLE,
        _ => return Err(relocation_abort(ABORT_UNSUPPORTED)),
    };
    let dst = base.wrapping_add(offset);
    for i in 0..size {
        w8(dst.wrapping_add(i), u32::from(FIELD.get()[at + i as usize]));
    }
    Ok(())
}

/// How the addend of an entry with its own addend (type RELA) enters the running addend.
#[inline(always)]
fn addend_from_rela(choice: u32, entry: u32) -> Result<(), u32> {
    match choice {
        1 | 2 | 3 | 4 | 6 | 8 | 11 => {
            *ADDEND.get() = ADDEND.get().wrapping_add(r32(entry + R_ADDEND));
            Ok(())
        }
        5 | 7 | 9 | 10 => Err(relocation_abort(ABORT_UNSUPPORTED)),
        _ => Ok(()),
    }
}

/// How the addend is read from the field the entry patches (type REL).
#[inline(always)]
fn addend_from_field(choice: u32, index: i32, count: i32, base: u32, table: u32) -> Result<(), u32> {
    let add = |v: u32| *ADDEND.get() = ADDEND.get().wrapping_add(v);
    match choice {
        1 => add(field_half(AT_HALF)),
        2 => add(field_word(AT_WORD)),
        3 => add((field_word(AT_WORD) & JUMP_TARGET) << 2),
        4 | 5 => {
            if choice == 5 && *SYMBOL_LOCAL.get() == 0 {
                return Ok(());
            }
            let lo = find_paired_lo16(index, count, table);
            if lo == 0 {
                return Err(relocation_abort(ABORT_UNSUPPORTED));
            }
            let at = r32(lo + R_OFFSET).wrapping_add(base);
            let word = u32::from_be_bytes([r8(at) as u8, r8(at + 1) as u8, r8(at + 2) as u8, r8(at + 3) as u8]);
            add((field_word(AT_WORD) << 16).wrapping_add(sign16(word)));
        }
        6 | 11 => add(sign16(field_word(AT_WORD))),
        7 | 9 | 10 => return Err(relocation_abort(ABORT_UNSUPPORTED)),
        8 => add(field_word(AT_DOUBLE_LOW)),
        _ => {}
    }
    Ok(())
}

/// The address a relocation refers to: the symbol's section's address, plus the symbol's value for
/// an object or a function, as the table's choice says.
#[inline(never)]
fn symbol_value(symbol: u32, choice: u32) -> Result<u32, u32> {
    let sym = *SYMBOLS.get() + symbol * SYM_SIZE;
    let section = r16(sym + SYM_SHNDX);
    let section_base = r32(*LOAD_TABLE.get() + section * LT_SIZE + LT_LOW);
    let mut value = section_base;
    let ty = r8(sym + SYM_INFO) & 0xf;
    if ty == STT_OBJECT || ty == STT_FUNC {
        value = value.wrapping_add(r32(sym + SYM_VALUE));
    }
    let flags = r32(*SECTIONS.get() + section * SH_SIZE + SH_FLAGS);
    let choice = if flags & SHF_UNSUPPORTED == 0 { choice } else { 4 };
    match choice.wrapping_sub(2) {
        0..=3 => Err(relocation_abort(ABORT_UNSUPPORTED)),
        4 => Ok(value.wrapping_sub(section_base)),
        _ => Ok(value),
    }
}

/// Combine the symbol address with the running addend into the field buffer, unless `pending`
/// (the next entry patches the same field). Returns 0, 1 (type), 2 (16 bits) or 4 (jump region).
#[inline(never)]
fn apply_relocation(value: u32, ty: u32, pending: bool) -> u32 {
    let mut v = value;
    let mut status = 0;
    let addend = *ADDEND.get();
    match ty {
        0 | 3 => {}
        1 => {
            v = field_half(AT_HALF).wrapping_add(v).wrapping_add(sign16(addend));
            if !pending {
                set_field_word(AT_WORD, v);
                if (v as i32) < -0x8000 || (v as i32) >= 0x8000 {
                    status = 2;
                }
                FIELD.get()[AT_HALF..AT_HALF + 2].copy_from_slice(&(v as u16).to_be_bytes());
            }
        }
        2 | 32 => {
            v = addend.wrapping_add(v);
            if !pending {
                set_field_word(AT_WORD, v);
            }
        }
        4 => {
            v = v.wrapping_add(addend);
            if !pending {
                if jump_leaves_region(v, *RELOC_ADDRESS.get()) {
                    status = 4;
                } else {
                    set_field_word(AT_WORD, (field_word(AT_WORD) & OPCODE_MASK) | ((v >> 2) & JUMP_TARGET));
                }
            }
        }
        5 => {
            v = v.wrapping_add(addend);
            if !pending {
                set_field_word(AT_WORD, (field_word(AT_WORD) & HALF_HIGH) | (v.wrapping_add(HALF_ROUND) >> 16 & 0xffff));
            }
        }
        6 => {
            v = v.wrapping_add(sign16(addend));
            if !pending {
                set_field_word(AT_WORD, (field_word(AT_WORD) & HALF_HIGH) | (v & 0xffff));
            }
        }
        18 => {
            v = v.wrapping_add(addend);
            if !pending {
                // Stock stores zero, then the sum, to the doubleword's first word.
                set_field_word(AT_DOUBLE, 0);
                set_field_word(AT_DOUBLE, v);
            }
        }
        24 => {
            v = v.wrapping_sub(addend);
            if !pending {
                set_field_word(AT_DOUBLE, 0);
                set_field_word(AT_DOUBLE, v);
            }
        }
        28 | 29 => {
            v = v.wrapping_add(addend);
            if !pending {
                let sum = v.wrapping_add(HIGH_ADJUST);
                let carry = u32::from(sum < HIGH_ADJUST);
                let (high, shift) = if ty == 28 { (carry, 0x20) } else { (carry.wrapping_add(HALF_ROUND), 0x30) };
                let shifted = crate::libgcc_helpers::divide_64((i64::from(high) << 32) | i64::from(sum), shift);
                set_field_word(AT_WORD, (field_word(AT_WORD) & HALF_HIGH) | (shifted as u32 & 0xffff));
            }
        }
        _ => status = 1,
    }
    *ADDEND.get() = v;
    status
}

/// Apply the relocation section `rel_index` to the section it names, loaded at `base`: `entries`
/// are its relocations and `symbols` the symbol table it uses. Returns 0 or an error code.
#[inline(never)]
fn relocate_section(secs: u32, rel_index: u32, entries: u32, symbols: u32, base: u32) -> u32 {
    let sec = secs + rel_index * SH_SIZE;
    let target_size = r32(secs + r32(sec + SH_INFO) * SH_SIZE + SH_BYTES);
    *SECTIONS.get() = secs;
    let count = divide(r32(sec + SH_BYTES), r32(sec + SH_ENTSIZE));
    *SYMBOLS.get() = symbols;
    *ADDEND.get() = 0;
    let symtab = secs + r32(sec + SH_LINK) * SH_SIZE;
    let symbol_count = divide(r32(symtab + SH_BYTES), r32(symtab + SH_ENTSIZE));
    if (count as i32) <= 0 {
        return 0;
    }
    let with_addend = r32(sec + SH_TYPE) == SHT_RELA;
    let target = base | KSEG0;
    let mut carry = 0;
    let mut i = 0u32;
    loop {
        let size = if with_addend { RELA_SIZE } else { REL_SIZE };
        let entry = entries.wrapping_add(i * size);
        let pending = ((i + 1) as i32) < (count as i32) && r32(entry + size + R_OFFSET) == r32(entry + R_OFFSET);
        let symbol = r32(entry + R_INFO) >> 8;
        if symbol >= symbol_count {
            return ENOEXEC;
        }
        let sym = symbols + symbol * SYM_SIZE;
        let section = r16(sym + SYM_SHNDX);
        if section == SHN_COMMON || section == SHN_MIPS_SCOMMON {
            return relocation_abort(ABORT_COMMON);
        }
        *ADDEND.get() = carry;
        *SYMBOL_LOCAL.get() = u32::from(r8(sym + SYM_INFO) >> 4 == 0);
        let ty = r8(entry + R_INFO + 3);
        if ty >= RELOC_TYPES {
            return relocation_abort(ABORT_UNSUPPORTED);
        }
        let row = RELOC_TABLE[ty as usize];
        let offset = r32(entry + R_OFFSET);
        read_field(u32::from(row[0]), target, offset);
        let choice = u32::from(row[5]);
        let adjusted = if with_addend {
            addend_from_rela(choice, entry)
        } else {
            addend_from_field(choice, i as i32, count as i32, target, entries)
        };
        if let Err(code) = adjusted {
            return code;
        }
        let value = match symbol_value(symbol, u32::from(row[4])) {
            Ok(v) => v,
            Err(code) => return code,
        };
        if offset >= target_size {
            return ENOEXEC;
        }
        *RELOC_ADDRESS.get() = offset.wrapping_add(base);
        let status = apply_relocation(value, ty, pending);
        if pending && status == 0 {
            carry = *ADDEND.get();
        } else {
            carry = 0;
            match status {
                0 => {
                    if let Err(code) = write_field(u32::from(row[0]), target, offset) {
                        return code;
                    }
                }
                1 | 2 | 4 => return ENOEXEC,
                _ => {}
            }
        }
        i += 1;
        if i == count {
            return 0;
        }
    }
}

/// Load the ELF32 file `fd` names (its first five bytes are in `hdr` already) and put the address
/// it starts at in `*entry_out`. 0, or an ARCS error code.
#[inline(never)]
pub fn load_elf32(path: u32, fd: u32, entry_out: u32, hdr: u32) -> u32 {
    let mut fd = fd;
    if debug() {
        printf(MSG_DEBUGGING, &[]);
    }
    if debug() {
        printf(MSG_LOADING_32, &[]);
    }
    let mut got = 0;
    let rc = read(fd, hdr + EH_IDENT_READ, EH_REST, &mut got);
    if rc != 0 || got != EH_REST {
        report(path, MSG_HEADER_READ, rc, got);
        close(fd);
        return rc;
    }
    *FILE_POSITION.get() = EH_SIZE;
    if debug() {
        printf(MSG_HEADER_AT, &[hdr]);
    }
    let mut phdrs = 0;
    let phdr_bytes = r16(hdr + EH_PHENTSIZE) * r16(hdr + EH_PHNUM);
    if phdr_bytes != 0 {
        if debug() {
            printf(MSG_ABOUT_PHDRS, &[]);
        }
        phdrs = malloc_aligned_dma(phdr_bytes);
        if phdrs == 0 {
            close(fd);
            return ENOMEM;
        }
        if debug() {
            printf(MSG_PHDRS_AT, &[r32(hdr + EH_PHOFF)]);
        }
        let rc = read_at(path, &mut fd, phdr_bytes, r32(hdr + EH_PHOFF), phdrs);
        if rc != 0 {
            free_dma(phdrs);
            close(fd);
            return rc;
        }
        if debug() {
            printf(MSG_PHENTSIZE, &[r16(hdr + EH_PHENTSIZE)]);
        }
        if debug() {
            printf(MSG_PHNUM, &[r16(hdr + EH_PHNUM)]);
        }
        if debug() {
            let mut i = 0;
            while r16(hdr + EH_PHNUM) != 0 {
                let ph = phdrs + i * PH_SIZE;
                printf(
                    MSG_PHDR,
                    &[
                        i,
                        r32(ph + PH_TYPE),
                        r32(ph + PH_OFFSET),
                        r32(ph + PH_VADDR),
                        r32(ph + PH_FILESZ),
                        r32(ph + PH_MEMSZ),
                        r32(ph + PH_FLAGS),
                        r32(ph + PH_ALIGN),
                    ],
                );
                i += 1;
                if i >= r16(hdr + EH_PHNUM) {
                    break;
                }
            }
        }
    }
    match r16(hdr + EH_TYPE) {
        ET_EXEC => load_segments(path, fd, entry_out, hdr, phdrs),
        ET_REL => {
            if phdrs != 0 {
                free_dma(phdrs);
            }
            load_relocatable(path, fd, entry_out, hdr)
        }
        _ => {
            close(fd);
            ENOEXEC
        }
    }
}

/// The name the boot loader's call site uses.
pub use load_elf32 as loader_elf32_fn_02d308;

/// Host tests: forget what earlier loads left.
#[cfg(test)]
pub fn reset_for_test() {
    for g in [
        &FILE_POSITION, &ENTRY_FOUND, &ENTRY_VALUE, &ENTRY_SECTION, &EXEC_SEEN, &EXEC_BASE_HIGH, &EXEC_BASE_LOW, &LOAD_TABLE,
        &SECTIONS, &SYMBOLS, &ADDEND, &SYMBOL_LOCAL, &RELOC_ADDRESS,
    ] {
        *g.get() = 0;
    }
    *FIELD.get() = [0; 16];
}
