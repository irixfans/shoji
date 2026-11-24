//! The 64-bit ELF loader: reads the rest of the header the ARCS loader began, loads an executable's
//! segments or lays out and relocates an object. 64-bit values are pairs of words, high first.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::config_tree_core::ext::{
    free_dma, malloc_aligned_dma, memmove, memset_zero, r16, r32, r8, static_addr, strcmp, w32, w8,
};
use crate::libgcc_helpers::{remainder_64_signed, shift_right_64};
use crate::loader_elf64_regs::*;
use crate::rt::Global;

// 0x81051b70 .. 0x81051c78: file reads.
const MSG_READING: &[u8] = b"loading ELF structure at offset 0x%x into memory at 0x%x\n\0";
const MSG_GOT_IOB: &[u8] = b"got iob\n\0";
const MSG_SEEK_BACK: &[u8] = b"need to seek backward to offset %d (currently at %d).\n  Closing and reopening file\n\0";
const MSG_REOPEN: &[u8] = b"Error reopening file in reverse seek.\0";
const MSG_SEEK: &[u8] = b"Error seeking to %d.\0";
const MSG_READ: &[u8] = b"Problem reading ELF structure at offset %d.\0";
const MSG_SHORT: &[u8] = b"Problem reading ELF structure. %d read of %d.\0";
// 0x81051ca8 .. 0x81051d94: executables.
const MSG_NO_FIT: &[u8] = b"Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.\0";
const MSG_RANGE: &[u8] = b"Range check failure: Section start 0x%x, size 0x%x.\nSection would overwrite an already loaded program.\0";
const MSG_FILE_SIZE: &[u8] = b"%lld\0";
const MSG_BSS_SIZE: &[u8] = b"+%d\0";
const MSG_SEGMENT: &[u8] = b"loaded segment %d at %llx, length %llx\n\0";
const MSG_ENTRY: &[u8] = b" entry: 0x%llx\n\0";
const KERNNAME: &[u8] = b"kernname\0";
const MSG_LIST_INIT: &[u8] = b"list init %x %x %x\n\0";
// 0x81051db4 .. 0x81051dc4: the entry symbols, tried in this order.
const START_NAMES: [&[u8]; 3] = [b"__start\0", b"startsc\0", b"start\0"];
// 0x81051dcc .. 0x8105201c: relocatable objects.
// 0x81051ed4: a second copy of the text.
const MSG_NO_FIT_REL: &[u8] = b"Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.\0";
// 0x81051e78: a second copy of the text.
const MSG_TABLE_SIZE: &[u8] = b"%lld\0";
const MSG_REL: &[u8] = b"loading Elf64 relocatable\n\0";
const MSG_SEGMENTS_IN_REL: &[u8] = b"Elf Program header shows some segments in a relocatable file.\0";
const MSG_NO_MEMORY: &[u8] = b"Ran out of memory.\0";
const MSG_ABOUT_TO_READ: &[u8] = b"about to read 0x%x bytes from ELF header at offset 0x%x\n\0";
const MSG_ADDING: &[u8] = b"adding up image size\n\0";
const MSG_IMAGE_SIZE: &[u8] = b"imagesize = 0x%x\n\0";
const MSG_NO_DESCRIPTORS: &[u8] = b"No free memory descriptors available.\0";
const MSG_ALIGNMENT: &[u8] = b"alignment is 0x%x \0";
const MSG_ROUND_FROM: &[u8] = b"rounding addr up from 0x%llx \0";
const MSG_ROUND_TO: &[u8] = b"to 0x%llx \0";
const MSG_ADD_PLUS: &[u8] = b"+%lld\0";
const MSG_LOAD_FAILED: &[u8] = b"Load failed from offset %d.\0";
const MSG_RAW: &[u8] = b"ks[%d].ks_raw == 0x%llx\n\0";
const MSG_STRTAB: &[u8] = b"String table load failed.\0";
const MSG_SYMTAB: &[u8] = b"Symbol table load failed.\0";
const MSG_RELOC: &[u8] = b"Relocation failed.\0";
const MSG_ERR: &[u8] = b"err is 0x%x\n\0";
// 0x81052030 .. 0x81052100: the header.
const MSG_DEBUG_ON: &[u8] = b"debugging on!\n\0";
const MSG_64BIT: &[u8] = b"loading 64 bit ELF\n\0";
const MSG_HDR_ERR: &[u8] = b"Problem reading ELF header, err %d cnt %d.\0";
const MSG_ELFHDR: &[u8] = b"elfhdr is 0x%x\n\0";
const MSG_PGM_HDRS: &[u8] = b"about to load program headers\n\0";
const MSG_PGM_OFFSET: &[u8] = b"load pgm headers at file offset %x\n\0";
const MSG_ENTRY_SIZE: &[u8] = b"header entry size %d\n\0";
const MSG_ENTRIES: &[u8] = b"%d entries in file\n\0";
const MSG_PHDR: &[u8] =
    b"%d: type %x, offset %llx, vaddr %llx, file size %llx, mem size %llx, flags %x, align %llx\n\0";
// 0x81052264
const MSG_TABLE: &[u8] = b"val_rel_size table inconsistent with number of relocation entries\0";

/// What the loader keeps between calls. The stock code stores a 64-bit global as two words to the
/// same address, so the second word of `accum`, `first_exec` and `location` is mostly stale.
struct State {
    /// Where the file position stands after the last read (0x81071820).
    position: u32,
    start_found: u32,
    start_value: u32,
    start_section: u32,
    first_exec_seen: u32,
    first_exec: [u32; 2],
    /// Operand bytes of the relocation being applied: a word, a halfword at +4, a doubleword at +8.
    work: [u8; 16],
    /// The section header table the symbol routine reads.
    shdrs: u32,
    /// The load records, 16 bytes a section (0x81071860).
    sections: u32,
    accum: [u32; 2],
    symtab: u32,
    binding_local: u32,
    location: [u32; 2],
}

impl State {
    const fn new() -> Self {
        State {
            position: 0,
            start_found: 0,
            start_value: 0,
            start_section: 0,
            first_exec_seen: 0,
            first_exec: [0; 2],
            work: [0; 16],
            shdrs: 0,
            sections: 0,
            accum: [0; 2],
            symtab: 0,
            binding_local: 0,
            location: [0; 2],
        }
    }
}

static STATE: Global<State> = Global::new(State::new());

type Fail<T> = Result<T, u32>;

#[cfg(target_arch = "mips")]
mod sys {
    pub fn debug() -> bool {
        *crate::env_core::ENV_DEBUG.get() != 0
    }
    pub fn verbose_word() -> u32 {
        *crate::env_core::ENV_VERBOSE.get()
    }
    pub fn set_verbose_word(v: u32) {
        *crate::env_core::ENV_VERBOSE.get() = v;
    }
    pub fn fd_entry(fd: u32) -> u32 {
        crate::arcs_io::get_file_entry(fd)
    }
    /// The filesystem driver entry of the network boot filesystem.
    pub fn network_driver() -> u32 {
        crate::net_boot::net_boot_fn_029cd8 as *const () as usize as u32
    }
    pub fn open(name: u32, fd: &mut u32) -> u32 {
        crate::arcs_io::open(name, 0, fd as *mut u32 as usize as u32)
    }
    pub fn close(fd: u32) {
        crate::arcs_io::Close(fd);
    }
    pub fn read(fd: u32, buf: u32, count: u32, actual: &mut u32) -> u32 {
        crate::arcs_io::read(fd, buf, count, actual as *mut u32 as usize as u32)
    }
    pub fn seek(fd: u32, pos: &mut [u32; 2]) -> u32 {
        crate::arcs_io::seek(fd, pos.as_mut_ptr() as usize as u32, 0)
    }
    /// `a` starts at the register after the format and holds the pad words that put 64-bit values
    /// on even registers.
    pub fn printf(fmt: &'static [u8], a: &[u32]) {
        let mut w = [0u32; 15];
        w[..a.len()].copy_from_slice(a);
        unsafe {
            crate::libc_stdio::printf_console(
                fmt.as_ptr(), w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], w[9], w[10], w[11], w[12], w[13],
                w[14],
            )
        };
    }
    pub fn report(name: u32, fmt: &'static [u8], a: u32, b: u32) {
        crate::arcs_loader::arcs_loader_fn_015e2c(name, fmt.as_ptr() as usize as u32, a, b, 0);
    }
    pub fn putchar(c: u32) {
        crate::libc_stdio::putchar_console(c);
    }
    pub fn largest_free_descriptor() -> u32 {
        crate::hinv::hinv_fn_03f830(0, 0, 0, 0)
    }
    pub fn free_descriptor_at(addr: u32, size: u32) -> u32 {
        crate::hinv::hinv_fn_03f8b4(addr, size, 0, 0)
    }
    pub fn range_status(addr: u32, size: u32) -> u32 {
        crate::monitor_commands::monitor_command_helper_39980(addr, size, 0, 0)
    }
    pub fn register_image(start: u32, end: u32) -> u32 {
        crate::arcs_loader::arcs_loader_fn_014de0(start, end)
    }
    pub fn set_kernname(name_text: &'static [u8], value: u32) {
        crate::env_core::setenv_normal(name_text.as_ptr(), value as usize as *const u8);
    }
    pub fn flush_caches() {
        crate::cpu::flush_all();
    }
}

#[cfg(test)]
#[path = "loader_elf64_sim_tests.rs"]
mod sys;

fn state() -> &'static mut State {
    STATE.get()
}

fn sext(v: u32) -> u32 {
    ((v as i32) >> 31) as u32
}

fn pair(hi: u32, lo: u32) -> u64 {
    (u64::from(hi) << 32) | u64::from(lo)
}

fn split(v: u64) -> [u32; 2] {
    [(v >> 32) as u32, v as u32]
}

fn debug() -> bool {
    sys::debug()
}

fn verbose() -> bool {
    sys::verbose_word() != 0
}

/// Address of the 64-bit field at `a`, read as high word, low word.
fn r64(a: u32) -> u64 {
    pair(r32(a), r32(a + 4))
}

/// The stock helper stores a bare "fail" through a jump buffer; here it is the error.
fn fail<T>(code: u32) -> Fail<T> {
    Err(code)
}

// 0x81032e00: read `size` bytes at file offset `offset` into `dest`. The cache of the position the
// last read ended at spares a seek; a network file cannot seek back, so it is closed and reopened.
fn read_file_range(name: u32, fd: &mut u32, size: u32, offset: u32, dest: u32) -> u32 {
    let mut pos = [0u32, state().position];
    if debug() {
        sys::printf(MSG_READING, &[offset, dest]);
    }
    let entry = sys::fd_entry(*fd);
    if entry == 0 {
        return EBADF;
    }
    if debug() {
        sys::printf(MSG_GOT_IOB, &[]);
    }
    if r32(entry + crate::arcs_io::E_FS_DRIVER) == sys::network_driver() && offset < pos[1] {
        let saved = sys::verbose_word();
        if debug() {
            sys::printf(MSG_SEEK_BACK, &[offset, pos[1]]);
        }
        sys::close(*fd);
        sys::set_verbose_word(0);
        let rc = sys::open(name, fd);
        pos[1] = 0;
        sys::set_verbose_word(saved);
        state().position = 0;
        pos[0] = 0;
        if rc != 0 {
            sys::report(name, MSG_REOPEN, 0, 0);
            return rc;
        }
    }
    if offset != pos[1] {
        pos = [0, offset];
        let rc = sys::seek(*fd, &mut pos);
        if rc != 0 {
            sys::report(name, MSG_SEEK, offset, 0);
            return rc;
        }
    }
    let mut actual = 0;
    let rc = sys::read(*fd, dest, size, &mut actual);
    if rc != 0 {
        sys::report(name, MSG_READ, offset, 0);
        return rc;
    }
    if size != actual {
        sys::report(name, MSG_SHORT, actual, size);
        return EIO;
    }
    state().position = offset.wrapping_add(size);
    OK
}

// 0x81033018: allocate a buffer for `size` bytes, hand its address back and read into it.
fn read_file_range_alloc(name: u32, fd: &mut u32, size: u32, offset: u32, out: &mut u32) -> u32 {
    *out = malloc_aligned_dma(size);
    if *out == 0 {
        return ENOMEM;
    }
    read_file_range(name, fd, size, offset, *out)
}

/// Move a 64-bit address into a window: 0x80000000 | the low 29 bits, or the uncached window when
/// the high word has the uncached bits.
fn window(hi: u32, lo: u32) -> u32 {
    if hi & ENTRY_UNCACHED_BITS == ENTRY_UNCACHED_BITS { (lo & PHYS_MASK) | KSEG1 } else { (lo & PHYS_MASK) | KSEG0 }
}

// 0x81033078: load an executable's PT_LOAD segments at their addresses, move the entry address
// into the cached window and register the loaded range. Frees the program headers.
fn load_executable(name: u32, fd: u32, entry_out: u32, ehdr: u32, phdrs: u32) -> u32 {
    let mut fd = fd;
    let mut lowest = u32::MAX;
    let mut highest = 0u32;
    let mut printed = 0u32;
    let phnum = r16(ehdr + EH_PHNUM);
    let mut ph = phdrs;
    let mut i = 0u32;
    while i < phnum {
        if r32(ph + PH_TYPE) == PT_LOAD {
            let cached = (r32(ph + PH_VADDR + 4) & PHYS_MASK) | KSEG0;
            let phys = cached & PHYS_MASK;
            w32(ph + PH_VADDR, sext(cached));
            w32(ph + PH_VADDR + 4, cached);
            if sys::free_descriptor_at(phys, r32(ph + PH_MEMSZ + 4)) == 0 {
                sys::report(name, MSG_NO_FIT, phys, STALE);
                sys::close(fd);
                free_dma(phdrs);
                return ENOMEM;
            }
            if sys::range_status(r32(ph + PH_VADDR + 4), r32(ph + PH_MEMSZ + 4)) != 0 {
                sys::report(name, MSG_RANGE, r32(ph + PH_VADDR + 4), STALE);
                free_dma(phdrs);
                sys::close(fd);
                return ENOMEM;
            }
            if verbose() && (r32(ph + PH_FILESZ) != 0 || r32(ph + PH_FILESZ + 4) != 0) {
                if printed != 0 {
                    sys::putchar(u32::from(b'+'));
                }
                printed += 1;
                sys::printf(MSG_FILE_SIZE, &[0, r32(ph + PH_FILESZ), r32(ph + PH_FILESZ + 4)]);
            }
            let (off_hi, off_lo) = (r32(ph + PH_OFFSET), r32(ph + PH_OFFSET + 4));
            let vaddr = r32(ph + PH_VADDR + 4);
            let (filesz_hi, filesz_lo) = (r32(ph + PH_FILESZ), r32(ph + PH_FILESZ + 4));
            let mut dest = vaddr;
            let (copied, offset);
            if off_hi == 0 && off_lo == 0 {
                // The segment starts at the file's start: the header and, when they follow it, the
                // program headers are copied from memory, not read again.
                let mut n = if filesz_hi != 0 || filesz_lo > FIRST_COPY_LIMIT { FIRST_COPY_LIMIT } else { filesz_lo };
                memmove(ehdr, vaddr, n);
                dest = vaddr.wrapping_add(n);
                let mut done = dest.wrapping_sub(vaddr);
                if sext(done) == r32(ehdr + EH_PHOFF) && done == r32(ehdr + EH_PHOFF + 4) {
                    let table = r16(ehdr + EH_PHENTSIZE).wrapping_mul(r16(ehdr + EH_PHNUM));
                    let total = n.wrapping_add(table);
                    let fits = pair(sext(total), total) <= pair(filesz_hi, filesz_lo);
                    let more = if fits { table } else { filesz_lo.wrapping_sub(n) };
                    n = more;
                    memmove(phdrs, dest, n);
                    dest = dest.wrapping_add(n);
                    done = dest.wrapping_sub(vaddr);
                }
                copied = done;
                offset = done;
            } else {
                copied = 0;
                offset = off_lo;
            }
            let rc = read_file_range(name, &mut fd, filesz_lo.wrapping_sub(copied), offset, dest);
            if rc != 0 {
                free_dma(phdrs);
                sys::close(fd);
                return rc;
            }
            let memsz = (r32(ph + PH_MEMSZ), r32(ph + PH_MEMSZ + 4));
            let bss = memsz.1.wrapping_sub(filesz_lo);
            if (bss as i32) > 0 {
                if verbose() {
                    sys::printf(MSG_BSS_SIZE, &[bss]);
                }
                memset_zero(filesz_lo.wrapping_add(r32(ph + PH_VADDR + 4)), bss);
            }
            if phys < lowest {
                lowest = phys;
            }
            let end = pair(memsz.0, memsz.1).wrapping_add(u64::from(phys));
            if (end >> 32) != 0 || highest < end as u32 {
                highest = (end as u32).wrapping_sub(1);
            }
            if debug() {
                let v = (r32(ph + PH_VADDR), r32(ph + PH_VADDR + 4));
                sys::printf(MSG_SEGMENT, &[i, v.0, v.1, memsz.0, memsz.1]);
            }
        }
        i += 1;
        ph = ph.wrapping_add(PHDR_SIZE);
    }
    let entry = window(r32(ehdr + EH_ENTRY), r32(ehdr + EH_ENTRY + 4));
    w32(ehdr + EH_ENTRY, sext(entry));
    w32(ehdr + EH_ENTRY + 4, entry);
    if verbose() {
        sys::printf(MSG_ENTRY, &[0, r32(ehdr + EH_ENTRY), r32(ehdr + EH_ENTRY + 4)]);
    }
    w32(entry_out, r32(ehdr + EH_ENTRY + 4));
    free_dma(phdrs);
    sys::close(fd);
    sys::set_kernname(KERNNAME, name);
    sys::flush_caches();
    if debug() {
        sys::printf(MSG_LIST_INIT, &[lowest, highest, highest.wrapping_sub(lowest)]);
    }
    sys::register_image(lowest, highest)
}

// 0x810335e0: the first symbol of the relocation section's symbol table named like an entry
// symbol, once per load: its value and section.
fn find_start_symbol(shdrs: u32, index: u32, symtab: u32, strtab: u32) {
    if state().start_found != 0 {
        return;
    }
    let table = shdrs + r32(shdrs + index * SHDR_SIZE + SH_LINK) * SHDR_SIZE;
    let count = remainder_64_signed(r64(table + SH_SIZE), r64(table + SH_ENTSIZE)) as u32;
    let mut sym = symtab;
    let mut n = 0u32;
    if (count as i32) <= 0 {
        return;
    }
    loop {
        if state().start_found == 0 {
            for name in START_NAMES {
                let text = r32(sym + SYM_NAME).wrapping_add(strtab);
                if strcmp(text, static_addr(name)) == 0 {
                    state().start_value = r32(sym + SYM_VALUE + 4);
                    state().start_found = 1;
                    state().start_section = r16(sym + SYM_SHNDX);
                    break;
                }
            }
        }
        n += 1;
        sym = sym.wrapping_add(SYM_SIZE);
        if (n as i32) >= (count as i32) || state().start_found != 0 {
            return;
        }
    }
}

/// Whether the section is loaded into memory by the section pass: allocated, and bits or bss.
fn is_loaded(section: u32) -> bool {
    r32(section + SH_FLAGS + 4) & SHF_ALLOC != 0 && matches!(r32(section + SH_TYPE), SHT_PROGBITS | SHT_NOBITS)
}

// 0x81033728: load a relocatable object: lay the allocated sections out at the top of the largest
// free range, read them, apply every relocation section and register the range.
fn load_relocatable(name: u32, fd: u32, entry_out: u32, ehdr: u32) -> u32 {
    let mut fd = fd;
    let mut err = 0u32;
    let mut shdrs = 0u32;
    let mut reloc_buf = 0u32;
    let mut symtab_buf = 0u32;
    let mut strtab_buf = 0u32;
    let mut reloc_marker: i32 = -1;
    let mut symtab_idx: i32 = -1;
    let mut strtab_idx: i32 = -1;
    let mut image_size = 0u32;
    let mut base = 0u32;
    state().start_found = 0;
    state().first_exec_seen = 0;
    'work: {
        if debug() {
            sys::printf(MSG_REL, &[]);
        }
        if r16(ehdr + EH_PHNUM) != 0 {
            sys::report(name, MSG_SEGMENTS_IN_REL, 0, 0);
            err = EBADF;
            break 'work;
        }
        let shnum = r16(ehdr + EH_SHNUM);
        state().sections = malloc_aligned_dma(shnum << 4);
        if state().sections == 0 {
            sys::report(name, MSG_NO_MEMORY, 0, 0);
            err = ENOMEM;
            break 'work;
        }
        memset_zero(state().sections, shnum << 4);
        let table_size = r16(ehdr + EH_SHENTSIZE).wrapping_mul(shnum);
        if debug() {
            sys::printf(MSG_ABOUT_TO_READ, &[table_size, r32(ehdr + EH_SHOFF)]);
        }
        if verbose() {
            sys::printf(MSG_TABLE_SIZE, &[table_size, STALE, STALE]);
        }
        let rc = read_file_range_alloc(name, &mut fd, table_size, r32(ehdr + EH_SHOFF + 4), &mut shdrs);
        if rc != 0 {
            if shdrs != 0 {
                free_dma(shdrs);
            }
            sys::close(fd);
            return rc;
        }
        if debug() {
            sys::printf(MSG_ADDING, &[]);
        }
        for i in 0..shnum {
            let sec = shdrs + i * SHDR_SIZE;
            if is_loaded(sec) {
                image_size = image_size.wrapping_add(r32(sec + SH_SIZE + 4)).wrapping_add(r32(sec + SH_ALIGN + 4)).wrapping_sub(1);
                if debug() {
                    sys::printf(MSG_IMAGE_SIZE, &[image_size]);
                }
            }
        }
        let desc = sys::largest_free_descriptor();
        if desc == 0 {
            sys::report(name, MSG_NO_DESCRIPTORS, 0, 0);
            err = ENOMEM;
            break 'work;
        }
        base = (r32(desc + MD_BASE_PAGE).wrapping_add(r32(desc + MD_PAGE_COUNT)) << PAGE_SHIFT).wrapping_sub(image_size);
        if sys::free_descriptor_at(base, image_size) == 0 {
            sys::report(name, MSG_NO_FIT_REL, base, image_size);
            err = ENOMEM;
            break 'work;
        }
        let mut cur = pair(IMAGE_BASE_HIGH, base);
        for i in 0..shnum {
            let sec = shdrs + i * SHDR_SIZE;
            if !is_loaded(sec) {
                continue;
            }
            let ks = state().sections + i * KS_SIZE;
            if debug() {
                sys::printf(MSG_ALIGNMENT, &[STALE, r32(sec + SH_ALIGN), r32(sec + SH_ALIGN + 4)]);
                sys::printf(MSG_ROUND_FROM, &[0, (cur >> 32) as u32, cur as u32]);
            }
            let mask = r64(sec + SH_ALIGN).wrapping_sub(1);
            cur = cur.wrapping_add(mask) & !mask;
            let [cur_hi, cur_lo] = split(cur);
            if debug() {
                sys::printf(MSG_ROUND_TO, &[0, cur_hi, cur_lo]);
            }
            if state().first_exec_seen == 0 && r32(sec + SH_FLAGS + 4) & SHF_EXECINSTR == SHF_EXECINSTR {
                state().first_exec_seen = 1;
                // Both halves go to the first word.
                state().first_exec[0] = cur_hi;
                state().first_exec[0] = cur_lo;
            }
            if r32(sec + SH_TYPE) == SHT_NOBITS {
                memset_zero(cur_lo | KSEG0, r32(sec + SH_SIZE + 4));
            } else {
                if verbose() && (r32(sec + SH_SIZE) != 0 || r32(sec + SH_SIZE + 4) != 0) {
                    sys::printf(MSG_ADD_PLUS, &[0, r32(sec + SH_SIZE), r32(sec + SH_SIZE + 4)]);
                }
                let rc = read_file_range(name, &mut fd, r32(sec + SH_SIZE + 4), r32(sec + SH_OFFSET + 4), cur_lo | KSEG0);
                if rc != 0 {
                    err = rc;
                    sys::report(name, MSG_LOAD_FAILED, r32(sec + SH_OFFSET), r32(sec + SH_OFFSET + 4));
                    break 'work;
                }
            }
            w32(ks + KS_RAW, cur_hi);
            w32(ks + KS_RAW + 4, cur_lo);
            if debug() {
                sys::printf(MSG_RAW, &[i, r32(ks + KS_RAW), r32(ks + KS_RAW + 4)]);
            }
            cur = cur.wrapping_add(r64(sec + SH_SIZE));
        }
        for i in 0..shnum {
            let sec = shdrs + i * SHDR_SIZE;
            let kind = r32(sec + SH_TYPE);
            if kind != SHT_RELA && kind != SHT_REL {
                continue;
            }
            if !is_loaded(shdrs + r32(sec + SH_INFO) * SHDR_SIZE) {
                continue;
            }
            reloc_marker = i as i32;
            if is_loaded(sec) {
                reloc_buf = (r32(state().sections + i * KS_SIZE + KS_RAW + 4)) | KSEG0;
            } else {
                let rc = read_file_range_alloc(name, &mut fd, r32(sec + SH_SIZE + 4), r32(sec + SH_OFFSET + 4), &mut reloc_buf);
                if rc != 0 {
                    err = rc;
                    sys::report(name, MSG_LOAD_FAILED, r32(sec + SH_OFFSET), r32(sec + SH_OFFSET + 4));
                    break 'work;
                }
            }
            // The string table, then the symbol table, are kept while the next relocation
            // section names the same one.
            let wanted = r32(shdrs + r32(sec + SH_LINK) * SHDR_SIZE + SH_LINK) as i32;
            if strtab_idx != wanted {
                if strtab_idx >= 0 && !is_loaded(shdrs + (strtab_idx as u32) * SHDR_SIZE) {
                    free_dma(strtab_buf);
                    strtab_buf = 0;
                    let old = state().sections + (strtab_idx as u32) * KS_SIZE + KS_RAW;
                    w32(old, 0);
                    w32(old + 4, 0);
                }
                strtab_idx = wanted;
                let table = shdrs + (strtab_idx as u32) * SHDR_SIZE;
                if is_loaded(table) {
                    strtab_buf = r32(state().sections + (strtab_idx as u32) * KS_SIZE + KS_RAW + 4) | KSEG0;
                } else {
                    let rc = read_file_range_alloc(name, &mut fd, r32(table + SH_SIZE + 4), r32(table + SH_OFFSET + 4), &mut strtab_buf);
                    if rc != 0 {
                        err = rc;
                        sys::report(name, MSG_STRTAB, 0, 0);
                        break 'work;
                    }
                }
            }
            let wanted = r32(sec + SH_LINK) as i32;
            if symtab_idx != wanted {
                if symtab_idx >= 0 && !is_loaded(shdrs + (symtab_idx as u32) * SHDR_SIZE) {
                    free_dma(symtab_buf);
                    symtab_buf = 0;
                    let old = state().sections + (symtab_idx as u32) * KS_SIZE + KS_RAW;
                    w32(old, 0);
                    w32(old + 4, 0);
                }
                symtab_idx = wanted;
                let table = shdrs + (symtab_idx as u32) * SHDR_SIZE;
                if is_loaded(table) {
                    symtab_buf = r32(state().sections + (symtab_idx as u32) * KS_SIZE + KS_RAW + 4) | KSEG0;
                } else {
                    let rc = read_file_range_alloc(name, &mut fd, r32(table + SH_SIZE + 4), r32(table + SH_OFFSET + 4), &mut symtab_buf);
                    if rc != 0 {
                        err = rc;
                        sys::report(name, MSG_SYMTAB, 0, 0);
                        break 'work;
                    }
                }
            }
            find_start_symbol(shdrs, i, symtab_buf, strtab_buf);
            let target = state().sections + r32(sec + SH_INFO) * KS_SIZE + KS_RAW;
            let rc = apply_relocs(shdrs, i, reloc_buf, strtab_buf, symtab_buf, r32(target), r32(target + 4));
            if rc != 0 {
                err = rc;
                sys::report(name, MSG_RELOC, 0, 0);
                break 'work;
            }
            if !is_loaded(sec) {
                free_dma(reloc_buf);
                let own = state().sections + i * KS_SIZE + KS_RAW;
                w32(own, 0);
                w32(own + 4, 0);
            }
            reloc_marker = -1;
            reloc_buf = 0;
        }
    }
    if debug() {
        sys::printf(MSG_ERR, &[err]);
    }
    if shdrs != 0 {
        free_dma(shdrs);
    }
    if state().sections != 0 {
        free_dma(state().sections);
    }
    // The three tests below index the section table with the symbol table's number each time.
    let keep = |index: i32| {
        let sec = shdrs.wrapping_add((index as u32).wrapping_mul(SHDR_SIZE));
        r32(sec + SH_FLAGS + 4) & SHF_ALLOC != 0 && matches!(r32(sec + SH_TYPE), SHT_PROGBITS | SHT_NOBITS) && err == 0
    };
    if reloc_marker >= 0 && !keep(symtab_idx) {
        free_dma(reloc_buf);
    }
    if symtab_idx >= 0 && !keep(symtab_idx) {
        free_dma(symtab_buf);
    }
    if strtab_idx >= 0 && !keep(strtab_idx) {
        free_dma(strtab_buf);
    }
    sys::close(fd);
    sys::flush_caches();
    if err != 0 {
        return err;
    }
    let (mut hi, mut lo) = (r32(ehdr + EH_ENTRY), r32(ehdr + EH_ENTRY + 4));
    let first = state().first_exec;
    if hi != 0 || lo != 0 {
        let sum = lo.wrapping_add(first[1]);
        hi = u32::from(sum < first[1]).wrapping_add(hi).wrapping_add(first[0]);
        lo = sum;
    } else if state().start_found != 0 {
        let record = state().sections + state().start_section * KS_SIZE + KS_RAW;
        let sum = r32(record + 4).wrapping_add(state().start_value);
        hi = u32::from(sum < state().start_value).wrapping_add(r32(record));
        lo = sum;
    } else {
        hi = first[0];
        lo = first[1];
    }
    let entry = window(hi, lo);
    w32(ehdr + EH_ENTRY, sext(entry));
    w32(ehdr + EH_ENTRY + 4, entry);
    let last = image_size.wrapping_add(base).wrapping_sub(1);
    if verbose() {
        sys::printf(MSG_ENTRY, &[0, r32(ehdr + EH_ENTRY), r32(ehdr + EH_ENTRY + 4)]);
    }
    w32(entry_out, r32(ehdr + EH_ENTRY + 4));
    if debug() {
        sys::printf(MSG_LIST_INIT, &[base, last, last.wrapping_sub(base)]);
    }
    sys::register_image(base, last)
}

// 0x810343c4: the entry. The caller has read the first five bytes of the header; this reads the
// rest, then the program headers, and goes to the executable or relocatable loader by e_type.
pub fn load_elf64(name: u32, fd: u32, entry_out: u32, ehdr: u32) -> u32 {
    let mut fd = fd;
    if debug() {
        sys::printf(MSG_DEBUG_ON, &[]);
        sys::printf(MSG_64BIT, &[]);
    }
    let mut actual = 0;
    let rc = sys::read(fd, ehdr + EHDR_READ_AFTER_IDENT, EHDR_SIZE - EHDR_READ_AFTER_IDENT, &mut actual);
    if rc != 0 || actual != EHDR_SIZE - EHDR_READ_AFTER_IDENT {
        sys::report(name, MSG_HDR_ERR, rc, actual);
        sys::close(fd);
        return rc;
    }
    state().position = EHDR_SIZE;
    if debug() {
        sys::printf(MSG_ELFHDR, &[ehdr]);
    }
    let table = r16(ehdr + EH_PHENTSIZE).wrapping_mul(r16(ehdr + EH_PHNUM));
    let mut phdrs = 0u32;
    if table != 0 {
        if debug() {
            sys::printf(MSG_PGM_HDRS, &[]);
        }
        phdrs = malloc_aligned_dma(table);
        if phdrs == 0 {
            sys::close(fd);
            return ENOMEM;
        }
        if debug() {
            sys::printf(MSG_PGM_OFFSET, &[STALE, r32(ehdr + EH_PHOFF), r32(ehdr + EH_PHOFF + 4)]);
        }
        let rc = read_file_range(name, &mut fd, table, r32(ehdr + EH_PHOFF + 4), phdrs);
        if rc != 0 {
            free_dma(phdrs);
            sys::close(fd);
            return rc;
        }
        if debug() {
            sys::printf(MSG_ENTRY_SIZE, &[r16(ehdr + EH_PHENTSIZE)]);
            sys::printf(MSG_ENTRIES, &[r16(ehdr + EH_PHNUM)]);
            let mut i = 0;
            if r16(ehdr + EH_PHNUM) != 0 {
                loop {
                    let p = phdrs + i * PHDR_SIZE;
                    sys::printf(
                        MSG_PHDR,
                        &[
                            i,
                            r32(p),
                            0,
                            r32(p + PH_OFFSET),
                            r32(p + PH_OFFSET + 4),
                            r32(p + PH_VADDR),
                            r32(p + PH_VADDR + 4),
                            r32(p + PH_FILESZ),
                            r32(p + PH_FILESZ + 4),
                            r32(p + PH_MEMSZ),
                            r32(p + PH_MEMSZ + 4),
                            r32(p + PH_FLAGS),
                            0,
                            r32(p + PH_ALIGN),
                            r32(p + PH_ALIGN + 4),
                        ],
                    );
                    i += 1;
                    if i >= r16(ehdr + EH_PHNUM) {
                        break;
                    }
                }
            }
        }
    }
    match r16(ehdr + EH_TYPE) {
        ET_EXEC => load_executable(name, fd, entry_out, ehdr, phdrs),
        ET_REL => {
            if phdrs != 0 {
                free_dma(phdrs);
            }
            load_relocatable(name, fd, entry_out, ehdr)
        }
        _ => {
            sys::close(fd);
            BAD_IMAGE
        }
    }
}

// 0x81034818: whether the target (hi, lo) lies in another 256 MB region than the instruction
// after the jump at (site_hi, site_lo).
fn region_mismatch(hi: u32, lo: u32, site_hi: u32, site_lo: u32) -> bool {
    let next = site_lo.wrapping_add(4);
    let carry = u32::from(next < 4);
    !(site_hi.wrapping_add(carry) == hi && next & REGION_MASK == lo & REGION_MASK)
}

// 0x810346f8: the next relocation after `index` that is a LO16 of the same symbol, or 0.
fn find_lo16(index: u32, count: u32, relocs: u32) -> u32 {
    let symbol = r32(relocs + index * REL_SIZE + R_SYM);
    let mut j = index + 1;
    while (j as i32) < (count as i32) {
        let entry = relocs + j * REL_SIZE;
        if r8(entry + R_TYPE) == R_MIPS_LO16 && r32(entry + R_SYM) == symbol {
            return entry;
        }
        j += 1;
    }
    0
}

/// The operand bytes the relocation size names: 2 at +4, 4 at +0, 8 at +8.
fn work_offset(size: u32) -> Option<usize> {
    match size {
        2 => Some(4),
        4 => Some(0),
        8 => Some(8),
        _ => None,
    }
}

// 0x81034870: copy the operand being relocated into the work area.
fn fetch_operand(size: u32, base: u32, offset: u32) {
    let src = base.wrapping_add(offset);
    match work_offset(size) {
        Some(at) => {
            for k in 0..size {
                state().work[at + k as usize] = r8(src + k) as u8;
            }
        }
        None if size == 0 => {}
        // Stock then copies the bytes through an uninitialised pointer; its table never gives such a size.
        None => sys::printf(MSG_TABLE, &[]),
    }
}

// 0x81034974: write the work area back to the operand.
fn store_operand(size: u32, base: u32, offset: u32) -> Fail<()> {
    let dst = base.wrapping_add(offset);
    match work_offset(size) {
        Some(at) => {
            for k in 0..size {
                w8(dst + k, u32::from(state().work[at + k as usize]));
            }
            Ok(())
        }
        None if size == 0 => Ok(()),
        None => fail(EINVAL),
    }
}

fn work_word(at: usize) -> u32 {
    u32::from_be_bytes([state().work[at], state().work[at + 1], state().work[at + 2], state().work[at + 3]])
}

fn set_work_word(at: usize, v: u32) {
    state().work[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn work_half(at: usize) -> u32 {
    u32::from(u16::from_be_bytes([state().work[at], state().work[at + 1]]))
}

// 0x81034a70: the value of symbol `symbol` for a relocation: its section's address, plus the
// symbol's value for objects and functions; mode 6 subtracts the section address again.
fn symbol_value(symbol: u32, mode: u32) -> Fail<u64> {
    let sym = state().symtab + symbol * SYM_SIZE;
    let section = r16(sym + SYM_SHNDX);
    let record = state().sections + section * KS_SIZE + KS_RAW;
    let mut value = r64(record);
    let kind = r8(sym + SYM_INFO) & 0xf;
    if kind == STT_OBJECT || kind == STT_FUNC {
        value = value.wrapping_add(r64(sym + SYM_VALUE));
    }
    let header = state().shdrs + section * SHDR_SIZE;
    let mode = if r32(header + SH_FLAGS + 4) & SHF_UNSUPPORTED_MODE != 0 { 4 } else { mode };
    match mode.wrapping_sub(2) {
        0..=3 => return fail(EINVAL),
        4 => value = value.wrapping_sub(r64(record)),
        _ => {}
    }
    Ok(value)
}

// 0x81034ba8: a RELA entry's code adds the addend to the running value; some codes are not allowed.
fn rela_accumulate(code: u32, entry: u32) -> Fail<()> {
    match code {
        1..=4 | 6 | 8 | 11 => {
            let sum = pair(state().accum[0], state().accum[1]).wrapping_add(r64(entry + R_ADDEND));
            state().accum = split(sum);
            Ok(())
        }
        5 | 7 | 9 | 10 => fail(EINVAL),
        _ => Ok(()),
    }
}

fn add_to_accum(v: u64) {
    let sum = pair(state().accum[0], state().accum[1]).wrapping_add(v);
    state().accum = split(sum);
}

// 0x81034c30: for a REL entry the operand just fetched is the addend; the code says how to read it.
fn rel_accumulate(code: u32, index: u32, count: u32, base: u32, relocs: u32) -> Fail<()> {
    match code {
        0 => {}
        1 => add_to_accum(u64::from(work_half(4))),
        2 => add_to_accum(u64::from(work_word(0))),
        3 => add_to_accum(u64::from((work_word(0) & JUMP_FIELD) << 2)),
        4 | 5 => {
            if code == 5 && state().binding_local == 0 {
                return Ok(());
            }
            let pairing = find_lo16(index, count, relocs);
            if pairing == 0 {
                return fail(EINVAL);
            }
            let site = base.wrapping_add(r32(pairing + 4));
            let word = u32::from_be_bytes([r8(site) as u8, r8(site + 1) as u8, r8(site + 2) as u8, r8(site + 3) as u8]);
            let low = i32::from(word as u16 as i16);
            let combined = (work_word(0) << 16).wrapping_add(low as u32);
            add_to_accum(u64::from(combined));
        }
        6 => add_to_accum(i64::from(work_half(2) as u16 as i16) as u64),
        8 => add_to_accum(pair(work_word(8), work_word(12))),
        11 => add_to_accum(i64::from((work_word(0) as u16) as i16) as u64),
        7 | 9 | 10 => return fail(EINVAL),
        _ => {}
    }
    Ok(())
}

// 0x810353a8: combine the value with the accumulated addend according to the relocation type,
// leaving the new accumulator and, unless `no_store`, the result in the work area.
fn apply_reloc_op(value: u64, kind: u32, no_store: bool) -> u32 {
    let mut value = value;
    let acc_lo = state().accum[1];
    let acc = pair(state().accum[0], state().accum[1]);
    let mut status = OP_OK;
    let ext = |v: u32| i64::from(v as i32) as u64;
    match kind {
        0 | 3 => {}
        2 | 32 => {
            let sum = acc_lo.wrapping_add(value as u32);
            value = pair(sext(sum), sum);
            if !no_store {
                set_work_word(0, sum);
            }
        }
        4 => {
            value = value.wrapping_add(ext(acc_lo));
            if !no_store {
                let site = state().location;
                if region_mismatch((value >> 32) as u32, value as u32, site[0], site[1]) {
                    status = OP_REGION;
                } else {
                    let word = (shift_right_64(value, 2) as u32 & JUMP_FIELD) | (work_word(0) & !JUMP_FIELD);
                    set_work_word(0, word);
                }
            }
        }
        5 => {
            value = value.wrapping_add(ext(acc_lo));
            if !no_store {
                let high = shift_right_64(value.wrapping_add(u64::from(LOW_HALF_ROUND)), 16) as u32;
                set_work_word(0, (work_word(0) & 0xffff_0000) | (high & 0xffff));
            }
        }
        6 => {
            value = value.wrapping_add(i64::from(acc_lo as u16 as i16) as u64);
            if !no_store {
                set_work_word(0, (work_word(0) & 0xffff_0000) | (value as u32 & 0xffff));
            }
        }
        18 => {
            value = value.wrapping_add(acc);
            if !no_store {
                // Both halves go to the doubleword's first word.
                set_work_word(8, value as u32);
            }
        }
        24 => {
            value = value.wrapping_sub(acc);
            if !no_store {
                set_work_word(8, value as u32);
            }
        }
        1 => {
            value = value.wrapping_add(u64::from(work_half(4))).wrapping_add(i64::from(acc_lo as u16 as i16) as u64);
            if !no_store {
                set_work_word(0, value as u32);
                if (value as u32 as i32) < -0x8000 || (value as u32 as i32) >= 0x8000 {
                    status = OP_OVERFLOW;
                }
                state().work[4] = (value >> 8) as u8;
                state().work[5] = value as u8;
            }
        }
        28 => {
            value = value.wrapping_add(acc);
            if !no_store {
                let high = shift_right_64(value.wrapping_add(u64::from(LOW_HALF_ROUND_32)), 32) as u32;
                set_work_word(0, (work_word(0) & 0xffff_0000) | (high & 0xffff));
            }
        }
        29 => {
            value = value.wrapping_add(acc);
            if !no_store {
                let rounded = value.wrapping_add(u64::from(LOW_HALF_ROUND_32)).wrapping_add(u64::from(LOW_HALF_ROUND) << 32);
                let high = shift_right_64(rounded, 48) as u32;
                set_work_word(0, (work_word(0) & 0xffff_0000) | (high & 0xffff));
            }
        }
        _ => status = OP_UNSUPPORTED,
    }
    // The accumulator takes the new value's low word in its first slot.
    state().accum[0] = value as u32;
    status
}

// 0x81034e90: apply one relocation section to the target section whose load record gives
// (base_hi, base_lo). A REL entry reads its addend from the operand; an entry whose offset equals
// the next one's chains with it, and the chain's value carries over.
fn apply_relocs(shdrs: u32, index: u32, relocs: u32, _strtab: u32, symtab: u32, base_hi: u32, base_lo: u32) -> u32 {
    match relocate(shdrs, index, relocs, symtab, base_hi, base_lo) {
        Ok(()) => OK,
        Err(code) => code,
    }
}

fn relocate(shdrs: u32, index: u32, relocs: u32, symtab: u32, base_hi: u32, base_lo: u32) -> Fail<()> {
    let section = shdrs + index * SHDR_SIZE;
    let target = shdrs + r32(section + SH_INFO) * SHDR_SIZE;
    let target_size = r64(target + SH_SIZE);
    let count = remainder_64_signed(r64(section + SH_SIZE), r64(section + SH_ENTSIZE)) as u32;
    let linked = shdrs + r32(section + SH_LINK) * SHDR_SIZE;
    let symbols = remainder_64_signed(r64(linked + SH_SIZE), r64(linked + SH_ENTSIZE)) as u32;
    state().symtab = symtab;
    state().accum[0] = 0;
    state().shdrs = shdrs;
    let rela = r32(section + SH_TYPE) == SHT_RELA;
    let mut carry = [0u32; 2];
    if (count as i32) <= 0 {
        return Ok(());
    }
    let mut i = 0u32;
    loop {
        let size = if rela { RELA_SIZE } else { REL_SIZE };
        let entry = relocs + i * size;
        let next = i + 1;
        let same_offset = (next as i32) < (count as i32) && r64(entry + size) == r64(entry);
        let symbol = r32(entry + R_SYM);
        if (symbol as i32) < 0 || symbol >= symbols {
            return Err(BAD_IMAGE);
        }
        let sym = symtab + symbol * SYM_SIZE;
        let shndx = r16(sym + SYM_SHNDX);
        let site_base = base_lo | KSEG0;
        if shndx == SHN_COMMON || shndx == SHN_MIPS_SCOMMON {
            return fail(EIO);
        }
        state().accum[0] = carry[1];
        state().binding_local = u32::from(r8(sym + SYM_INFO) >> 4 == 0);
        let kind = r8(entry + R_TYPE);
        if kind >= RELOC_TYPES as u32 {
            return fail(EINVAL);
        }
        let row = RELOC_ROWS[kind as usize];
        let (offset_hi, offset_lo) = (r32(entry + R_OFFSET), r32(entry + R_OFFSET + 4));
        fetch_operand(u32::from(row.size), site_base, offset_lo);
        if rela {
            rela_accumulate(u32::from(row.code), entry)?;
        } else {
            rel_accumulate(u32::from(row.code), i, count, site_base, relocs)?;
        }
        let value = symbol_value(symbol, u32::from(row.mode))?;
        if pair(offset_hi, offset_lo) >= target_size {
            return Err(BAD_IMAGE);
        }
        let location = pair(offset_hi, offset_lo).wrapping_add(pair(base_hi, base_lo));
        state().location[0] = location as u32;
        let type2 = r8(entry + R_TYPE2);
        let mut status = apply_reloc_op(value, kind, type2 != 0);
        if status == 0 && type2 != 0 {
            let value = match r8(entry + R_SSYM) {
                0 => 0,
                3 => pair(offset_hi, offset_lo),
                _ => return fail(EINVAL),
            };
            let type3 = r8(entry + R_TYPE3);
            status = apply_reloc_op(value, u32::from(type2), type3 != 0);
            if status == 0 && type3 != 0 {
                status = apply_reloc_op(0, u32::from(type3), same_offset);
            }
        }
        if same_offset && status == 0 {
            carry = [state().accum[0], state().accum[1]];
        } else {
            carry = [0, 0];
            match status {
                0 => store_operand(u32::from(row.size), site_base, offset_lo)?,
                1 | 2 | 4 => return Err(BAD_IMAGE),
                _ => {}
            }
        }
        i = next;
        if i == count {
            return Ok(());
        }
    }
}

// 0x81035810: returns 1.
pub fn unlisted_return_stub_035810(_a: u32, _b: u32, _c: u32, _d: u32) -> u32 {
    1
}

/// The module map's name of the entry the ARCS loader calls.
pub fn loader_elf64_fn_0343c4(name: u32, fd: u32, entry_out: u32, ehdr: u32) -> u32 {
    load_elf64(name, fd, entry_out, ehdr)
}

#[cfg(test)]
#[path = "loader_elf64_tests.rs"]
mod tests;
