//! What the program loaders and the volume and tape filesystems ask of the rest of the firmware,
//! addressed by 32-bit address like the ARCS modules so the same code runs on the target and over
//! the host-test RAM model. On the host every service below is one named, scripted call.

pub use crate::config_tree_core::ext::*;

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(all(test, not(target_arch = "mips")))]
pub use sim::*;

#[cfg(target_arch = "mips")]
mod target {
    use crate::rt::Global;

    /// The address of a firmware buffer.
    #[inline(always)]
    pub fn static_buffer<T>(buffer: &'static Global<T>) -> u32 {
        buffer.as_ptr() as usize as u32
    }

    /// Run `f` with the address of `N` zeroed words of stack. Frames nest.
    #[inline(always)]
    pub fn frame<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
        let mut words = [0u32; N];
        f(words.as_mut_ptr() as usize as u32)
    }

    #[inline(always)]
    pub fn debug_level() -> u32 {
        *crate::env_core::ENV_DEBUG.get()
    }
    #[inline(always)]
    pub fn verbose_level() -> u32 {
        *crate::env_core::ENV_VERBOSE.get()
    }
    /// The environment's string table, which an invoked program gets when it has no environment.
    #[inline(always)]
    pub fn env_table() -> u32 {
        *crate::env_core::ENV_TABLE_PTR.get() as usize as u32
    }

    /// The pair at `out`: high word, low word, of `v` sign-extended.
    #[inline(always)]
    pub fn sign_extend_32_to_64(v: u32, out: u32) {
        crate::libc_strtol::libc_strtol_fn_03e6f0(v as i32, out as *mut u32)
    }
    #[inline(always)]
    pub fn strncat(dst: u32, src: u32, n: u32) {
        crate::libc_string_mem::libc_string_mem_fn_0473d4(dst as *mut u8, src as *const u8, n as i32);
    }
    #[inline(always)]
    pub fn strrchr(s: u32, c: u32) -> u32 {
        crate::libc_string_mem::libc_string_mem_fn_04747c(s as *const u8, c as i32) as usize as u32
    }
    #[inline(always)]
    pub fn strcasecmp(a: u32, b: u32) -> i32 {
        crate::libc_string_mem::strcasecmp(a as *const u8, b as *const u8)
    }
    #[inline(always)]
    pub fn putchar(c: u32) {
        crate::libc_stdio::putchar_console(c);
    }
    /// printf with a format that is not a Rust constant: the arguments are read from `args`.
    #[inline(always)]
    pub fn printf_args(fmt: u32, args: &[u32; 3]) {
        crate::libc_stdio::printf_console_buffered(fmt as *const u8, args.as_ptr());
    }

    // The ARCS I/O entries and what hangs off them.
    #[inline(always)]
    pub fn open(path: u32, mode: u32, out: u32) -> u32 {
        crate::arcs_io::open(path, mode, out)
    }
    #[inline(always)]
    pub fn read(fd: u32, buf: u32, count: u32, out: u32) -> u32 {
        crate::arcs_io::read(fd, buf, count, out)
    }
    #[inline(always)]
    pub fn seek(fd: u32, pos: u32, mode: u32) -> u32 {
        crate::arcs_io::seek(fd, pos, mode)
    }
    #[inline(always)]
    pub fn close(fd: u32) {
        crate::arcs_io::Close(fd);
    }
    #[inline(always)]
    pub fn idle_poll() {
        crate::arcs_io::idle_poll()
    }
    #[inline(always)]
    pub fn close_stale_descriptors() {
        crate::arcs_io::close_stale_descriptors()
    }
    #[inline(always)]
    pub fn alloc_io_buffers() -> u32 {
        crate::arcs_io::alloc_io_buffers()
    }
    #[inline(always)]
    pub fn free_io_buffer(buffer: u32) {
        crate::arcs_io::free_io_buffer(buffer)
    }
    #[inline(always)]
    pub fn set_restart_flags(mask: u32) {
        crate::arcs_restart_block::set_restart_flags(mask)
    }
    #[inline(always)]
    pub fn flush_all_caches() {
        crate::cpu::flush_all()
    }
    #[inline(always)]
    pub fn split_descriptor_type(addr: u32, pages: u32, ty: u32) -> u32 {
        crate::memory_descriptors::split_descriptor_type(addr, pages, ty)
    }
    #[inline(always)]
    pub fn free_descriptor_range(page: u32, pages: u32) -> u32 {
        crate::memory_descriptors::free_descriptor_range(page, pages)
    }

    // The string tables the argument and environment lists are built in.
    #[inline(always)]
    pub fn strtab_init(t: u32) {
        crate::string_table::strtab_init(t as *mut u8)
    }
    #[inline(always)]
    pub fn strtab_get_entry(name: u32, t: u32) -> u32 {
        crate::string_table::strtab_get_entry(name as *const u8, t as *const u8) as usize as u32
    }
    #[inline(always)]
    pub fn strtab_delete(s: u32, t: u32) -> u32 {
        crate::string_table::strtab_delete(s as *const u8, t as *mut u8) as u32
    }
    #[inline(always)]
    pub fn strtab_add(name: u32, value: u32, t: u32) -> u32 {
        crate::string_table::strtab_add(name as *const u8, value as *const u8, t as *mut u8) as u32
    }
    #[inline(always)]
    pub fn strtab_delete_by_name(s: u32, index: u32, t: u32) -> u32 {
        crate::string_table::strtab_delete_by_name(s as *const u8, index as i32, t as *mut u8) as u32
    }

    // Routines of stages that are not rebuilt yet, called by their module map names.
    #[inline(always)]
    pub fn free_memory_descriptor() -> u32 {
        crate::hinv::hinv_fn_03f830()
    }
    #[inline(always)]
    pub fn fits_free_memory(base: u32, size: u32) -> u32 {
        crate::hinv::hinv_fn_03f8b4(base, size)
    }
    #[inline(always)]
    pub fn path_variable_list(path: u32) -> u32 {
        crate::monitor_commands::monitor_commands_fn_03f350(path as usize as *const u8, 0) as usize as u32
    }
    #[inline(always)]
    pub fn split_path_list(list: u32, table: u32) -> u32 {
        crate::monitor_commands::monitor_commands_fn_03e0d4(list as usize as *const u8, table as usize as *mut u8)
    }
    #[inline(always)]
    pub fn range_unusable(start: u32, size: u32) -> u32 {
        crate::monitor_commands::monitor_command_helper_39980(start, size)
    }
    #[inline(always)]
    pub fn default_path_variable() -> u32 {
        crate::boot_start_system::boot_start_system_fn_048d30()
    }
    #[inline(always)]
    pub fn run_program(argc: u32, argv: u32, envp: u32, entry: u32, stack: u32) -> u32 {
        // SAFETY: `entry` is the address of a program the loader just placed in memory.
        unsafe {
            let func = core::mem::transmute::<usize, extern "C" fn(u32, u32, u32, u32) -> u32>(entry as usize);
            crate::memory_commands::memory_commands_fn_0163a0(argc, argv, envp, func, stack)
        }
    }
    #[inline(always)]
    pub fn prompt_retry(a: u32, b: u32, c: u32) -> u32 {
        crate::text_prompts_target::wait_for_key(a, b as usize as *const u8, c as usize as *const u8)
    }
    #[inline(always)]
    pub fn error_text(code: u32) -> u32 {
        crate::libc_errno_strings::libc_errno_strings_fn_046550(code as i32) as usize as u32
    }
    #[inline(always)]
    pub fn swap16(v: u32) -> u32 {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f54(v)
    }
    #[inline(always)]
    pub fn swap32(v: u32) -> u32 {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f6c(v)
    }
    /// Swap `n` 32-bit words at `at` in place.
    #[inline(always)]
    pub fn swap_words(at: u32, n: u32) {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f94(at as *mut u32, n);
    }
    /// Swap `n` 16-bit halfwords at `at` in place.
    #[inline(always)]
    pub fn swap_halfwords(at: u32, n: u32) {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040fdc(at as *mut u16, n);
    }
    #[inline(always)]
    pub fn load_elf32(path: u32, fd: u32, out: u32, header: u32) -> u32 {
        crate::loader_elf32::loader_elf32_fn_02d308(path, fd, out, header)
    }
    #[inline(always)]
    pub fn load_elf64(path: u32, fd: u32, out: u32, header: u32) -> u32 {
        crate::loader_elf64::loader_elf64_fn_0343c4(path, fd, out, header)
    }
    /// Read and relocate a COFF file.
    #[inline(always)]
    pub fn reloc_load(fd: u32, base: u32, data: u32, header: u32, error: u32) -> u32 {
        crate::loader_reloc::load_relocatable(fd, base, data, header, error)
    }
    #[inline(always)]
    pub fn tape_directory_check(buffer: u32) -> u32 {
        crate::net_boot::net_boot_fn_02bcc0(buffer, 0, 0, 0)
    }
    #[inline(always)]
    pub fn tape_directory_find(name: u32, buffer: u32, directory: u32) -> u32 {
        crate::net_boot::net_boot_fn_02bd60(name, buffer, directory, 0)
    }
}

#[cfg(all(test, not(target_arch = "mips")))]
mod sim {
    use crate::config_tree_core::ext::{r8, w8, with, World};
    use crate::rt::Global;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// What a scripted service does: its name, the arguments, the answer.
    pub type Hook = Box<dyn FnMut(&str, &[u32]) -> u32>;

    use crate::arcs_loader_regs::{SIM_BUFFER_BASE as BUFFER_BASE, SIM_FRAME_BASE as FRAME_BASE};

    thread_local! {
        static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
        static BUFFERS: RefCell<(HashMap<usize, u32>, u32)> = RefCell::new((HashMap::new(), BUFFER_BASE));
        static DEPTH: RefCell<u32> = const { RefCell::new(0) };
        static LEVELS: RefCell<(u32, u32)> = const { RefCell::new((0, 0)) };
    }

    /// DEBUG and VERBOSE as the test sees them; the real ones are process-wide and other tests set them.
    pub fn set_levels(debug: Option<u32>, verbose: Option<u32>) {
        LEVELS.with(|l| {
            let mut l = l.borrow_mut();
            *l = (debug.unwrap_or(l.0), verbose.unwrap_or(l.1));
        });
    }

    pub fn set_hook(h: Hook) {
        HOOK.with(|x| *x.borrow_mut() = Some(h));
    }

    /// Forget the buffers' addresses and every level of nesting; for the start of a test.
    pub fn reset_loader() {
        BUFFERS.with(|b| *b.borrow_mut() = (HashMap::new(), BUFFER_BASE));
        DEPTH.with(|d| *d.borrow_mut() = 0);
        LEVELS.with(|l| *l.borrow_mut() = (0, 0));
        HOOK.with(|x| *x.borrow_mut() = None);
    }

    pub fn svc(name: &str, args: &[u32]) -> u32 {
        let mut hook = HOOK.with(|h| h.borrow_mut().take()).expect("no hook set");
        let r = hook(name, args);
        HOOK.with(|h| *h.borrow_mut() = Some(hook));
        r
    }

    pub fn static_buffer<T>(buffer: &'static Global<T>) -> u32 {
        let key = buffer.as_ptr() as usize;
        BUFFERS.with(|b| {
            let mut b = b.borrow_mut();
            if let Some(a) = b.0.get(&key) {
                return *a;
            }
            let a = b.1;
            b.1 += (core::mem::size_of::<T>() as u32 + 0xff) & !0xff;
            b.0.insert(key, a);
            a
        })
    }

    pub fn frame<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
        let depth = DEPTH.with(|d| {
            let n = *d.borrow();
            *d.borrow_mut() = n + 1;
            n
        });
        let base = FRAME_BASE + depth * 0x4000;
        for i in 0..N as u32 {
            crate::config_tree_core::ext::w32(base + 4 * i, 0);
        }
        let r = f(base);
        DEPTH.with(|d| *d.borrow_mut() = depth);
        r
    }

    pub fn debug_level() -> u32 {
        LEVELS.with(|l| l.borrow().0)
    }
    pub fn verbose_level() -> u32 {
        LEVELS.with(|l| l.borrow().1)
    }
    pub fn env_table() -> u32 {
        svc("env_table", &[])
    }

    fn cstr(a: u32) -> Vec<u8> {
        let mut v = Vec::new();
        while r8(a + v.len() as u32) != 0 {
            v.push(r8(a + v.len() as u32) as u8);
        }
        v
    }

    pub fn sign_extend_32_to_64(v: u32, out: u32) {
        use crate::config_tree_core::ext::w32;
        w32(out, if (v as i32) < 0 { u32::MAX } else { 0 });
        w32(out + 4, v);
    }
    pub fn strncat(dst: u32, src: u32, n: u32) {
        let end = dst + cstr(dst).len() as u32;
        let mut i = 0;
        while i < n && r8(src + i) != 0 {
            w8(end + i, r8(src + i));
            i += 1;
        }
        w8(end + i, 0);
    }
    pub fn strrchr(s: u32, c: u32) -> u32 {
        let text = cstr(s);
        if c & 0xff == 0 {
            return s + text.len() as u32;
        }
        text.iter().rposition(|b| u32::from(*b) == c & 0xff).map_or(0, |i| s + i as u32)
    }
    pub fn strcasecmp(a: u32, b: u32) -> i32 {
        let (x, y) = (cstr(a).to_ascii_lowercase(), cstr(b).to_ascii_lowercase());
        match x.cmp(&y) {
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Greater => 1,
        }
    }

    /// `%d`, `%+d`, `%x` and `%s`, the conversions the loader messages use.
    pub fn format_c(fmt: &[u8], args: &[u32]) -> Vec<u8> {
        let (mut out, mut args, mut i) = (Vec::new(), args.iter(), 0);
        while i < fmt.len() && fmt[i] != 0 {
            if fmt[i] != b'%' {
                out.push(fmt[i]);
                i += 1;
                continue;
            }
            let v = *args.next().expect("printf: too few arguments");
            i += 1;
            let plus = fmt[i] == b'+';
            if plus {
                i += 1;
            }
            match fmt[i] {
                b'd' => {
                    if plus && (v as i32) >= 0 {
                        out.push(b'+');
                    }
                    out.extend((v as i32).to_string().bytes())
                }
                b'x' => out.extend(format!("{v:x}").bytes()),
                _ => out.extend(cstr(v)),
            }
            i += 1;
        }
        out
    }
    fn log_print(text: Vec<u8>) {
        let hex: String = text.iter().map(|b| format!("{b:02x}")).collect();
        with(|w: &mut World| w.log.push(format!("printf {hex}")));
    }
    pub fn putchar(c: u32) {
        log_print(vec![c as u8]);
    }
    pub fn printf_args(fmt: u32, args: &[u32; 3]) {
        log_print(format_c(&cstr(fmt), args));
    }

    pub fn open(path: u32, mode: u32, out: u32) -> u32 {
        svc("Open", &[path, mode, out])
    }
    pub fn read(fd: u32, buf: u32, count: u32, out: u32) -> u32 {
        svc("Read", &[fd, buf, count, out])
    }
    pub fn seek(fd: u32, pos: u32, mode: u32) -> u32 {
        svc("Seek", &[fd, pos, mode])
    }
    pub fn close(fd: u32) {
        svc("Close", &[fd]);
    }
    pub fn idle_poll() {
        svc("idle_poll", &[]);
    }
    pub fn close_stale_descriptors() {
        svc("close_stale_descriptors", &[]);
    }
    pub fn alloc_io_buffers() -> u32 {
        svc("alloc_io_buffers", &[])
    }
    pub fn free_io_buffer(buffer: u32) {
        svc("free_io_buffer", &[buffer]);
    }
    pub fn set_restart_flags(mask: u32) {
        svc("set_restart_flags", &[mask]);
    }
    pub fn flush_all_caches() {
        svc("flush_all_caches", &[]);
    }
    pub fn split_descriptor_type(addr: u32, pages: u32, ty: u32) -> u32 {
        svc("split_descriptor_type", &[addr, pages, ty])
    }
    pub fn free_descriptor_range(page: u32, pages: u32) -> u32 {
        svc("free_descriptor_range", &[page, pages])
    }
    pub fn strtab_init(t: u32) {
        svc("strtab_init", &[t]);
    }
    pub fn strtab_get_entry(name: u32, t: u32) -> u32 {
        svc("strtab_get_entry", &[name, t])
    }
    pub fn strtab_delete(s: u32, t: u32) -> u32 {
        svc("strtab_delete", &[s, t])
    }
    pub fn strtab_add(name: u32, value: u32, t: u32) -> u32 {
        svc("strtab_add", &[name, value, t])
    }
    pub fn strtab_delete_by_name(s: u32, index: u32, t: u32) -> u32 {
        svc("strtab_delete_by_name", &[s, index, t])
    }
    pub fn free_memory_descriptor() -> u32 {
        svc("free_memory_descriptor", &[])
    }
    pub fn fits_free_memory(base: u32, size: u32) -> u32 {
        svc("fits_free_memory", &[base, size])
    }
    pub fn path_variable_list(path: u32) -> u32 {
        svc("path_variable_list", &[path])
    }
    pub fn split_path_list(list: u32, table: u32) -> u32 {
        svc("split_path_list", &[list, table])
    }
    pub fn range_unusable(start: u32, size: u32) -> u32 {
        svc("range_unusable", &[start, size])
    }
    pub fn default_path_variable() -> u32 {
        svc("default_path_variable", &[])
    }
    pub fn run_program(argc: u32, argv: u32, envp: u32, entry: u32, stack: u32) -> u32 {
        svc("run_program", &[argc, argv, envp, entry, stack])
    }
    pub fn prompt_retry(a: u32, b: u32, c: u32) -> u32 {
        svc("prompt_retry", &[a, b, c])
    }
    pub fn error_text(code: u32) -> u32 {
        svc("error_text", &[code])
    }
    pub fn swap16(v: u32) -> u32 {
        u32::from((v as u16).swap_bytes())
    }
    pub fn swap32(v: u32) -> u32 {
        v.swap_bytes()
    }
    pub fn swap_words(at: u32, n: u32) {
        use crate::config_tree_core::ext::{r32, w32};
        for i in 0..n {
            w32(at + 4 * i, r32(at + 4 * i).swap_bytes());
        }
    }
    pub fn swap_halfwords(at: u32, n: u32) {
        use crate::config_tree_core::ext::{r16, w16};
        for i in 0..n {
            w16(at + 2 * i, u32::from((r16(at + 2 * i) as u16).swap_bytes()));
        }
    }
    pub fn load_elf32(path: u32, fd: u32, out: u32, header: u32) -> u32 {
        svc("load_elf32", &[path, fd, out, header])
    }
    pub fn load_elf64(path: u32, fd: u32, out: u32, header: u32) -> u32 {
        svc("load_elf64", &[path, fd, out, header])
    }
    pub fn reloc_load(fd: u32, base: u32, data: u32, header: u32, error: u32) -> u32 {
        svc("reloc_load", &[fd, base, data, header, error])
    }
    pub fn tape_directory_check(buffer: u32) -> u32 {
        svc("tape_directory_check", &[buffer])
    }
    pub fn tape_directory_find(name: u32, buffer: u32, directory: u32) -> u32 {
        svc("tape_directory_find", &[name, buffer, directory])
    }
}
