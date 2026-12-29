//! The ARCS Load, Invoke and Execute entries, the private vector variants that take the
//! largest free memory, the list of loaded programs and the reader for COFF and a.out files.
//! ELF files go to the ELF loaders; a COFF file with relocation records is relocated by
//! `loader_reloc`.
//!
//! Module-map names are kept where the map has only an address: `arcs_loader_fn_014858` is Load,
//! `arcs_loader_fn_01499c` Invoke, `warning` Execute, `arcs_loader_fn_014928`,
//! `arcs_loader_fn_014c48` and `arcs_loader_fn_014db8` private vector entries 2 to 4.

use crate::arcs_loader_regs::*;
use crate::loader_ext::*;
use crate::rt::Global;

// 0x8104c024 to 0x8104c66c
const DOT_DBG: &[u8] = b".dbg\0";
const MSG_NO_DESCRIPTORS: &[u8] = b"No free memory descriptors available.\0";
const MSG_INVOKE_ZERO: &[u8] = b"Cannot invoke addr 0.\n\0";
const MSG_NO_DESCRIPTOR_FOR: &[u8] = b"Cannot invoke 0x%x: no memory descriptor found.\n\0";
const MSG_CANNOT_EXECUTE: &[u8] = b"Cannot execute %s.\n\0";
const MSG_NO_DESCRIPTORS_NL: &[u8] = b"No free memory descriptors available.\n\0";
const MSG_LOAD_ERR: &[u8] = b"Load err %d\n\0";
const MSG_UNABLE_TO_EXECUTE: &[u8] = b"Unable to execute %s:  %s\n\0";
const MSG_NOT_EXECUTED: &[u8] = b"WARNING: file loaded but not executed: opposite endian\n\0";
const MSG_INVOKE_ERR: &[u8] = b"Invoke err %d\n\0";
const MSG_ENTER_LOADBIN: &[u8] = b"enter loadbin %s\n\0";
const MSG_WAIT_TAPE: &[u8] = b"Waiting for the tape to become available...\0";
const PROMPT_EMPTY: &[u8] = b"\0";
const PROMPT_ESCAPE: &[u8] = b"\x1b\0";
const MSG_MAGIC_READ: &[u8] = b"Problem reading file magic id, err %d cnt %d.\0";
const MSG_IS_ELF: &[u8] = b"binary is ELF\n\0";
const MSG_ELF_CLASS: &[u8] = b"unknown ELF class %d.\0";
const MSG_COFF_READ: &[u8] = b"Problem reading coff header, err %d cnt %d.\0";
const MSG_F_MAGIC: &[u8] = b"Illegal f_magic number 0x%x, expected MIPSELMAGIC or MIPSEBMAGIC.\0";
const MSG_SECTIONS_READ: &[u8] = b"Problem reading section headers, n sections=%d.\0";
const MSG_SECTION_SIZE: &[u8] = b"Incorrect section header size 0x%x, expected 0x%x.\0";
const MSG_NO_FIT: &[u8] = b"Text start 0x%x, size 0x%x doesn't fit in a FreeMemory area.\n\0";
const MSG_NORELOC_ERR: &[u8] = b"load noreloc err %d\n\0";
const MSG_RELOC_ERR: &[u8] = b"load reloc err %d\n\0";
const MSG_LOADBIN_RETURN: &[u8] = b"loadbin: return %d\n\0";
const MSG_READ_SECTION: &[u8] = b"Error reading %s section: start 0x%x, size 0x%x.\0";
const MSG_READ_COUNT: &[u8] = b"Error reading %s section: cnt=0x%x, expected 0x%x.\0";
const MSG_RANGE_CHECK: &[u8] = b"Range check failure: %s start 0x%x, size 0x%x.\0";
const MSG_OVERWRITE: &[u8] = b"section would overwrite an already loaded program.\0";
const WORD_TEXT: &[u8] = b"text\0";
const WORD_DATA: &[u8] = b"data\0";
const WORD_BSS: &[u8] = b"bss\0";
const MSG_A_MAGIC: &[u8] = b"Illegal a_magic number 0x%x, expected OMAGIC.\0";
const MSG_SEEK_TEXT: &[u8] = b"Error seeking to text offset 0x%x.\0";
const MSG_SIZE: &[u8] = b"%d\0";
const MSG_TEXT_NAME: &[u8] = b"Text %s\0";
const MSG_PLUS_SIZE: &[u8] = b"+%d\0";
const MSG_DATA_NAME: &[u8] = b"Data %s\0";
const MSG_BSS_NAME: &[u8] = b"Bss %s\0";
const MSG_ENTRY: &[u8] = b" entry: 0x%x\n\0";
const MSG_CANNOT_RELOCATE: &[u8] = b"Cannot load and relocate %s.\n\0";
const MSG_NO_SYMBOLS: &[u8] = b"Relocation entries found, but symbol table missing.\n\0";
const MSG_STRIPPED: &[u8] = b"File has probably been stripped.\n\0";
const MSG_LOADIT_FAILED: &[u8] = b"loadit: loadbin1 failed %d\n\0";
const MSG_NO_DEFAULT_PATH: &[u8] = b"No default device and path in environment.\0";
const MSG_PATH_NOT_FOUND: &[u8] = b"loadit: path not found\n\0";
const MSG_NO_LIST_NODE: &[u8] = b"Cannot create load list node, out of memory.\n\0";
const MSG_FREE_DESCRIPTOR: &[u8] = b"Error freeing memory descriptor at 0x%x\n\0";
const MSG_FREE_NODE: &[u8] = b"Error freeing load list node.\n\0";
const MSG_CANNOT_LOAD: &[u8] = b"\nCannot load %s.\n\0";

/// The variables an invoked program's argument list gets when it did not bring them.
// 0x81058750
const DEFAULT_VARIABLES: [&[u8]; 7] = [
    b"ConsoleIn\0",
    b"ConsoleOut\0",
    b"SystemPartition\0",
    b"OSLoader\0",
    b"OSLoadPartition\0",
    b"OSLoadFilename\0",
    b"OSLoadOptions\0",
];

// ARCS error codes the loader answers with.
const EINVAL: u32 = 7;
const EIO: u32 = 8;
const EBUSY: u32 = 5;
const ENOENT: u32 = 14;
const ENOEXEC: u32 = 15;
const ENOMEM: u32 = 16;

/// A load-list node, 12 bytes: next node, the memory descriptor the image sits in, and the
/// lowest address of the image.
const NODE_NEXT: u32 = 0;
const NODE_DESCRIPTOR: u32 = 4;
const NODE_ADDRESS: u32 = 8;
const NODE_SIZE: u32 = 12;
/// A memory descriptor: its base page and page count.
const DESCRIPTOR_BASE: u32 = 4;
const DESCRIPTOR_PAGES: u32 = 8;
/// The memory descriptor type of a loaded program.
const LOADED_PROGRAM: u32 = 5;

// The COFF file header with the a.out header after it, in a 0x50-byte buffer: 5 bytes of
// magic, 0x47 more, and in the last word the address of the section headers.
const HEADER_BYTES: u32 = 0x50;
const MAGIC_BYTES: u32 = 5;
const REST_BYTES: u32 = 0x47;
const F_MAGIC: u32 = 0x00;
const F_SECTIONS: u32 = 0x02;
const F_SYMBOL_POINTER: u32 = 0x08;
const A_MAGIC: u32 = 0x14;
const A_TEXT_SIZE: u32 = 0x18;
const A_DATA_SIZE: u32 = 0x1c;
const A_BSS_SIZE: u32 = 0x20;
const A_ENTRY: u32 = 0x24;
const A_TEXT_START: u32 = 0x28;
const A_DATA_START: u32 = 0x2c;
const A_BSS_START: u32 = 0x30;
const HEADER_SECTIONS: u32 = 0x4c;
const SECTION_BYTES: u32 = 0x28;
const S_VADDR: u32 = 0x0c;
const S_SIZE: u32 = 0x10;
const S_FILE_POINTER: u32 = 0x14;
const S_RELOC_POINTER: u32 = 0x18;
const S_RELOCS: u32 = 0x20;
const S_FLAGS: u32 = 0x24;
const OMAGIC: u32 = 0x107;
/// The file magics of this byte order, and those of the opposite order after the halfword is swapped.
const MIPS_MAGICS: [u32; 3] = [0x160, 0x163, 0x140];
const OPPOSITE_MAGICS: [u32; 3] = [0x162, 0x166, 0x142];

/// A string table as the string-table routines keep it: 1136 bytes, the count in the last word.
const TABLE_WORDS: usize = 284;
const TABLE_COUNT: u32 = 0x46c;
const PATH_BYTES: u32 = 0x100;

/// Set while the file being read is of the opposite byte order.
pub static OPPOSITE_ENDIAN: Global<u32> = Global::new(0);
/// Set by the private entries: load at the file's own addresses, never relocate; cleared when a Load succeeds.
pub static FIXED_ADDRESS: Global<u32> = Global::new(0);
/// Set by Load; nothing in the boot reads it.
pub static LOAD_STARTED: Global<u32> = Global::new(0);
/// The list of loaded programs, its newest node, the node of a `.dbg` file and whether the file
/// being loaded is one.
pub static LOAD_LIST: Global<u32> = Global::new(0);
pub static LOAD_NEWEST: Global<u32> = Global::new(0);
pub static DEBUG_NODE: Global<u32> = Global::new(0);
pub static DEBUG_FILE: Global<u32> = Global::new(0);
/// The argument table Load builds from the path, the entries of the path variable, and the
/// path being tried.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static LOAD_TABLE: Global<[u32; TABLE_WORDS]> = Global::new([0; TABLE_WORDS]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static PATH_TABLE: Global<[u32; TABLE_WORDS]> = Global::new([0; TABLE_WORDS]);
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static PATH_BUFFER: Global<[u8; PATH_BYTES as usize]> = Global::new([0; PATH_BYTES as usize]);
/// Stands in for the file header until one is read, so the clean-up has a section pointer to look at.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
pub static NO_HEADER: Global<[u32; (HEADER_BYTES / 4) as usize]> = Global::new([0; (HEADER_BYTES / 4) as usize]);

/// Empty the list of loaded programs.
pub fn loader_list_init() {
    *LOAD_LIST.get() = 0;
    *LOAD_NEWEST.get() = 0;
    *DEBUG_FILE.get() = 0;
    *DEBUG_NODE.get() = 0;
}

/// Whether the file being loaded is of the opposite byte order.
pub fn opposite_endian() -> u32 {
    *OPPOSITE_ENDIAN.get()
}

/// Print `Cannot load PATH.`, then `fmt` with up to three values, then a newline.
pub fn arcs_loader_fn_015e2c(path: u32, fmt: u32, a: u32, b: u32, c: u32) {
    printf1(MSG_CANNOT_LOAD, path);
    printf_args(fmt, &[a, b, c]);
    putchar(0x0a);
}

fn cannot_load(path: u32, fmt: &'static [u8], a: u32, b: u32, c: u32) {
    arcs_loader_fn_015e2c(path, static_addr(fmt), a, b, c);
}

/// ARCS Load: read the program `path` below `top`; its entry address goes to `*entry` and the
/// lowest address it occupies to `*low`.
pub extern "C" fn arcs_loader_fn_014858(path: u32, top: u32, entry: u32, low: u32) -> u32 {
    let table = static_buffer(&LOAD_TABLE);
    if split_path_list(path_variable_list(path), table) == 0 {
        return EINVAL;
    }
    let dot = strrchr(path, u32::from(b'.'));
    if dot != 0 && strcasecmp(dot, static_addr(DOT_DBG)) == 0 {
        *DEBUG_FILE.get() = 1;
    }
    *LOAD_STARTED.get() = 1;
    frame::<1, _>(|found| {
        let rc = loadit(path, found, table, top);
        if rc != 0 {
            return rc;
        }
        w32(entry, r32(found));
        w32(low, r32(*LOAD_NEWEST.get() + NODE_ADDRESS));
        0
    })
}

/// Private vector entry 2: Load from the top of the largest free memory, at the file's own addresses.
pub extern "C" fn arcs_loader_fn_014928(path: u32, entry: u32) -> u32 {
    let free = free_memory_descriptor();
    if free == 0 {
        arcs_loader_fn_015e2c(path, static_addr(MSG_NO_DESCRIPTORS), 0, 0, 0);
        return ENOMEM;
    }
    *FIXED_ADDRESS.get() = 1;
    let top = (r32(free + DESCRIPTOR_BASE).wrapping_add(r32(free + DESCRIPTOR_PAGES)) << PAGE_SHIFT) | KSEG0_BIT;
    frame::<1, _>(|low| arcs_loader_fn_014858(path, top, entry, low))
}

/// Put each string of the zero-ended list at `list` into the table; false when one does not fit.
fn fill_table(table: u32, list: u32) -> bool {
    let mut at = list;
    let mut text = r32_native(at);
    while text != 0 {
        at += 4;
        if strtab_delete(text, table) != 0 {
            return false;
        }
        text = r32_native(at);
    }
    true
}

/// ARCS Invoke: run the loaded program at `entry` with `argv` and `envp` (the firmware's
/// environment when there is none), in tables made here. Frees the program's load-list node afterwards.
pub extern "C" fn arcs_loader_fn_01499c(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    if entry == 0 {
        printf0(MSG_INVOKE_ZERO);
        return EINVAL;
    }
    let physical = entry & PHYSICAL_MASK;
    let mut node = *LOAD_LIST.get();
    while node != 0 {
        let descriptor = r32(node + NODE_DESCRIPTOR);
        let base = r32(descriptor + DESCRIPTOR_BASE);
        let last = base.wrapping_add(r32(descriptor + DESCRIPTOR_PAGES));
        if physical >= base << PAGE_SHIFT && physical <= last << PAGE_SHIFT {
            break;
        }
        node = r32(node + NODE_NEXT);
    }
    if node == 0 {
        printf1(MSG_NO_DESCRIPTOR_FOR, entry);
        return EINVAL;
    }
    frame::<TABLE_WORDS, _>(|arguments| {
        frame::<TABLE_WORDS, _>(|environment| invoke_tables(node, entry, stack, argc, argv, envp, arguments, environment))
    })
}

#[allow(clippy::too_many_arguments)]
fn invoke_tables(node: u32, entry: u32, stack: u32, argc: u32, argv: u32, envp: u32, arguments: u32, environment: u32) -> u32 {
    strtab_init(arguments);
    if argc != 0 && argv != 0 && !fill_table(arguments, argv) {
        return ENOMEM;
    }
    for name in DEFAULT_VARIABLES {
        let name = static_addr(name);
        if strtab_get_entry(name, arguments) == 0 {
            let value = getenv_addr(name);
            if value != 0 && strtab_add(name, value, arguments) != 0 {
                return ENOMEM;
            }
        }
    }
    strtab_init(environment);
    let list = if envp != 0 { envp } else { env_table() };
    if list != 0 && !fill_table(environment, list) {
        return ENOMEM;
    }
    let rc = arcs_loader_fn_015b08(entry, stack, arguments, environment);
    if rc != 0 {
        return rc;
    }
    if arcs_loader_fn_015cc4(node) != 0 {
        return ENOMEM;
    }
    if *DEBUG_NODE.get() != 0 {
        if arcs_loader_fn_015cc4(*DEBUG_NODE.get()) != 0 {
            return ENOMEM;
        }
        *DEBUG_NODE.get() = 0;
    }
    0
}

/// Private vector entry 3: Invoke.
pub extern "C" fn arcs_loader_fn_014c48(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    arcs_loader_fn_01499c(entry, stack, argc, argv, envp)
}

/// ARCS Execute: Load `path` below the largest free memory's end, then Invoke it with `argc`,
/// `argv` and `envp`, reporting what went wrong.
pub extern "C" fn warning(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    let free = free_memory_descriptor();
    if free == 0 {
        printf1(MSG_CANNOT_EXECUTE, path);
        printf0(MSG_NO_DESCRIPTORS_NL);
        return ENOMEM;
    }
    let top = r32(free + DESCRIPTOR_BASE).wrapping_add(r32(free + DESCRIPTOR_PAGES)) << PAGE_SHIFT;
    frame::<2, _>(|found| {
        let rc = arcs_loader_fn_014858(path, top, found, found + 4);
        if rc != 0 {
            if rc == ENOENT {
                if debug_level() != 0 {
                    printf1(MSG_LOAD_ERR, rc);
                }
            } else {
                printf4(MSG_UNABLE_TO_EXECUTE, path, error_text(rc), 0, 0);
            }
            return rc;
        }
        if *OPPOSITE_ENDIAN.get() != 0 {
            printf0(MSG_NOT_EXECUTED);
            return 0;
        }
        let rc = arcs_loader_fn_01499c(r32(found), 0, argc, argv, envp);
        if rc != 0 {
            if debug_level() != 0 {
                printf1(MSG_INVOKE_ERR, rc);
            }
            return rc;
        }
        0
    })
}

/// Private vector entry 4: Execute at the file's own addresses.
pub extern "C" fn arcs_loader_fn_014db8(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    *FIXED_ADDRESS.get() = 1;
    warning(path, argc, argv, envp)
}

/// For the ELF loaders: record that the pages from `address` rounded down to `end` hold a
/// program. 0, or 16 when no list node or descriptor could be had.
pub fn arcs_loader_fn_014de0(address: u32, end: u32) -> u32 {
    if end != 0 {
        let start = address & PAGE_MASK;
        if arcs_loader_fn_015b64(start, end.wrapping_sub(start)) == 0 {
            return ENOMEM;
        }
    }
    0
}

/// Read the program `path` into memory, whatever its format; `out` receives its entry address.
/// `top` is where a relocatable program may go.
pub fn loadbin(path: u32, out: u32, top: u32) -> u32 {
    *OPPOSITE_ENDIAN.get() = 0;
    if debug_level() != 0 {
        printf1(MSG_ENTER_LOADBIN, path);
    }
    frame::<2, _>(|slots| {
        let (fd_slot, count_slot) = (slots, slots + 4);
        let mut rc = open(path, 0, fd_slot);
        if rc == EBUSY {
            let mut attempt = 1;
            loop {
                if attempt == 1 && verbose_level() != 0 {
                    printf0(MSG_WAIT_TAPE);
                }
                if prompt_retry(0xf, static_addr(PROMPT_EMPTY), static_addr(PROMPT_ESCAPE)) == 0 {
                    return EBUSY;
                }
                rc = open(path, 0, fd_slot);
                if rc != EBUSY || attempt >= 5 {
                    break;
                }
                attempt += 1;
            }
        }
        if rc != 0 {
            return rc;
        }
        let fd = r32(fd_slot);
        let buffer = malloc_aligned_dma(HEADER_BYTES);
        if buffer == 0 {
            close(fd);
            return ENOMEM;
        }
        let mut header = static_buffer(&NO_HEADER);
        let outcome = read_image(path, out, top, fd, buffer, count_slot, &mut header);
        let rc = match outcome {
            // The ELF loaders have closed the file; the buffer is the caller's to free.
            Image::Handed(rc) => return rc,
            Image::Finished(rc) => rc,
        };
        let sections = if header != 0 { r32(header + HEADER_SECTIONS) } else { 0 };
        if sections != 0 {
            free_dma(sections);
        }
        free_dma(buffer);
        close(fd);
        if debug_level() != 0 {
            printf1(MSG_LOADBIN_RETURN, rc);
        }
        rc
    })
}

enum Image {
    /// Another loader took the file over; `loadbin` returns this at once.
    Handed(u32),
    /// Free the section headers and the buffer, close the file, report.
    Finished(u32),
}

fn read_image(path: u32, out: u32, top: u32, fd: u32, buffer: u32, count: u32, header: &mut u32) -> Image {
    let rc = read(fd, buffer, MAGIC_BYTES, count);
    if rc != 0 || r32(count) != MAGIC_BYTES {
        cannot_load(path, MSG_MAGIC_READ, rc, r32(count), 0);
        return Image::Finished(if rc != 0 { rc } else { ENOEXEC });
    }
    if r8(buffer) == 0x7f && r8(buffer + 1) == 0x45 && r8(buffer + 2) == 0x4c && r8(buffer + 3) == 0x46 {
        if debug_level() != 0 {
            printf0(MSG_IS_ELF);
        }
        let class = r8(buffer + 4);
        let rc = match class {
            1 => load_elf32(path, fd, out, buffer),
            2 => load_elf64(path, fd, out, buffer),
            _ => {
                cannot_load(path, MSG_ELF_CLASS, class, 0, 0);
                free_dma(buffer);
                close(fd);
                return Image::Handed(ENOEXEC);
            }
        };
        free_dma(buffer);
        return Image::Handed(rc);
    }
    let rc = read(fd, buffer + MAGIC_BYTES, REST_BYTES, count);
    if rc != 0 || r32(count) != REST_BYTES {
        cannot_load(path, MSG_COFF_READ, rc, r32(count), 0);
        return Image::Finished(if rc != 0 { rc } else { ENOEXEC });
    }
    *header = buffer;
    let magic = r16(buffer + F_MAGIC);
    if !MIPS_MAGICS.contains(&magic) {
        if OPPOSITE_MAGICS.contains(&swap16(magic)) {
            *OPPOSITE_ENDIAN.get() = 1;
        } else {
            cannot_load(path, MSG_F_MAGIC, magic, 0, 0);
            return Image::Finished(ENOEXEC);
        }
    }
    let swapping = *OPPOSITE_ENDIAN.get() != 0;
    if swapping {
        swap_file_header(buffer);
    }
    let bytes = r16(buffer + F_SECTIONS) * SECTION_BYTES;
    let sections = malloc_aligned_dma(bytes);
    w32(buffer + HEADER_SECTIONS, sections);
    if sections == 0 {
        return Image::Finished(ENOMEM);
    }
    let rc = read(fd, sections, bytes, count);
    if rc != 0 {
        cannot_load(path, MSG_SECTIONS_READ, r16(buffer + F_SECTIONS), 0, 0);
        return Image::Finished(rc);
    }
    if r32(count) != bytes {
        cannot_load(path, MSG_SECTION_SIZE, r32(count), bytes, 0);
        return Image::Finished(EIO);
    }
    let mut relocations = 0u32;
    for i in 0..r16(buffer + F_SECTIONS) {
        let section = sections + i * SECTION_BYTES;
        if swapping {
            swap_section_header(section);
        }
        relocations = relocations.wrapping_add(r16(section + S_RELOCS));
    }
    let rc = if *FIXED_ADDRESS.get() != 0 || relocations == 0 {
        let start = r32(buffer + A_TEXT_START) & PHYSICAL_MASK;
        let size = r32(buffer + A_TEXT_SIZE).wrapping_add(r32(buffer + A_DATA_SIZE)).wrapping_add(r32(buffer + A_BSS_SIZE));
        if fits_free_memory(start, size) == 0 {
            cannot_load(path, MSG_NO_FIT, start, size, 0);
            return Image::Finished(ENOMEM);
        }
        let rc = arcs_loader_fn_0154c4(path, buffer, fd, out);
        if debug_level() != 0 {
            printf1(MSG_NORELOC_ERR, rc);
        }
        rc
    } else {
        let rc = arcs_loader_fn_015818(path, buffer, fd, out, top);
        if debug_level() != 0 {
            printf1(MSG_RELOC_ERR, rc);
        }
        rc
    };
    Image::Finished(rc)
}

/// Turn the file header and the a.out header of a file of the opposite byte order around. Stock
/// swaps the entry word twice, so it keeps the file's order.
fn swap_file_header(header: u32) {
    w16(header + F_SECTIONS, swap16(r16(header + F_SECTIONS)));
    w32(header + F_SYMBOL_POINTER, swap32(r32(header + F_SYMBOL_POINTER)));
    w16(header + A_MAGIC, swap16(r16(header + A_MAGIC)));
    for offset in [A_TEXT_START, A_DATA_START, A_BSS_START, A_ENTRY, A_TEXT_SIZE, A_DATA_SIZE, A_BSS_SIZE, A_ENTRY] {
        w32(header + offset, swap32(r32(header + offset)));
    }
}

fn swap_section_header(section: u32) {
    w16(section + S_RELOCS, swap16(r16(section + S_RELOCS)));
    for offset in [S_FILE_POINTER, S_SIZE, S_FLAGS, S_RELOC_POINTER, S_VADDR] {
        w32(section + offset, swap32(r32(section + offset)));
    }
}

/// One segment of an OMAGIC file: its size shown when verbose, the range checked against the
/// loaded programs, then read from the file (the bss is cleared by the caller). The error is
/// the ARCS code.
fn load_segment(
    path: u32,
    header: u32,
    fd: u32,
    got: u32,
    (start_at, size_at): (u32, u32),
    word: &'static [u8],
    (size_fmt, name_fmt): (&'static [u8], &'static [u8]),
    reads: bool,
) -> Result<(), u32> {
    let (start, size) = (r32(header + start_at), r32(header + size_at));
    if verbose_level() != 0 {
        printf1(size_fmt, size);
    }
    if range_unusable(start, size) != 0 {
        cannot_load(path, MSG_RANGE_CHECK, static_addr(word), start, size);
        printf1(name_fmt, static_addr(MSG_OVERWRITE));
        return Err(ENOMEM);
    }
    if !reads {
        return Ok(());
    }
    let rc = read(fd, start, size, got);
    if rc != 0 {
        cannot_load(path, MSG_READ_SECTION, static_addr(word), start, size);
        return Err(rc);
    }
    if r32(got) != size {
        cannot_load(path, MSG_READ_COUNT, static_addr(word), r32(got), size);
        return Err(EIO);
    }
    Ok(())
}

/// Load an OMAGIC a.out: text and data from the file at their own addresses, the bss cleared;
/// `*out` gets the entry. 0 or an ARCS error.
pub fn arcs_loader_fn_0154c4(path: u32, header: u32, fd: u32, out: u32) -> u32 {
    let magic = r16(header + A_MAGIC) as u16 as i16 as i32 as u32;
    if magic != OMAGIC {
        cannot_load(path, MSG_A_MAGIC, magic, 0, 0);
        return ENOEXEC;
    }
    frame::<3, _>(|f| {
        let offset = r32(r32(header + HEADER_SECTIONS) + S_FILE_POINTER);
        w32(f, 0);
        w32(f + 4, offset);
        let rc = seek(fd, f, 0);
        if rc != 0 {
            cannot_load(path, MSG_SEEK_TEXT, offset, 0, 0);
            return rc;
        }
        let got = f + 8;
        let text = load_segment(path, header, fd, got, (A_TEXT_START, A_TEXT_SIZE), WORD_TEXT, (MSG_SIZE, MSG_TEXT_NAME), true);
        let data = text.and_then(|()| {
            load_segment(path, header, fd, got, (A_DATA_START, A_DATA_SIZE), WORD_DATA, (MSG_PLUS_SIZE, MSG_DATA_NAME), true)
        });
        let bss = data.and_then(|()| {
            load_segment(path, header, fd, got, (A_BSS_START, A_BSS_SIZE), WORD_BSS, (MSG_PLUS_SIZE, MSG_BSS_NAME), false)
        });
        if let Err(rc) = bss {
            // A failed range check answers 16 whichever segment it was.
            return rc;
        }
        memset_zero(r32(header + A_BSS_START), r32(header + A_BSS_SIZE));
        if verbose_level() != 0 {
            printf1(MSG_ENTRY, r32(header + A_ENTRY));
        }
        w32(out, r32(header + A_ENTRY));
        flush_all_caches();
        let low = r32(header + A_TEXT_START) & PAGE_MASK;
        let end = r32(header + A_BSS_START).wrapping_add(r32(header + A_BSS_SIZE));
        if arcs_loader_fn_015b64(low, end.wrapping_sub(low)) == 0 {
            return ENOMEM;
        }
        0
    })
}

/// Load a COFF file that has relocation records at the top of the given memory:
/// `loader_reloc` reads and relocates it. `*out` gets the entry. 0 or an ARCS error.
pub fn arcs_loader_fn_015818(path: u32, header: u32, fd: u32, out: u32, top: u32) -> u32 {
    if r32(header + F_SYMBOL_POINTER) == 0 {
        printf1(MSG_CANNOT_RELOCATE, path);
        printf0(MSG_NO_SYMBOLS);
        printf0(MSG_STRIPPED);
        return EIO;
    }
    let text_size = r32(header + A_TEXT_SIZE);
    let rest = r32(header + A_DATA_SIZE).wrapping_add(r32(header + A_BSS_SIZE));
    let mut base = (top | KSEG0_BIT).wrapping_sub(text_size.wrapping_add(rest));
    if base & 3 != 0 {
        base -= base & 3;
    }
    let data = base.wrapping_add(text_size);
    let first = base & PAGE_MASK;
    let node = arcs_loader_fn_015b64(first, data.wrapping_add(rest).wrapping_sub(first));
    if node == 0 {
        return ENOMEM;
    }
    frame::<1, _>(|error| {
        let entry = reloc_load(fd, base, data, header, error);
        if entry == 0 {
            arcs_loader_fn_015cc4(node);
            return EINVAL;
        }
        w32(out, entry);
        if verbose_level() != 0 {
            printf1(MSG_ENTRY, entry);
        }
        0
    })
}

/// Load the program `path`: a path with a device in it as it is, any other tried under each
/// directory of the default path. The first that loads names the program in the argument table.
pub fn loadit(path: u32, out: u32, table: u32, top: u32) -> u32 {
    if strchr(path, u32::from(b'(')) != 0 {
        let rc = loadbin(path, out, top);
        if rc == 0 {
            *FIXED_ADDRESS.get() = 0;
            return 0;
        }
        if debug_level() != 0 {
            printf1(MSG_LOADIT_FAILED, rc);
        }
        return rc;
    }
    let directories = default_path_variable();
    if directories == 0 {
        arcs_loader_fn_015e2c(path, static_addr(MSG_NO_DEFAULT_PATH), 0, 0, 0);
        return EINVAL;
    }
    let list = static_buffer(&PATH_TABLE);
    let count = split_path_list(directories, list);
    let attempt = static_buffer(&PATH_BUFFER);
    let mut tried = 0;
    while tried < count {
        strncpy(attempt, r32_native(list + 4 * tried), PATH_BYTES);
        strncat(attempt, path, PATH_BYTES);
        let rc = loadbin(attempt, out, top);
        if rc == 0 {
            break;
        }
        tried += 1;
        if rc == ENOMEM || rc == ENOEXEC {
            return rc;
        }
    }
    if tried >= count {
        if debug_level() != 0 {
            printf0(MSG_PATH_NOT_FOUND);
        }
        return ENOENT;
    }
    strtab_delete_by_name(attempt, 0, table);
    *FIXED_ADDRESS.get() = 0;
    0
}

/// Start the loaded program: wait out pending work, mark the restart block, call it with the
/// argument and environment tables and close what it left open. Always 0.
pub fn arcs_loader_fn_015b08(entry: u32, stack: u32, arguments: u32, environment: u32) -> u32 {
    idle_poll();
    set_restart_flags(8);
    run_program(r32_native(arguments + TABLE_COUNT), arguments, environment, entry, stack);
    close_stale_descriptors();
    0
}

/// Add a node for a program in the pages from `address` for `size` bytes, and mark them loaded.
/// The node, or 0 when out of memory or no descriptor.
pub fn arcs_loader_fn_015b64(address: u32, size: u32) -> u32 {
    let mut last = *LOAD_LIST.get();
    if last != 0 {
        while r32(last + NODE_NEXT) != 0 {
            last = r32(last + NODE_NEXT);
        }
    }
    let node = malloc(NODE_SIZE);
    if last != 0 {
        w32(last + NODE_NEXT, node);
    } else {
        *LOAD_LIST.get() = node;
    }
    if node == 0 {
        printf0(MSG_NO_LIST_NODE);
        return 0;
    }
    let pages = size.wrapping_add(0xfff) >> PAGE_SHIFT;
    let descriptor = split_descriptor_type(address & PHYSICAL_MASK, pages, LOADED_PROGRAM);
    w32(node + NODE_DESCRIPTOR, descriptor);
    if descriptor == 0 {
        // Stock frees the node but leaves the list head pointing at it when it was the first.
        if last != 0 {
            free(r32(last + NODE_NEXT));
            w32(last + NODE_NEXT, 0);
        }
        return 0;
    }
    w32(node + NODE_NEXT, 0);
    w32(node + NODE_ADDRESS, address);
    *LOAD_NEWEST.get() = node;
    if *DEBUG_FILE.get() != 0 {
        *DEBUG_FILE.get() = 0;
        *DEBUG_NODE.get() = node;
    }
    node
}

/// Free the pages of a load-list node and remove the node. 0, or 1 when the descriptor or the
/// node could not be found or freed (the report says which).
pub fn arcs_loader_fn_015cc4(node: u32) -> u32 {
    let head = *LOAD_LIST.get();
    if node == head {
        let descriptor = r32(node + NODE_DESCRIPTOR);
        if free_descriptor_range(r32(descriptor + DESCRIPTOR_BASE), r32(descriptor + DESCRIPTOR_PAGES)) != 0 {
            printf1(MSG_FREE_DESCRIPTOR, r32(r32(node + NODE_DESCRIPTOR) + DESCRIPTOR_BASE));
            return 1;
        }
        if r32(node + NODE_NEXT) == 0 {
            free(node);
            *LOAD_LIST.get() = 0;
        } else {
            *LOAD_LIST.get() = r32(node + NODE_NEXT);
            free(node);
        }
        return 0;
    }
    let mut previous = head;
    while previous != 0 {
        let current = r32(previous + NODE_NEXT);
        if current == node {
            let descriptor = r32(node + NODE_DESCRIPTOR);
            if free_descriptor_range(r32(descriptor + DESCRIPTOR_BASE), r32(descriptor + DESCRIPTOR_PAGES)) != 0 {
                printf1(MSG_FREE_DESCRIPTOR, r32(r32(node + NODE_DESCRIPTOR) + DESCRIPTOR_BASE));
                return 1;
            }
            w32(previous + NODE_NEXT, r32(current + NODE_NEXT));
            free(current);
            return 0;
        }
        previous = current;
    }
    printf0(MSG_FREE_NODE);
    1
}
