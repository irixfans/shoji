//! PROM functions called by name. Each binds to SGI's address symbol `fn_<offset>` that `build.rs`
//! defines, so a call lands where SGI's code is entered (the differential harness hooks it there); the name is
//! the one in subsystems.tsv.

use core::ffi::VaList;

type Putc = unsafe extern "C" fn(u64, u64);

unsafe extern "C" {
    #[link_name = "fn_02788"]
    pub fn report_exception(code: u64, text: u64) -> !;
    #[link_name = "fn_03070"]
    pub fn secondary_cache_size() -> u64;
    #[link_name = "fn_03090"]
    pub fn primary_icache_size() -> u64;
    #[link_name = "fn_030b4"]
    pub fn primary_dcache_size() -> u64;
    #[link_name = "fn_03470"]
    pub fn icache_clear();
    #[link_name = "fn_034ec"]
    pub fn clear_primary_dcache();
    #[link_name = "fn_0356c"]
    pub fn clear_secondary_cache();
    #[link_name = "fn_035f4"]
    pub fn test_secondary_cache();
    #[link_name = "fn_03aac"]
    pub fn invalidate_secondary_cache() -> u64;
    #[link_name = "fn_03c40"]
    pub fn cache_read_i_line(addr: u64, buf: u64) -> u64;
    #[link_name = "fn_03c88"]
    pub fn cache_read_d_line(addr: u64, buf: u64) -> u64;
    #[link_name = "fn_03cd4"]
    pub fn cache_read_s_line(addr: u64, tag: *mut u64, flag: u64, data: u64) -> u64;
    #[link_name = "fn_03df4"]
    pub fn cache_set_tag(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_03e04"]
    pub fn set_taglo_entry(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    #[link_name = "fn_03ebc"]
    pub fn block_byte_sum(p: u64) -> u64;
    #[link_name = "fn_03f58"]
    pub fn read_prid() -> u64;
    #[link_name = "fn_03f74"]
    pub fn set_f0(v: u64) -> u64;
    #[link_name = "fn_03f80"]
    pub fn get_f0() -> u64;
    #[link_name = "fn_03f8c"]
    pub fn set_f3(v: u64);
    #[link_name = "fn_03f98"]
    pub fn get_f3() -> u64;
    #[link_name = "fn_03fa4"]
    pub fn set_f0_bit16(v: u64) -> u64;
    #[link_name = "fn_03fd0"]
    pub fn diagnostics_enabled() -> u64;
    #[link_name = "fn_03fe0"]
    pub fn set_f4(a0: u64);
    /// 0x03fec: the console UART's address, which the PROM keeps in a floating-point register.
    #[link_name = "fn_03fec"]
    pub fn get_f4() -> u64;
    #[link_name = "fn_04004"]
    pub fn set_f5(a: u64);
    #[link_name = "fn_04010"]
    pub fn get_f5() -> u64;
    #[link_name = "fn_04024"]
    pub fn get_sp() -> u64;
    #[link_name = "fn_0411c"]
    pub fn read_cp0_register(a0: u64) -> u64;
    #[link_name = "fn_04244"]
    pub fn write_cp0_register(reg: u64, v: u64) -> u64;
    #[link_name = "fn_0436c"]
    pub fn read_fpr(n: u64) -> u64;
    #[link_name = "fn_04494"]
    pub fn set_fp_by_index(n: u64, v: u64) -> u64;
    #[link_name = "fn_045bc"]
    pub fn spin_delay(n: u64) -> u64;
    #[link_name = "fn_045d4"]
    pub fn barrier();
    #[link_name = "fn_045f8"]
    pub fn jump_to_program(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> u64;
    #[link_name = "fn_046d4"]
    pub fn save_callee_regs(buf: u64);
    #[link_name = "fn_04700"]
    pub fn load_callee_regs(buf: u64);
    #[link_name = "fn_05340"]
    pub fn fatal_reset_entry(a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_05464"]
    pub fn enter_pod_on_new_stack(v: u64) -> u64;
    #[link_name = "fn_054d8"]
    pub fn dump_parked_regs(buf: u64);
    #[link_name = "fn_05598"]
    pub fn call_with_gp(a0: u64, a1: u64, a2: u64, a3: u64, f: u64, gp: u64) -> u64;
    #[link_name = "fn_055d0"]
    pub fn fill_blocks(start: u64, end: u64, odd: u64, even: u64, plain: u64);
    #[link_name = "fn_05668"]
    pub fn copy_blocks(a0: u64, a1: u64, a2: u64);
    #[link_name = "fn_056e0"]
    pub fn compare_blocks(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    #[link_name = "fn_057f0"]
    pub fn write_tlb_entry(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64);
    #[link_name = "fn_05840"]
    pub fn tlb_entry_hi(index: u64) -> u64;
    #[link_name = "fn_05884"]
    pub fn tlb_entry_lo(index: u64, odd: u64) -> u64;
    #[link_name = "fn_058e0"]
    pub fn invalidate_tlb();
    #[link_name = "fn_059a0"]
    pub fn enter_uncached_a();
    #[link_name = "fn_05a1c"]
    pub fn enter_uncached_b();
    #[link_name = "fn_05a98"]
    pub fn enter_uncached_node(a: u64);
    #[link_name = "fn_05b30"]
    pub fn uncached_if_asid1(op: u64) -> u64;
    #[link_name = "fn_05b54"]
    pub fn nic_transfer64();
    #[link_name = "fn_05bc8"]
    pub fn nic_transfer();
    #[link_name = "fn_05c10"]
    pub fn flash_check_programmable(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    #[link_name = "fn_05ea8"]
    pub fn config_flag_slot_check(node: u64) -> u64;
    #[link_name = "fn_05ef8"]
    pub fn clear_slice_pend_level();
    #[link_name = "fn_05f40"]
    pub fn slice_pair_wait(a0: u64);
    #[link_name = "fn_0611c"]
    pub fn unsupported_c(rec: u64, a: u64, b: u64, c: u64) -> i64;
    #[link_name = "fn_06124"]
    pub fn report_address(v: u64, buf: *mut u8);
    #[link_name = "fn_06220"]
    pub fn put_padded_string(putc: Putc, arg: u64, s: *const u8, width: i64, prec: i64, pad: u64);
    #[link_name = "fn_063ac"]
    pub fn utoa_base(dst: *mut u8, value: u64, base: u64, min_digits: u64);
    #[link_name = "fn_06430"]
    pub fn itoa_base(buf: *mut u8, v: i64, base: u64, flag: u64);
    #[link_name = "fn_06464"]
    pub fn processor_index() -> u64;
    #[link_name = "fn_06598"]
    pub fn ring_get_06598(a0: u64) -> u64;
    #[link_name = "fn_06600"]
    pub fn clear_three_records(base: u64, unused: u64);
    #[link_name = "fn_06790"]
    pub fn port_widget_code(i: u64) -> i64;
    #[link_name = "fn_06aa0"]
    pub fn dump_part(a0: u64, a1: u64);
    #[link_name = "fn_06d70"]
    pub fn class_entry(code: u64) -> u64;
    #[link_name = "fn_06e3c"]
    pub fn dump_mask(a0: u64);
    #[link_name = "fn_070a4"]
    pub fn print_hub_io_registers(a0: u64, a1: u64, a2: u64);
    #[link_name = "fn_075d0"]
    pub fn print_hub_memory_registers(a0: u64);
    #[link_name = "fn_07d6c"]
    pub fn print_hub_error_interrupt_registers(a0: u64);
    #[link_name = "fn_080e4"]
    pub fn dump_record(a: u64, b: u64, c: u64);
    #[link_name = "fn_0817c"]
    pub fn dump_word(a: u64, b: u64, c: u64);
    #[link_name = "fn_0845c"]
    pub fn dump_entries(rec: u64, ctx: u64);
    #[link_name = "fn_0857c"]
    pub fn print_router_errors(rec: u64, ctx: u64);
    #[link_name = "fn_08868"]
    pub fn print_node_slot_line(rec: u64, ctx: u64);
    #[link_name = "fn_08998"]
    pub fn print_node_components(rec: u64, ctx: u64);
    #[link_name = "fn_08b28"]
    pub fn drain_log(a: u64, b: u64) -> u64;
    #[link_name = "fn_08c5c"]
    pub fn log_message_at_level(level: u64, fmt: u64, ...) -> u64;
    #[link_name = "fn_08ff0"]
    pub fn read_hub_record(a: u64, b: u64, c: u64);
    #[link_name = "fn_09124"]
    pub fn board_class(a: u64, b: u64) -> i64;
    #[link_name = "fn_091a8"]
    pub fn refresh_samples(sub: u64);
    #[link_name = "fn_09310"]
    pub fn hub_blocks_refresh(nasid: u64, blk: u64, ctx: u64) -> u64;
    #[link_name = "fn_09418"]
    pub fn refresh_sample(sub: u64);
    #[link_name = "fn_0947c"]
    pub fn walk_type4(node: u64, rec: u64, ctx: u64);
    #[link_name = "fn_09578"]
    pub fn walk_type5(node: u64, rec: u64, ctx: u64);
    #[link_name = "fn_09680"]
    pub fn walk_hub_blocks(node: u64, rec: u64, ctx: u64);
    #[link_name = "fn_097ec"]
    pub fn lock_release(dev: u64, word: u64);
    #[link_name = "fn_09800"]
    pub fn hub_node_id() -> u64;
    #[link_name = "fn_09824"]
    pub fn lock_acquire(dev: u64, verbose: u64, name: u64) -> u64;
    #[link_name = "fn_0992c"]
    pub fn parse_diag_options(dev: u64, args: u64, req: *mut u32, node: *mut u16, port: *mut u8, extra: *mut u32) -> u64;
    #[link_name = "fn_09c4c"]
    pub fn verify_flash(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    #[link_name = "fn_09e64"]
    pub fn program_flash(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    #[link_name = "fn_0a164"]
    pub fn poll_flash(ctx: u64, index: u64, want: u64) -> i64;
    #[link_name = "fn_0a394"]
    pub fn flash_check_erased(ctx: u64, i: u64) -> i64;
    #[link_name = "fn_0a4ec"]
    pub fn erase_sector(ctx: u64, lo: u64, hi: u64) -> u64;
    #[link_name = "fn_0a588"]
    pub fn promlog_read_header(ctx: u64, x: u64, buf: u64) -> i64;
    #[link_name = "fn_0a5fc"]
    pub fn flip_and_swap_pairs(ctx: u64);
    #[link_name = "fn_0a630"]
    pub fn check_window_offset(ctx: u64, i: u64, buf: *mut u32) -> i64;
    #[link_name = "fn_0a6a4"]
    pub fn set_window_bases(ctx: u64);
    #[link_name = "fn_0a6dc"]
    pub fn flash_write(ctx: u64, index: u64, value: u64);
    #[link_name = "fn_0a888"]
    pub fn identify_flash(ctx: u64, id_a: u64, id_b: u64) -> i64;
    #[link_name = "fn_0ab68"]
    pub fn promlog_start(ctx: u64, a1: u64) -> i64;
    #[link_name = "fn_0adac"]
    pub fn flash_reset(ctx: u64) -> u64;
    #[link_name = "fn_0adcc"]
    pub fn format_at_cursor(buf: u64, fmt: u64, va: u64);
    #[link_name = "fn_0ae1c"]
    pub fn print_bank_percent(ctx: u64, i: u64, a2: u64, a3: u64);
    #[link_name = "fn_0b034"]
    pub fn print_slot_percent(rec: u64, i: u64, a2: u64, a3: u64);
    #[link_name = "fn_0b19c"]
    pub fn print_hub_percent(rec: u64, i: u64, a2: u64, a3: u64);
    #[link_name = "fn_0b460"]
    pub fn print_cpu_percent(rec: u64, i: u64, a2: u64, a3: u64);
    #[link_name = "fn_0b53c"]
    pub fn find_record_by_key(code: u64, a: u64, b: u64) -> u64;
    #[link_name = "fn_0b598"]
    pub fn print_link_error_bits(slot: u64);
    #[link_name = "fn_0bb0c"]
    pub fn sort_slot_records();
    #[link_name = "fn_0bc28"]
    pub fn print_fault_analysis(a: u64) -> u64;
    #[link_name = "fn_0bf00"]
    pub fn records_equal(slot: u64, key: u64) -> u64;
    #[link_name = "fn_0bf60"]
    pub fn slot_replace(key: u64) -> u64;
    #[link_name = "fn_0c01c"]
    pub fn slot_highest(rec: u64) -> u64;
    #[link_name = "fn_0c0ac"]
    pub fn check_entry_list(p: u64) -> u64;
    #[link_name = "fn_0c13c"]
    pub fn evaluate_postfix_list(p: u64) -> u64;
    #[link_name = "fn_0c278"]
    pub fn pair_check(arg: u64) -> u64;
    #[link_name = "fn_0c318"]
    pub fn mask_is_valid(v: u64) -> u64;
    #[link_name = "fn_0c3c8"]
    pub fn find_node_entry(key: u64, out0: *mut u64, out1: *mut u64) -> u64;
    #[link_name = "fn_0c4dc"]
    pub fn set_limit_bytes(x: u64) -> u64;
    #[link_name = "fn_0c680"]
    pub fn log_or_raise(rec: u64) -> u64;
    #[link_name = "fn_0c7f8"]
    pub fn log_limits(rec: u64) -> u64;
    #[link_name = "fn_0c9d0"]
    pub fn log_limit_bytes(rec: u64) -> u64;
    #[link_name = "fn_0cd64"]
    pub fn log_or_clamp_limits(rec: u64) -> u64;
    #[link_name = "fn_0d4b0"]
    pub fn node_record_word(node: u64) -> u64;
    #[link_name = "fn_0d540"]
    pub fn check_window(a: u64, b: u64) -> i64;
    #[link_name = "fn_0d634"]
    pub fn two_window_verdict(a: u64, b: u64, c: u64, d: u64) -> i64;
    #[link_name = "fn_0d70c"]
    pub fn log_six(rec: u64) -> u64;
    #[link_name = "fn_0d8e8"]
    pub fn log_slot_records(rec: u64) -> u64;
    #[link_name = "fn_0dc20"]
    pub fn log_or_raise_side_bytes(key: u64, a1: u64, rec: u64) -> u64;
    #[link_name = "fn_0dfb0"]
    pub fn read_variable_value(key: u64, off: u64, out: u64, name: u64) -> u64;
    #[link_name = "fn_0e0e4"]
    pub fn dispatch_tag(x: u64, p: u64, rec: u64) -> u64;
    #[link_name = "fn_0e2b0"]
    pub fn unsupported_d_0e2b0(x: u64, out: u64) -> i64;
    #[link_name = "fn_0e2b8"]
    pub fn read_board_text(board: u64, out: u64) -> u64;
    #[link_name = "fn_0e49c"]
    pub fn slot_entries_pass(i: u64) -> u64;
    #[link_name = "fn_0e530"]
    pub fn bind_entry_settings(x: u64, p: u64, rec: u64) -> u64;
    #[link_name = "fn_0eb00"]
    pub fn apply_slot_settings(x: u64, p: u64, rec: u64) -> u64;
    #[link_name = "fn_0f14c"]
    pub fn board_record_address(key: u64) -> u64;
    #[link_name = "fn_0f1bc"]
    pub fn board_record_address_typed(key: u64) -> u64;
    #[link_name = "fn_0f210"]
    pub fn advance_board_cursor(key: u64, cursor: u64) -> u64;
    #[link_name = "fn_0f284"]
    pub fn dispatch_board_entries(a: u64, req: u64) -> u64;
    #[link_name = "fn_0f3b4"]
    pub fn apply_node_board_settings(node: u64, req: u64);
    #[link_name = "fn_0f594"]
    pub fn store_record(req: u64) -> u64;
    #[link_name = "fn_0f688"]
    pub fn bind_node_board_pointers(node: u64) -> u64;
    #[link_name = "fn_0fc40"]
    pub fn format_error_line(buf: u64, word: u64, count: u64, parity: u64) -> u64;
    #[link_name = "fn_0fd70"]
    pub fn format_error_line_alt(buf: u64, word: u64, count: u64, parity: u64) -> u64;
    #[link_name = "fn_0fea4"]
    pub fn print_fixed_text();
    #[link_name = "fn_0fed8"]
    pub fn verify_series(start: u64, end: u64, pat: u64, step: u64, mask: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_10234"]
    pub fn fill_series(start: u64, end: u64, pat: u64, step: u64, bits: u64, rec: u64) -> i64;
    #[link_name = "fn_103c0"]
    pub fn verify_alternating(start: u64, end: u64, even: u64, odd: u64, mask: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_1088c"]
    pub fn fill_alternating(start: u64, end: u64, even: u64, odd: u64, bits: u64, rec: u64) -> i64;
    #[link_name = "fn_10a34"]
    pub fn ram_pattern_test(start: u64, end: u64, a: u64, b: u64, mask: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_10d78"]
    pub fn test_directory(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_112c4"]
    pub fn walk_error_nodes(a: u64, b: u64, ctx: u64) -> u64;
    #[link_name = "fn_114fc"]
    pub fn walk_error_nodes_quiet(ctx: u64) -> u64;
    #[link_name = "fn_116c0"]
    pub fn run_both_modes(a: u64) -> u64;
    #[link_name = "fn_1173c"]
    pub fn fill_record_ones(rec: u64) -> u64;
    #[link_name = "fn_11760"]
    pub fn reset_fru_records() -> u64;
    #[link_name = "fn_117e8"]
    pub fn print_by_mode(fmt: u64, ...) -> u64;
    #[link_name = "fn_11910"]
    pub fn probe_node_chain(node: u64, req: u64) -> u64;
    #[link_name = "fn_11b84"]
    pub fn print_banner_both_modes() -> u64;
    #[link_name = "fn_11c50"]
    pub fn walk_error_nodes_printf(a: u64, b: u64) -> u64;
    #[link_name = "fn_11c94"]
    pub fn walk_error_nodes_quiet_printf();
    #[link_name = "fn_11cd8"]
    pub fn dump_node_records(node: u64, ctx: u64) -> u64;
    #[link_name = "fn_11f04"]
    pub fn dump_node_records_quiet(node: u64, ctx: u64);
    #[link_name = "fn_1240c"]
    pub fn find_entry_backwards(ctx: u64, kind: u64) -> i64;
    #[link_name = "fn_1257c"]
    pub fn rewind_log(ctx: u64) -> i64;
    #[link_name = "fn_127dc"]
    pub fn record_mode(ctx: u64) -> i64;
    #[link_name = "fn_12820"]
    pub fn find_record(ctx: u64, kind: u64) -> i64;
    #[link_name = "fn_12b14"]
    pub fn fetch_header(a0: u64) -> i64;
    #[link_name = "fn_12c94"]
    pub fn compact_prom_log(ctx: u64) -> i64;
    #[link_name = "fn_12ec8"]
    pub fn make_room_in_log(ctx: u64, name: u64, value: u64) -> i64;
    #[link_name = "fn_13010"]
    pub fn delete_prom_log_entry(ctx: u64) -> i64;
    #[link_name = "fn_130c0"]
    pub fn write_log_entry(ctx: u64, name: u64, value: u64, kind: u64, write: u64) -> i64;
    #[link_name = "fn_132e8"]
    pub fn set_log_variable(ctx: u64, name: u64, value: u64) -> i64;
    #[link_name = "fn_13434"]
    pub fn write_prom_log(ctx: u64, name: u64, value: u64) -> i64;
    #[link_name = "fn_1349c"]
    pub fn poll_object_until_ready(wait: u64) -> u64;
    #[link_name = "fn_13b7c"]
    pub fn set_status_and_call(a: u64) -> u64;
    #[link_name = "fn_13e58"]
    pub fn dir_std_dump(sel: i64, addr: u64, len: u64) -> i64;
    #[link_name = "fn_14078"]
    pub fn dir_premium_dump(sel: i64, addr: u64, len: u64) -> i64;
    #[link_name = "fn_14244"]
    pub fn print_help_lines() -> u64;
    #[link_name = "fn_14574"]
    pub fn format_decoded_line(buf: u64, flag: u64, word: u64, more: u64) -> u64;
    #[link_name = "fn_147c8"]
    pub fn print_directory_line(flag: u64, addr: u64, word: u64, more: u64) -> u64;
    #[link_name = "fn_14a18"]
    pub fn find_mismatch(a: u64, b: u64, n: u64) -> i64;
    #[link_name = "fn_14c2c"]
    pub fn hub_block_write(dev: u64, node: u64, a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_14ed0"]
    pub fn hub_block_read(dev: u64, node: u64, a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_1517c"]
    pub fn router_ports(ctx: u64) -> u64;
    #[link_name = "fn_157d4"]
    pub fn set_node_word_ones(a0: u64);
    #[link_name = "fn_157fc"]
    pub fn read_widget_id(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_158dc"]
    pub fn print_bridge_errors(a: u64, b: u64);
    #[link_name = "fn_15be8"]
    pub fn widget_regs_record(a: u64, b: u64, c: u64, d: u64);
    #[link_name = "fn_16194"]
    pub fn read_log_entry(ctx: u64, name: u64, value: u64) -> i64;
    #[link_name = "fn_16320"]
    pub fn find_log_entry(ctx: u64, name: u64, kind: u64) -> i64;
    #[link_name = "fn_1642c"]
    pub fn locate_record(ctx: u64, a1: u64) -> i64;
    #[link_name = "fn_164c4"]
    pub fn promlog_error_text(code: u64) -> u64;
    #[link_name = "fn_16680"]
    pub fn read_entry(ctx: u64, name: u64, buf: u64, flags: u64) -> i64;
    #[link_name = "fn_169d4"]
    pub fn lookup_symbol_distance(a0: u64, out: u64) -> u64;
    #[link_name = "fn_16a34"]
    pub fn table_entry_a(i: u64) -> u64;
    #[link_name = "fn_16a6c"]
    pub fn table_entry_b(i: u64) -> u64;
    #[link_name = "fn_16aa4"]
    pub fn note_and_lookup(reg: u64, flag: u64, count: u64, list: u64) -> u64;
    #[link_name = "fn_16b3c"]
    pub fn print_hex_word(x: u64);
    #[link_name = "fn_16b98"]
    pub fn load_word(p: u64) -> u64;
    #[link_name = "fn_16ba0"]
    pub fn format_symbol_offset(addr: u64, buf: u64, bare: u64) -> u64;
    #[link_name = "fn_16c74"]
    pub fn disassemble_instruction(addr: u64, flag: u64, cont: u64) -> u64;
    #[link_name = "fn_18580"]
    pub fn disassemble_one(addr: u64) -> u64;
    #[link_name = "fn_185a0"]
    pub fn find_symbol_record(rec: u64) -> i64;
    #[link_name = "fn_18a18"]
    pub fn i2c_error_text(code: u64) -> u64;
    #[link_name = "fn_18a50"]
    pub fn i2c_text_none() -> u64;
    #[link_name = "fn_18a5c"]
    pub fn i2c_text_init() -> u64;
    #[link_name = "fn_18a68"]
    pub fn i2c_text_state() -> u64;
    #[link_name = "fn_18a74"]
    pub fn i2c_text_no_ack() -> u64;
    #[link_name = "fn_18a80"]
    pub fn i2c_text_busy() -> u64;
    #[link_name = "fn_18a8c"]
    pub fn i2c_text_addr_send_timeout() -> u64;
    #[link_name = "fn_18a98"]
    pub fn i2c_text_data_send_timeout() -> u64;
    #[link_name = "fn_18aa4"]
    pub fn i2c_text_addr_receive_timeout() -> u64;
    #[link_name = "fn_18ab0"]
    pub fn i2c_text_data_receive_timeout() -> u64;
    #[link_name = "fn_18abc"]
    pub fn i2c_text_no_message() -> u64;
    #[link_name = "fn_18ac8"]
    pub fn nic_write_bit(port: u64, bit: u64) -> i64;
    #[link_name = "fn_18b08"]
    pub fn nic_search_next(port: u64) -> i64;
    #[link_name = "fn_18cec"]
    pub fn read_id_block(a0: u64, a1: u64) -> i64;
    #[link_name = "fn_18dcc"]
    pub fn write_device_byte(a0: u64, a1: u64) -> i64;
    #[link_name = "fn_18e78"]
    pub fn port_bit5(base: u64, n: u64) -> u64;
    #[link_name = "fn_18eb4"]
    pub fn flush_slot(a0: u64, a1: u64);
    #[link_name = "fn_18f44"]
    pub fn has_peer(a0: u64) -> u64;
    #[link_name = "fn_18ff4"]
    pub fn collect_peers(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_190b8"]
    pub fn chain_boards(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_1957c"]
    pub fn read_id_string(a0: u64, a1: u64) -> i64;
    #[link_name = "fn_195c8"]
    pub fn write_name(a0: u64, a1: u64) -> i64;
    #[link_name = "fn_19724"]
    pub fn write_two_bytes(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_19878"]
    pub fn print_bits(a0: u64) -> u64;
    #[link_name = "fn_1a2d0"]
    pub fn ring_get_1a2d0(a0: u64) -> u64;
    #[link_name = "fn_1a35c"]
    pub fn read_line_step(a0: u64) -> i64;
    #[link_name = "fn_1a4fc"]
    pub fn ring_ready(a0: u64) -> u64;
    #[link_name = "fn_1a554"]
    pub fn ring_string_available(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_1a578"]
    pub fn console_ready() -> u64;
    #[link_name = "fn_1a59c"]
    pub fn flush_current_ring() -> u64;
    #[link_name = "fn_1a5c0"]
    pub fn console_putc(a0: u64) -> u64;
    #[link_name = "fn_1a5f0"]
    pub fn console_get() -> u64;
    #[link_name = "fn_1a614"]
    pub fn l1_console_loop() -> u64;
    #[link_name = "fn_1a7f4"]
    pub fn table_word(a0: u64) -> u64;
    #[link_name = "fn_1a828"]
    pub fn flag_string(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_1a890"]
    pub fn spool_entry(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_1a948"]
    pub fn spool_dump(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_1acec"]
    pub fn nic_read_bit(port: u64) -> i64;
    #[link_name = "fn_1ad18"]
    pub fn nic_reset(st: u64) -> i64;
    #[link_name = "fn_1b180"]
    pub fn nic_describe(reader: u64, out: u64) -> u64;
    #[link_name = "fn_1b444"]
    pub fn print_config_fields(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_1b600"]
    pub fn print_config(a0: u64) -> u64;
    #[link_name = "fn_1b80c"]
    pub fn nic_read_pages(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64) -> u64;
    #[link_name = "fn_1bb4c"]
    pub fn take_largest(list: u64) -> u64;
    #[link_name = "fn_1bc5c"]
    pub fn open_promlog(ctx: u64, nasid: u64, flags: u64) -> i64;
    #[link_name = "fn_1be24"]
    pub fn program_and_verify(ctx: u64, off: u64, src: u64, len: u64) -> i64;
    /// Callers pass 2 to 3 arguments; the callee's own count is not established.
    #[link_name = "fn_1be78"]
    pub fn erase_blocks(ctx: u64, a: u64, ...) -> i64;
    #[link_name = "fn_1c09c"]
    pub fn flash_error_text(a0: u64) -> u64;
    #[link_name = "fn_1c12c"]
    pub fn prompt_cache_size(v: u64) -> u64;
    #[link_name = "fn_1c294"]
    pub fn parse_micros(s: u64) -> u64;
    #[link_name = "fn_1c32c"]
    pub fn run_parked_contexts(a0: u64);
    #[link_name = "fn_1c36c"]
    pub fn park_and_start(a0: u64, a1: u64, a2: u64, a3: u64);
    #[link_name = "fn_1c3f8"]
    pub fn clear_word(p: u64);
    #[link_name = "fn_1c400"]
    pub fn update_remote_prom(owner: u64, args: u64) -> u64;
    #[link_name = "fn_1c7c4"]
    pub fn record_checksum_delta(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_1c838"]
    pub fn node_record_nibble(node: u64, rec: u64) -> i64;
    #[link_name = "fn_1c8d0"]
    pub fn edit_node_settings(node: u64, rec: u64, edit: u64) -> i64;
    #[link_name = "fn_1d2ac"]
    pub fn test_remote_access(node: u64) -> u64;
    #[link_name = "fn_1d8c8"]
    pub fn park_timed_context(list: u64, delay: u64) -> u64;
    #[link_name = "fn_1d984"]
    pub fn reverse_nibbles(x: u64) -> u64;
    #[link_name = "fn_1d9ac"]
    pub fn find_route_path(blk: u64, from: u64, to: u64, hops: u64, path: u64, cnt: u64) -> i64;
    #[link_name = "fn_1dad4"]
    pub fn find_route(blk: u64, from: u64, to: u64, flag: u64) -> i64;
    #[link_name = "fn_1dbe8"]
    pub fn send_node_request(base: u64, a: u64, b: u64, c: u64, d: u64) -> i64;
    #[link_name = "fn_1ddc8"]
    pub fn send_local_request(base: u64, a: u64, b: u64, c: u64) -> i64;
    #[link_name = "fn_1de10"]
    pub fn add_router_dependencies(router: u64, ent: u64, port: u64);
    #[link_name = "fn_1dffc"]
    pub fn walk_topology_links(blk: u64, idx: u64, port: u64, flag: u64) -> u64;
    #[link_name = "fn_1e224"]
    pub fn build_dependency_graph(blk: u64);
    #[link_name = "fn_1e3ec"]
    pub fn set_path_turns(blk: u64, idx: u64, path: u64, key: u64, last_path: u64, last_link: u64);
    #[link_name = "fn_1e7c0"]
    pub fn trace_route(blk: u64, a: u64, b: u64, hub: u64, tbl: u64) -> u64;
    #[link_name = "fn_1ea64"]
    pub fn format_two_values(fmt: u64, v: u64);
    #[link_name = "fn_1ea9c"]
    pub fn step_wrap(p: u64);
    #[link_name = "fn_1eabc"]
    pub fn build_next_hop_table(blk: u64, counts: u64, buf: u64) -> u64;
    #[link_name = "fn_1f00c"]
    pub fn build_adjacency_matrices(blk: u64, a: u64, b: u64, tbl: u64, buf: u64) -> u64;
    #[link_name = "fn_1f5b4"]
    pub fn build_adjacency_matrices_small(blk: u64, a: u64, b: u64, tbl: u64, counts: u64) -> u64;
    #[link_name = "fn_1f820"]
    pub fn store_link_counts(blk: u64, counts: u64) -> u64;
    #[link_name = "fn_1f884"]
    pub fn verify_dependency_graph(blk: u64) -> i64;
    #[link_name = "fn_1f978"]
    pub fn distribute_route_info(blk: u64, buf: u64) -> i64;
    #[link_name = "fn_1fb4c"]
    pub fn assign_routes(blk: u64, buf: u64) -> i64;
    #[link_name = "fn_1fe10"]
    pub fn check_router_halfwords(blk: u64) -> i64;
    #[link_name = "fn_1ff40"]
    pub fn print_value(msg: u64);
    #[link_name = "fn_1ff64"]
    pub fn bump_alloc(size: u64) -> u64;
    #[link_name = "fn_1ffcc"]
    pub fn link_mask(topo: u64, rec: u64) -> u64;
    #[link_name = "fn_20070"]
    pub fn queue_push(q: u64, v: u64) -> u64;
    #[link_name = "fn_200ac"]
    pub fn bit_clear(n: u64, map: u64) -> u64;
    #[link_name = "fn_200fc"]
    pub fn queue_pop(q: u64) -> i64;
    #[link_name = "fn_2013c"]
    pub fn queue_is_empty(q: u64) -> u64;
    #[link_name = "fn_20150"]
    pub fn queue_clear(q: u64);
    #[link_name = "fn_20178"]
    pub fn reset_walk_marks_and_queue(blk: u64, q: u64, idx: u64) -> u64;
    #[link_name = "fn_2026c"]
    pub fn link_records(topo: u64, a: u64, b: u64, c: u64);
    #[link_name = "fn_202b4"]
    pub fn find_matching_router(blk: u64, idx: u64) -> i64;
    #[link_name = "fn_203d8"]
    pub fn compare_link_nibbles(a: u64, b: u64) -> i64;
    #[link_name = "fn_204d4"]
    pub fn assign_meta_ports(blk: u64, hub: u64, ptype: u64, mptype: u64, mdimn: u64) -> i64;
    #[link_name = "fn_20b84"]
    pub fn decode_port_code(code: u64, buf: u64);
    #[link_name = "fn_20ca4"]
    pub fn report_module_configuration_error(blk: u64, idx: u64, mask: u64, msg: u64);
    #[link_name = "fn_20d08"]
    pub fn check_module_links(blk: u64, idx: u64) -> i64;
    #[link_name = "fn_21140"]
    pub fn assign_router_port_types(blk: u64, idx: u64, ports: u64, extra: u64) -> i64;
    #[link_name = "fn_216f8"]
    pub fn read_router_nic(a0: u64, a1: u64) -> i64;
    #[link_name = "fn_217b0"]
    pub fn set_router_port_leds(blk: u64, idx: u64, mask: u64) -> i64;
    #[link_name = "fn_21828"]
    pub fn router_link_vector_diag(mode: u64, blk: u64, idx: u64, port: u64, rec: u64, peer: u64, h: u64) -> u64;
    #[link_name = "fn_21dac"]
    pub fn table_byte_a(ty: u64) -> u64;
    #[link_name = "fn_21de0"]
    pub fn table_byte_b(ty: u64) -> u64;
    #[link_name = "fn_21e14"]
    pub fn append_record(blk: u64, nic: u64) -> i64;
    #[link_name = "fn_21eec"]
    pub fn find_router_index(blk: u64, nic: u64) -> i64;
    #[link_name = "fn_21f44"]
    pub fn cache_router_nic(h: u64, out: u64) -> i64;
    #[link_name = "fn_2216c"]
    pub fn hub_link_vector_diag(mode: u64, blk: u64, idx: u64, port: u64, rec: u64, peer: u64, h: u64) -> i64;
    #[link_name = "fn_228f0"]
    pub fn store_log_entry(log: u64, entry: u64);
    #[link_name = "fn_22984"]
    pub fn discover_router(blk: u64, idx: u64, port: u64, peer: u64, h: u64, chip: u64, mode: u64) -> i64;
    #[link_name = "fn_22dcc"]
    pub fn discover_hub(blk: u64, idx: u64, port: u64, peer: u64, h: u64, chip: u64, mode: u64) -> i64;
    #[link_name = "fn_230fc"]
    pub fn read_chip_id(blk: u64, idx: u64, port: u64, peer: u64, h: u64, out: u64) -> i64;
    #[link_name = "fn_2321c"]
    pub fn ring_take(q: u64, out: u64);
    #[link_name = "fn_23258"]
    pub fn ring_empty(q: u64) -> u64;
    #[link_name = "fn_2326c"]
    pub fn discover_neighbour_chain(rec: u64, buf: u64, flags: u64) -> i64;
    #[link_name = "fn_23388"]
    pub fn identify_neighbour(rec: u64, a: u64, b: u64, c: u64, buf: u64, flags: u64) -> i64;
    #[link_name = "fn_234f8"]
    pub fn ring_clear(buf: u64);
    #[link_name = "fn_23504"]
    pub fn decode_link_status(rec: u64, w: u64);
    #[link_name = "fn_23664"]
    pub fn add_table_entry(tbl: u64, v: u64) -> i64;
    #[link_name = "fn_23740"]
    pub fn start_discovery(rec: u64, v: u64, flags: u64) -> i64;
    #[link_name = "fn_23884"]
    pub fn nibble_set(w: u64, n: u64, v: u64) -> u64;
    #[link_name = "fn_238a4"]
    pub fn nibble_get(w: u64, n: u64) -> u64;
    #[link_name = "fn_238b4"]
    pub fn nibbles_low(w: u64, n: u64) -> u64;
    #[link_name = "fn_238dc"]
    pub fn nibble_run(w: u64) -> u64;
    #[link_name = "fn_23910"]
    pub fn program_routing_tables_along_path(path: u64, node: u64, nasid: u64) -> i64;
    #[link_name = "fn_24008"]
    pub fn vector_error_text(err: u64) -> u64;
    #[link_name = "fn_240b8"]
    pub fn set_chip_id_field(path: u64, id: u64) -> i64;
    #[link_name = "fn_24128"]
    pub fn program_remote_node_id(id: i64, path: u64);
    #[link_name = "fn_2444c"]
    pub fn dump_node_error_state(node: u64, print: u64);
    #[link_name = "fn_25b38"]
    pub fn link_name(blk: u64, port: u64, buf: u64) -> u64;
    #[link_name = "fn_25c88"]
    pub fn read_rsw(ctx: u64) -> i64;
    #[link_name = "fn_25d0c"]
    pub fn write_device_pair(ctx: u64, hi: u64, lo: u64) -> i64;
    #[link_name = "fn_25ea0"]
    pub fn run_vector_transaction(id: u64, req: u64, code: u64, out: u64) -> u64;
    #[link_name = "fn_26244"]
    pub fn ver_readable(a0: u64) -> u64;
    #[link_name = "fn_26310"]
    pub fn doprnt(dev: u64, a1: u64, fmt: u64, ap: u64) -> u64;
    #[link_name = "fn_26bf0"]
    pub fn vprintf(fmt: *const u8, ap: VaList<'_>) -> u64;
    #[link_name = "fn_26c1c"]
    pub fn uart_init(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_26d3c"]
    pub fn baud_rate_supported(a0: u64) -> u64;
    #[link_name = "fn_26d78"]
    pub fn pci_enable_master(a0: u64);
    #[link_name = "fn_26d94"]
    pub fn parse_decimal_after_prefix(s: *const u8) -> i32;
    #[link_name = "fn_26e34"]
    pub fn parse_slot_path(s: *const u8) -> u64;
    #[link_name = "fn_27024"]
    pub fn always_true(base: u64, ctx: u64) -> u64;
    #[link_name = "fn_2702c"]
    pub fn even_unless_5x(c: u64) -> u64;
    #[link_name = "fn_27054"]
    pub fn ioc3_uart_write(base: u64, ch: u64, port: u64);
    #[link_name = "fn_27074"]
    pub fn ioc3_uart_read(base: u64, port: u64, name: u64) -> u64;
    #[link_name = "fn_2712c"]
    pub fn ioc3_reset(base: u64);
    #[link_name = "fn_2716c"]
    pub fn console_serial_loopback_diag(flags: u64, bridge: u64, dev: u64) -> u64;
    #[link_name = "fn_276c4"]
    pub fn pci_bus_walk_diag(flags: u64, bridge: u64, dev: u64) -> u64;
    #[link_name = "fn_27abc"]
    pub fn pci_window_offset(slot: u64, widget: u64) -> u64;
    #[link_name = "fn_27ae0"]
    pub fn ioc3_enable(window: u64, cfg: u64);
    #[link_name = "fn_27b28"]
    pub fn ioc3_window_value(win: u64, cfg: u64) -> u64;
    #[link_name = "fn_27b80"]
    pub fn bridge_clear_interrupts(bridge: u64) -> u64;
    #[link_name = "fn_27bdc"]
    pub fn ioc3_console_probe(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64;
    #[link_name = "fn_27ddc"]
    pub fn find_baseio_widget(node: u64) -> u64;
    #[link_name = "fn_2812c"]
    pub fn alias_test(bank: u64) -> u64;
    #[link_name = "fn_2826c"]
    pub fn probe_pair(first: u64, second: u64) -> u64;
    #[link_name = "fn_28290"]
    pub fn probe_directory_bits(p: u64) -> i64;
    #[link_name = "fn_282e0"]
    pub fn bank_type_name(a0: u64) -> u64;
    #[link_name = "fn_28320"]
    pub fn bank_aliases(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_28460"]
    pub fn probe_bank_class(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_29ef4"]
    pub fn flush_output();
    #[link_name = "fn_29f70"]
    pub fn read_block(out: u64) -> i64;
    #[link_name = "fn_2a144"]
    pub fn crc_update(buf: u64, len: u64) -> u64;
    #[link_name = "fn_2a1a8"]
    pub fn name_for_code(code: u64) -> u64;
    #[link_name = "fn_2a220"]
    pub fn inflate_stream(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    #[link_name = "fn_2a544"]
    pub fn mark_node_flag(nasid: u64);
    #[link_name = "fn_2a614"]
    pub fn node_number_2a614(nasid: u64) -> i64;
    #[link_name = "fn_2a840"]
    pub fn byte_sum(buf: u64, len: u64) -> u64;
    #[link_name = "fn_2ac3c"]
    pub fn read_bytes(ctx: u64, pos: u64, dst: u64, len: u64) -> i64;
    #[link_name = "fn_2ad8c"]
    pub fn identify_either_bus(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_2af60"]
    pub fn report_errors(a0: u64) -> u64;
    #[link_name = "fn_2afd4"]
    pub fn report_errors_with(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_2b050"]
    pub fn show_link_state(a0: u64, a1: u64, a2: u64) -> u64;
    #[link_name = "fn_2b2a4"]
    pub fn format_word(a0: u64, a1: u64);
    #[link_name = "fn_2b3e0"]
    pub fn decode_register_fields(nasid: u64, a: u64) -> u64;
    #[link_name = "fn_2b948"]
    pub fn read_error_state(nasid: u64, out: u64);
    #[link_name = "fn_2ba34"]
    pub fn test_memory(start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_2be74"]
    pub fn test_directory_of(wide: u64, start: u64, end: u64, mode: u64, rec: u64, max: i64) -> i64;
    #[link_name = "fn_2c104"]
    pub fn scan_and_report(a: u64, b: u64, c: u64, d: u64) -> u64;
    #[link_name = "fn_2c2d4"]
    pub fn set_node_flags(node: u64, v: u64) -> u64;
    #[link_name = "fn_2c394"]
    pub fn apply_memory_disable_variables(nasid: u64, text: u64, temporary: u64);
    #[link_name = "fn_2c790"]
    pub fn cpu_enable_command(nasid: u64, cpu: u64, enable: u64, temporary: u64) -> u64;
    #[link_name = "fn_2c8d8"]
    pub fn clear_node_flags(node: u64, p: u64) -> u64;
    /// Waits until the scan engine reports ready.
    #[link_name = "fn_2cb8c"]
    pub fn wait_scan_ready(scan: u64, node: u64) -> i64;
    #[link_name = "fn_2cbe8"]
    pub fn reverse_bits64(x: u64) -> u64;
    /// `count` bits from bit `first` of the doubleword array `buf`, most significant bit first.
    #[link_name = "fn_2cc84"]
    pub fn extract_scan_bits(buf: u64, first: u64, count: u64) -> u64;
    /// Reads a scan chain through the access routine `scan`: chain, destination buffer, bit count.
    #[link_name = "fn_2cce0"]
    pub fn read_scan_chain(scan: u64, node: u64, chain: u64, buf: u64, bits: u64) -> i64;
    /// Callers pass 2 to 3 arguments; the callee's own count is not established.
    #[link_name = "fn_2ce60"]
    pub fn start_scan(scan: u64, node: u64, ...) -> i64;
    /// Loads a scan chain from a buffer: chain, source buffer, bit count.
    #[link_name = "fn_2ced0"]
    pub fn load_scan_chain(scan: u64, node: u64, chain: u64, buf: u64, bits: u64) -> i64;
    #[link_name = "fn_2d02c"]
    pub fn print_abist_results(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_2d0dc"]
    pub fn prepare_abist_chains(a0: u64) -> u64;
    #[link_name = "fn_2d168"]
    pub fn print_lbist_results(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_2d218"]
    pub fn wait_link_reset_for_bist(a0: u64) -> u64;
    #[link_name = "fn_2d2e8"]
    pub fn run_hub_abist(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_2d490"]
    pub fn prepare_abist_chains_wide(a0: u64) -> u64;
    #[link_name = "fn_2d51c"]
    pub fn run_hub_lbist(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_2d750"]
    pub fn prepare_logic_bist(node: u64) -> i64;
    #[link_name = "fn_2dab8"]
    pub fn link_in_reset() -> u64;
    #[link_name = "fn_2dae8"]
    pub fn router_send_data_error_test(mode: u64) -> u64;
    #[link_name = "fn_2de9c"]
    pub fn diag_code_for_access_error(err: u64) -> u64;
    #[link_name = "fn_2df18"]
    pub fn link_is_up() -> u64;
    #[link_name = "fn_2df2c"]
    pub fn hub_send_data_error_test(mode: u64) -> u64;
    #[link_name = "fn_2e6ec"]
    pub fn read_print_secondary_line_at(a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_2e7a4"]
    pub fn read_print_icache_line_at(addr: u64, way: u64, with_data: u64) -> u64;
    #[link_name = "fn_2e864"]
    pub fn read_print_dcache_line_at(addr: u64, way: u64, with_data: u64) -> u64;
    #[link_name = "fn_2e924"]
    pub fn print_secondary_cache_line(tag: u64, addr: u64, data: u64);
    #[link_name = "fn_2eaac"]
    pub fn print_primary_cache_line(tag: u64, addr: u64, data: u64, len: u64);
    #[link_name = "fn_2ec14"]
    pub fn read_print_secondary_line(index: u64, way: u64, with_data: u64) -> u64;
    #[link_name = "fn_2ec84"]
    pub fn dump_all_secondary_cache(flag: u64) -> u64;
    #[link_name = "fn_2ed5c"]
    pub fn read_print_icache_line(index: u64, way: u64, with_data: u64) -> u64;
    #[link_name = "fn_2ee64"]
    pub fn read_print_dcache_line(index: u64, way: u64, with_data: u64) -> u64;
    #[link_name = "fn_2ef14"]
    pub fn dump_all_dcache(with_data: u64);
    #[link_name = "fn_2efec"]
    pub fn print_tlb_entry(index: u64);
    #[link_name = "fn_2f0e8"]
    pub fn print_tlb_slots(slot: i64);
    #[link_name = "fn_2f204"]
    pub fn read_pair_entry(dev: u64, code: u64) -> u64;
    #[link_name = "fn_2f380"]
    pub fn utoa_fixed_width(dst: *mut u8, base: u64, value: u64, width: u64) -> *mut u8;
    #[link_name = "fn_2f3f4"]
    pub fn parse_number(s: *const u8, end: *mut *const u8) -> u64;
    #[link_name = "fn_2f6a4"]
    pub fn parse_bit_range(text: u64, first: u64, second: u64);
    #[link_name = "fn_2f77c"]
    pub fn format_number(out: u64, radix: u64, value: u64, width: u64, flag: u64) -> u64;
    /// Callers pass 1 to 2 arguments; the callee's own count is not established.
    #[link_name = "fn_2fb8c"]
    pub fn combine_register_fields(table: u64, ...) -> u64;
    #[link_name = "fn_2fcc8"]
    pub fn print_register_value(table: u64, rec: u64, addr: u64, value: u64, flag: u64) -> u64;
    #[link_name = "fn_2fda8"]
    pub fn table_entry_field(name: u64) -> u64;
    #[link_name = "fn_30018"]
    pub fn jump_to_address(addr: u64, a1: u64, a2: u64, ctx: u64) -> u64;
    #[link_name = "fn_3025c"]
    pub fn store_sized(addr: u64, size: u64, value: u64);
    #[link_name = "fn_3043c"]
    pub fn load_sized(addr: u64, size: u64) -> u64;
    #[link_name = "fn_30498"]
    pub fn check_type_a8(dev: u64, v: u64);
    #[link_name = "fn_306c4"]
    pub fn forward_config_lookup(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_306e0"]
    pub fn describe_low_address(addr: u64) -> u64;
    #[link_name = "fn_30a88"]
    pub fn format_widget_slot_label(crossbow: u64, widget: u64, buf: *mut u8) -> u64;
    #[link_name = "fn_30ab8"]
    pub fn describe_slot(out: u64, off: u64, x: u64);
    #[link_name = "fn_30bf0"]
    pub fn describe_mspec_address() -> u64;
    #[link_name = "fn_30c10"]
    pub fn describe_io_address(addr: u64) -> u64;
    #[link_name = "fn_30f04"]
    pub fn describe_hspec_address(addr: u64, x: u64);
    #[link_name = "fn_31084"]
    pub fn describe_cached_address(addr: u64, flag: u64, n: u64);
    #[link_name = "fn_31164"]
    pub fn describe_baseio_address(addr: u64, x: u64);
    #[link_name = "fn_315a0"]
    pub fn print_register_fields(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> u64;
    #[link_name = "fn_32418"]
    pub fn node_number_9bit() -> u64;
    #[link_name = "fn_324c0"]
    pub fn push_word(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_32560"]
    pub fn pop_bytes_to_buffer(args: u64, buf: u64) -> u64;
    #[link_name = "fn_32740"]
    pub fn console_write(c: u64) -> u64;
    #[link_name = "fn_32770"]
    pub fn put_hex_doubleword(v: u64);
    #[link_name = "fn_327f8"]
    pub fn uart_putc(c: u64) -> i64;
    #[link_name = "fn_328ac"]
    pub fn uart_put_string(msg: u64);
    #[link_name = "fn_3294c"]
    pub fn read_byte_at_f4() -> u64;
    #[link_name = "fn_3296c"]
    pub fn check_status_byte() -> u64;
    #[link_name = "fn_32bdc"]
    pub fn read_node_reg_208(index: u64, p: u64, node: u64);
    #[link_name = "fn_32bfc"]
    pub fn write_node_reg_200(index: u64, p: u64, node: u64);
    #[link_name = "fn_32c1c"]
    pub fn write_node_reg_230(index: u64, p: u64, node: u64);
    #[link_name = "fn_32c3c"]
    pub fn write_node_reg_228(index: u64, p: u64, node: u64);
    #[link_name = "fn_32c5c"]
    pub fn write_node_reg_220(index: u64, p: u64, node: u64);
    #[link_name = "fn_32c7c"]
    pub fn read_node_reg_218(index: u64, p: u64, node: u64);
    #[link_name = "fn_32c9c"]
    pub fn write_node_reg_210(index: u64, p: u64, node: u64);
    #[link_name = "fn_32cbc"]
    pub fn pop_word(args: u64) -> u64;
    #[link_name = "fn_32d00"]
    pub fn write_console_char(c: u64) -> u64;
    #[link_name = "fn_32d30"]
    pub fn page_output(word: u64, bit: u64) -> u64;
    #[link_name = "fn_32ea4"]
    pub fn copy_uppercase(dst: u64, src: u64) -> u64;
    #[link_name = "fn_32f2c"]
    pub fn find_register_record(table: u64, name: u64, prefix: u64) -> u64;
    #[link_name = "fn_33070"]
    pub fn unsupported_d_33070(rec: u64, start: u64, end: u64, count: u64) -> i64;
    #[link_name = "fn_33078"]
    pub fn find_record_by_name(name: u64) -> u64;
    #[link_name = "fn_3310c"]
    pub fn read_named_record_word(name: *const u8) -> u64;
    #[link_name = "fn_3313c"]
    pub fn find_record_base(key: u64) -> u64;
    #[link_name = "fn_33198"]
    pub fn queue_string_pushes(list: u64, s: u64) -> u64;
    #[link_name = "fn_33240"]
    pub fn register_offset_by_name(ctx: u64, name: u64, mode: u64) -> i64;
    #[link_name = "fn_333a4"]
    pub fn lookup_register_name(out: u64, table: u64, name: u64, list: u64) -> u64;
    #[link_name = "fn_334f0"]
    pub fn find_name_index(name: u64) -> i64;
    #[link_name = "fn_335d4"]
    pub fn append_token(list: u64, text: u64, value: u64) -> u64;
    #[link_name = "fn_33600"]
    pub fn scan_command_word(out: u64, scan: u64) -> i64;
    #[link_name = "fn_3402c"]
    pub fn run_command_list(ctx: u64, skip: u64) -> i64;
    #[link_name = "fn_34440"]
    pub fn report_command_error(msg: u64, scan: u64, ctx: u64);
    #[link_name = "fn_34520"]
    pub fn parse_command_line(scan: u64, ctx: u64, flag: u64) -> u64;
    #[link_name = "fn_36d98"]
    pub fn init_scanner(scan: u64, start: u64) -> u64;
    #[link_name = "fn_36db4"]
    pub fn format_code_label(code: u64, buf: *mut u8);
    #[link_name = "fn_36e8c"]
    pub fn look_up_symbol(out: u64) -> i64;
    #[link_name = "fn_36fa4"]
    pub fn find_debug_table(a: u64) -> u64;
    #[link_name = "fn_36ffc"]
    pub fn use_alternate_register_set(a: u64, b: u64) -> u64;
    #[link_name = "fn_370cc"]
    pub fn enable_symbol_lookup(a: u64) -> u64;
    #[link_name = "fn_371ac"]
    pub fn bridge_intr_quiesce(bridge: u64);
    #[link_name = "fn_3722c"]
    pub fn widget_part_is_plain(widget: u64) -> u64;
    #[link_name = "fn_3726c"]
    pub fn strncmp_words(a: u64, b: u64, n: u64) -> i64;
    #[link_name = "fn_37314"]
    pub fn bridge_id_check(bridge: u64, name: u64) -> i64;
    #[link_name = "fn_373cc"]
    pub fn find_ioc3(widget: u64, class: u64, out: u64, a: u64, b: u64, c: u64);
    #[link_name = "fn_37594"]
    pub fn io_config_space_diag(flags: u64, win: u64) -> i64;
    #[link_name = "fn_37910"]
    pub fn probe_empty_keyed_list(base: u64) -> u64;
    #[link_name = "fn_37944"]
    pub fn probe_node_ports_for_console(addr: u64, out: u64, tmp: u64, a3: u64, a4: u64);
    #[link_name = "fn_37a94"]
    pub fn probe_bridge_console(win: u64, out: u64, tmp: u64, a3: u64, list: u64, a4: u64);
    #[link_name = "fn_37c68"]
    pub fn find_io_console(base: u64, ctx: u64, flags: u64, a2: u64, a4: u64);
    #[link_name = "fn_37df0"]
    pub fn call_hook(a0: u64);
    #[link_name = "fn_37e30"]
    pub fn call_with_display() -> u64;
    #[link_name = "fn_37e54"]
    pub fn parse_and_run_command(ctx: u64, text: u64, width: i32);
    #[link_name = "fn_37ef0"]
    pub fn splice_string(dst: u64, at: i32, n: i32, src: u64);
    #[link_name = "fn_37f90"]
    pub fn read_console_line(buf: u64, n: u64) -> u64;
    #[link_name = "fn_37fb0"]
    pub fn write_console_string(text: u64) -> u64;
    #[link_name = "fn_37fe0"]
    pub fn count_errors(nasid: u64, rec: u64) -> u64;
    #[link_name = "fn_3810c"]
    pub fn read_fp3_pointer_word() -> u64;
    #[link_name = "fn_3812c"]
    pub fn wait_object_no_deadline() -> u64;
    #[link_name = "fn_38148"]
    pub fn diagnostic_code_known(code: u64);
    #[link_name = "fn_381b8"]
    pub fn debug_register_setup(rec: u64);
    #[link_name = "fn_381f0"]
    pub fn print_node_fault_header(printer: u64) -> u64;
    #[link_name = "fn_385b4"]
    pub fn run_node_analysis(node: u64, printer: u64) -> u64;
    #[link_name = "fn_3866c"]
    pub fn pod_monitor_loop(a: u64, b: u64, msg: u64, c: u64) -> !;
    #[link_name = "fn_38ee8"]
    pub fn clear_slot_word_and_report(node: u64, cpu: u64);
    #[link_name = "fn_38fe0"]
    pub fn disable_cpu_permanently() -> u64;
    #[link_name = "fn_39048"]
    pub fn call_f3_handler() -> u64;
    #[link_name = "fn_39070"]
    pub fn call_link_check_entry() -> u64;
    #[link_name = "fn_39098"]
    pub fn blink_led_step(state: u64, deadline: u64);
    #[link_name = "fn_39124"]
    pub fn wait_link_partner(blk: u64, idx: u64, flag: u64, arg: u64) -> i64;
    #[link_name = "fn_3958c"]
    pub fn i2c_write(nasid: u64, slave: u64, data: u64, len: i64, count: u64, timeout: u64, need_idle: u64) -> i64;
    /// Waits on a node's junk-bus UART. The I2C routines use it to wait for the bus.
    #[link_name = "fn_3978c"]
    pub fn read_junk_uart_byte(node: u64, allow: u64, out: u64) -> i64;
    #[link_name = "fn_39954"]
    pub fn i2c_read(nasid: u64, slave: u64, rx: u64, rx_max: i32, rx_count: u64, rx_extra: i64, timeout: u64, need_idle: u64) -> i64;
    #[link_name = "fn_39f0c"]
    pub fn directory_bump(nasid: u64, len: u64) -> u64;
    #[link_name = "fn_39f6c"]
    pub fn read_identity_with_table(addr: u64, buf: u64);
    #[link_name = "fn_39f94"]
    pub fn cpu_identity_known(id: u64) -> u64;
    #[link_name = "fn_39f9c"]
    pub fn lookup_word_by_byte_key(id: u64) -> u64;
    #[link_name = "fn_39fdc"]
    pub fn clear_record_flag_bit(rec: u64);
    #[link_name = "fn_3a1e8"]
    pub fn write_hub_table_word(node: u64, v: u64, i: u64);
    #[link_name = "fn_3a2d0"]
    pub fn find_board(node: u64, board: *mut u64, list: *mut u64) -> u64;
    #[link_name = "fn_3a64c"]
    pub fn eeprom_write(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    #[link_name = "fn_3a980"]
    pub fn read_board_identity(table: u64, a: u64, b: u64) -> u64;
    #[link_name = "fn_3aaf0"]
    pub fn strcat_bytes(dst: *mut u8, src: u64);
    #[link_name = "fn_3ab30"]
    pub fn dispatch_error_text(a0: u64) -> u64;
    /// Callers pass 1 to 2 arguments; the callee's own count is not established.
    #[link_name = "fn_3ac70"]
    pub fn find_board_by_id(head: u64, ...) -> u64;
    #[link_name = "fn_3acd8"]
    pub fn find_node_board(nasid: u64, kind: u64, nic: u64) -> u64;
    #[link_name = "fn_3ae4c"]
    pub fn find_partition_router_entry(blk: u64, key: u64, board: u64, entry: u64, a: u64, b: u64) -> i64;
    #[link_name = "fn_3af84"]
    pub fn find_node_board_entry(id: u64, key: u64, out: u64, flag: u64) -> i64;
    #[link_name = "fn_3b094"]
    pub fn connect_router_port_to_router(blk: u64, a: u64, b: u64, port: u64);
    #[link_name = "fn_3b564"]
    pub fn connect_router_ports_to_hub(blk: u64, a: u64, b: u64, port: u64);
    #[link_name = "fn_3b6d0"]
    pub fn connect_hub_port(a: u64, b: u64);
    #[link_name = "fn_3ba14"]
    pub fn find_node_router_entry(nasid: u64, slot: u64, board: u64, entry: u64) -> i64;
    #[link_name = "fn_3bc04"]
    pub fn display_hex_byte(a0: u64, a1: u64);
    #[link_name = "fn_3bc70"]
    pub fn meta_router_module_number(blk: u64, n: u64) -> u64;
    #[link_name = "fn_3bd20"]
    pub fn build_router_component(router: u64, rec: u64, v: u64, b: u64);
    #[link_name = "fn_3be60"]
    pub fn set_meta_router_module(blk: u64, router: u64, rec: u64);
    #[link_name = "fn_3c074"]
    pub fn new_router_board(rec: u64, a1: u64, a2: u64, a3: u64) -> u64;
    #[link_name = "fn_3c174"]
    pub fn next_hub_behind_port(rec: u64, slot: u64, n: u64, cursor: *mut u32) -> i64;
    #[link_name = "fn_3c248"]
    pub fn neighbour_hubs_all_flagged(blk: u64, router: u64, flag: u64) -> u64;
    #[link_name = "fn_3c5a8"]
    pub fn release_router_lock(route: u64) -> i64;
    #[link_name = "fn_3c5cc"]
    pub fn acquire_router_lock(route: u64, step: u64, limit: u64) -> i64;
    #[link_name = "fn_3c674"]
    pub fn copy_substring(win: u64, a1: u64, a2: u64, out: *mut u8) -> u64;
    #[link_name = "fn_3c720"]
    pub fn byte_at(p: u64, idx: u64) -> u64;
    #[link_name = "fn_3c8a8"]
    pub fn read_entry_byte_by_index(table: u64, index: u64) -> i64;
    #[link_name = "fn_3c8c8"]
    pub fn check_router_connected(blk: u64, idx: u64);
    #[link_name = "fn_3cb68"]
    pub fn at_most_one_bit(mask: u64) -> u64;
    #[link_name = "fn_3cbac"]
    pub fn check_meta_ports(blk: u64, rec: u64, module: u64, mask: u64) -> u64;
    #[link_name = "fn_3cd10"]
    pub fn has_several_meta_ports(blk: u64, rec: u64, module: u64) -> u64;
    #[link_name = "fn_3cd44"]
    pub fn find_port_to_matching_router(blk: u64, a: u64, b: u64) -> u64;
    #[link_name = "fn_3cdb4"]
    pub fn mark_mismatch(blk: u64, idx: u64);
    #[link_name = "fn_3cdec"]
    pub fn mark_partition_boundary_links(blk: u64, idx: u64);
    #[link_name = "fn_3cf7c"]
    pub fn print_router_nic_line(blk: u64, partition: u64) -> u64;
    #[link_name = "fn_3d04c"]
    pub fn router_hub_partition(blk: u64, idx: u64) -> u64;
    /// Callers pass 6 to 11 arguments; the callee's own count is not established.
    #[link_name = "fn_3d0b4"]
    pub fn call_scan_with_stacked_args(nasid: u64, a: u64, fmt: u64, b: u64, c: u64, d: u64, ...) -> u64;
    #[link_name = "fn_3d0f0"]
    pub fn table_for_mode(code: u64) -> u64;
    #[link_name = "fn_3d124"]
    pub fn clear_slot(base: u64, port: u64);
    #[link_name = "fn_3d138"]
    pub fn read_device_bytes(rec: u64, a: u64, buf: u64, b: u64) -> i64;
    /// Callers pass 1 to 2 arguments; the callee's own count is not established.
    #[link_name = "fn_3d2a8"]
    pub fn check_id(rec: u64, ...) -> i64;
    #[link_name = "fn_3d2ec"]
    pub fn read_l1_reg_70d(rec: u64) -> i64;
    #[link_name = "fn_3d334"]
    pub fn read_l1_reg_70c(rec: u64) -> i64;
    #[link_name = "fn_3d37c"]
    pub fn read_l1_reg_70b(rec: u64) -> i64;
    #[link_name = "fn_3d3c4"]
    pub fn router_links_node_on_marked_port(base: u64, rec: u64) -> u64;
    #[link_name = "fn_3d434"]
    pub fn list_router_node_links(base: u64, node: u64, kind: u64, out: u64) -> i64;
    #[link_name = "fn_3d4b4"]
    pub fn majority_nonzero_words(n: u64, words: u64) -> u64;
    #[link_name = "fn_3d504"]
    pub fn build_graphics_component(reg: u64) -> u64;
    #[link_name = "fn_3d628"]
    pub fn build_xthd_component(reg: u64) -> u64;
    #[link_name = "fn_3d728"]
    pub fn read_gsn_nic(reg: u64, rec: u64, kind: u64, flags: u64);
    #[link_name = "fn_3d880"]
    pub fn build_gsn_component(reg: u64, kind: u64) -> u64;
    #[link_name = "fn_3da00"]
    pub fn set_widget_nibble(reg: u64);
    #[link_name = "fn_3da24"]
    pub fn copy_string_by_words(dst: u64, src: u64, n: u64) -> u64;
    #[link_name = "fn_3da74"]
    pub fn find_keyed_field(list: u64, key: u64, out: *mut u8) -> u64;
    #[link_name = "fn_3db94"]
    pub fn build_tpu_record(reg: u64) -> u64;
    #[link_name = "fn_3dd44"]
    pub fn set_low_nibble_from_address(reg: u64);
    #[link_name = "fn_3dd68"]
    pub fn onewire_crc16_step(byte: u64, crc: u64);
    #[link_name = "fn_3ddf0"]
    pub fn onewire_read_byte(nic: u64) -> i64;
    #[link_name = "fn_3de5c"]
    pub fn onewire_write_byte(nic: u64, byte: u64) -> i64;
    #[link_name = "fn_3ded8"]
    pub fn onewire_read_rom(a0: u64, a1: u64, a2: u64, a3: u64) -> i64;
    #[link_name = "fn_3e054"]
    pub fn reader_init(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_3e07c"]
    pub fn read_serial(bus: u64, a: u64, out: u64) -> i64;
    #[link_name = "fn_3e34c"]
    pub fn scramble_serial(serial: u64, out: u64);
    #[link_name = "fn_3e3d8"]
    pub fn read_node_identity(word: u64, a1: u64, out: u64) -> i64;
    #[link_name = "fn_3e4c0"]
    pub fn window_offset(addr: u64) -> u64;
    #[link_name = "fn_3e4d8"]
    pub fn check_letters(verbose: u64, go_on: u64, base: u64, index: u64, name: u64) -> u64;
    #[link_name = "fn_3e6c8"]
    pub fn setup_request_block(base: u64, buf: u64);
    #[link_name = "fn_3e758"]
    pub fn reset_command_words(base: u64);
    #[link_name = "fn_3e78c"]
    pub fn pulse_command_words(base: u64);
    #[link_name = "fn_3e7cc"]
    pub fn program_ioc3_uart(base: u64);
    #[link_name = "fn_3e824"]
    pub fn program_ioc3_uart_b(base: u64);
    #[link_name = "fn_3e87c"]
    pub fn fill_letters(buf: u64, index: u64);
    #[link_name = "fn_3e8f4"]
    pub fn clear_blocks(buf: u64, count: u64);
    #[link_name = "fn_3e918"]
    pub fn bridge_device_window(bridge: u64, dev: u64) -> u64;
    #[link_name = "fn_3e9ac"]
    pub fn ioc3_check_and_enable(flags: u64, bridge: u64, dev: u64, name: u64, quick: u64) -> u64;
    #[link_name = "fn_3ec74"]
    pub fn print_error_nodes(a: u64, b: u64) -> u64;
    #[link_name = "fn_3ecb8"]
    pub fn print_all_error_nodes();
    #[link_name = "fn_3ecfc"]
    pub fn print_exception_registers();
    #[link_name = "fn_3ed94"]
    pub fn new_board_entry(bridge: u64, rec: u64, slot: u64, kind: u64, x: u64) -> u64;
    #[link_name = "fn_3eebc"]
    pub fn pci_assign_device(bridge: u64, kind: u64, slot: u64, func: u64, id: u64, flags: u64);
    #[link_name = "fn_3f1a8"]
    pub fn new_board_entry_pair(bridge: u64, rec: u64, slot: u64) -> u64;
    #[link_name = "fn_3f410"]
    pub fn ioc3_nic_is_serial_card(addr: u64) -> u64;
    #[link_name = "fn_3f4e4"]
    pub fn file_identity(bridge: u64, slot: u64);
    #[link_name = "fn_3f6b8"]
    pub fn pci_probe_slot(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    #[link_name = "fn_3f7cc"]
    pub fn drain_hub_requests(nasid: u64);
    #[link_name = "fn_3f900"]
    pub fn serial_dma_diag(flags: u64, bridge: u64, slot: u64) -> u64;
    #[link_name = "fn_3ff10"]
    pub fn is_console_device(win: u64, cfg: u64, a2: u64, one: u64, a4: u64) -> u64;
    #[link_name = "fn_40264"]
    pub fn read_block_flag(bridge: u64, slot: u64, wid: u64) -> u64;
    #[link_name = "fn_402e8"]
    pub fn read_block_word(bridge: u64, slot: u64, func: u64, wid: u64) -> u64;
    #[link_name = "fn_40368"]
    pub fn probe_device_id(win: u64, slot: u64, off: u64, widget: u64, out: u64, one: u64) -> i64;
    #[link_name = "fn_40510"]
    pub fn node_alloc_checked(nasid: u64, len: u64) -> u64;
    #[link_name = "fn_40594"]
    pub fn bridge_component(bridge: u64, node: u64, slot: u64) -> u64;
    #[link_name = "fn_406bc"]
    pub fn probe_bridge_devices(bridge: u64, rec: u64, flags: u64, a3: u64);
    #[link_name = "fn_40e84"]
    pub fn describe_widget(node: u64, bridge: u64, flags: u64, name: u64, a4: u64, out: u64) -> u64;
    #[link_name = "fn_41094"]
    pub fn new_generic_board_record(bridge: u64, kind: u64) -> u64;
    #[link_name = "fn_411c0"]
    pub fn new_multi_ethernet_board_record(bridge: u64) -> u64;
    #[link_name = "fn_412e8"]
    pub fn new_four_channel_scsi_board_record(bridge: u64) -> u64;
    #[link_name = "fn_41410"]
    pub fn new_board_record_for_widget(bridge: u64) -> u64;
    #[link_name = "fn_41538"]
    pub fn nic_part_kind(a: u64, b: u64, c: u64) -> u64;
    #[link_name = "fn_41990"]
    pub fn read_nic_text(reg: u64, out: *mut u8) -> u64;
    #[link_name = "fn_419cc"]
    pub fn crossbow_widget_to_slot(crossbow: u64, widget: u64) -> u64;
    #[link_name = "fn_41b68"]
    pub fn crossbow_number_of_node(nasid: u64) -> u64;
    #[link_name = "fn_41b8c"]
    pub fn heap_alloc(nasid: u64, kind: u64, size: u64) -> i64;
    /// Callers pass 1 to 2 arguments; the callee's own count is not established.
    #[link_name = "fn_41d20"]
    pub fn add_board_entry(nasid: u64, ...) -> u64;
    #[link_name = "fn_41df4"]
    pub fn encode_serial_text(text: u64, dst: u64);
    #[link_name = "fn_41e5c"]
    pub fn find_text(hay: u64, needle: u64) -> u64;
    #[link_name = "fn_41efc"]
    pub fn make_board_entry(base: u64, rec: u64, slot: u64, kind: u64, probe: u64) -> u64;
    #[link_name = "fn_42024"]
    pub fn add_crossbow_entry(base: u64, rec: u64);
    #[link_name = "fn_4211c"]
    pub fn build_gsn_board_locked(reg: u64, kind: u64, flags: u64) -> u64;
    #[link_name = "fn_423d8"]
    pub fn build_tpu_component(reg: u64, flags: u64) -> u64;
    #[link_name = "fn_42588"]
    pub fn port_bit1(base: u64, n: u64) -> u64;
    #[link_name = "fn_425a0"]
    pub fn record_dead_link_widgets(base: u64);
    #[link_name = "fn_42744"]
    pub fn read_port_word(base: u64, n: u64);
    #[link_name = "fn_42758"]
    pub fn read_peer_hub_nasid(base: u64, v: u64) -> u64;
    #[link_name = "fn_42810"]
    pub fn set_crossbow_port_peer(rec: u64, port: u64, kind: u64, v: u64);
    /// Callers pass 2 to 3 arguments; the callee's own count is not established.
    #[link_name = "fn_4291c"]
    pub fn build_graphics_board(reg: u64, sub: u64, ...) -> u64;
    /// Callers pass 2 to 3 arguments; the callee's own count is not established.
    #[link_name = "fn_42b64"]
    pub fn build_gfx_widget(reg: u64, kind: u64, ...) -> u64;
    #[link_name = "fn_42d2c"]
    pub fn build_crossbow_components(base: u64, flags: u64, node: u64, part: u64) -> u64;
    #[link_name = "fn_43078"]
    pub fn build_widget_component(reg: u64, kind: u64, flags: u64, id: u64) -> u64;
    #[link_name = "fn_43274"]
    pub fn bridge_widget(bridge: u64, flags: u64) -> u64;
    #[link_name = "fn_434d8"]
    pub fn lookup_code_table_entry(key: u64) -> u64;
    #[link_name = "fn_435bc"]
    pub fn set_widget_link_credits(xbow: u64, port: i64, part: u64);
    #[link_name = "fn_43758"]
    pub fn reset_port_link(xbow: u64, port: i64);
    #[link_name = "fn_437e0"]
    pub fn port_bit0(base: u64, n: u64) -> u64;
    #[link_name = "fn_437f8"]
    pub fn find_port_from(base: u64, start: i64) -> i64;
    #[link_name = "fn_43878"]
    pub fn xbow_register_diag(flags: u64, xbow: u64) -> u64;
    #[link_name = "fn_43e00"]
    pub fn find_master_link(base: u64) -> u64;
    #[link_name = "fn_43e80"]
    pub fn reset_xbow_bridges(a0: u64, a1: u64);
    #[link_name = "fn_43fbc"]
    pub fn init_xbow(a0: u64, a1: u64);
    #[link_name = "fn_4421c"]
    pub fn bridge_reset(win: u64, flags: u64);
    #[link_name = "fn_443d0"]
    pub fn widget_module_and_slot(win: u64, half: u64, word: u64);
    #[link_name = "fn_444b0"]
    pub fn bridge_sanity(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_44bbc"]
    pub fn xbow_port_usable(base: u64, port: u64) -> u64;
    #[link_name = "fn_44c94"]
    pub fn interface_nibble(nasid: u64) -> u64;
    #[link_name = "fn_44d38"]
    pub fn ii_wcr_set_field(nasid: u64, v: u64);
    #[link_name = "fn_44d8c"]
    pub fn ii_wcr_set_bit4(nasid: u64);
    #[link_name = "fn_44dcc"]
    pub fn select_xbow_master_link(nasid: u64) -> i64;
    #[link_name = "fn_451ac"]
    pub fn clear_io_request_buffers(nasid: u64);
    #[link_name = "fn_451ec"]
    pub fn ii_widget_setup(a0: u64, a1: u64) -> u64;
    #[link_name = "fn_45334"]
    pub fn read_widget_id_flag1(nasid: u64, port: u64) -> u64;
    #[link_name = "fn_45350"]
    pub fn delay_unless_flagged(a0: u64);
    #[link_name = "fn_45390"]
    pub fn ii_link_set_bit10(a0: u64);
    #[link_name = "fn_453d0"]
    pub fn ii_wcr_set_nibble(a0: u64, a1: u64);
    #[link_name = "fn_45424"]
    pub fn local_slot_table_byte_wrapper(a0: u64) -> u64;
    #[link_name = "fn_45440"]
    pub fn ii_wcr_set_bit17(a0: u64, a1: u64);
    #[link_name = "fn_45494"]
    pub fn ii_link_is_up(a0: u64) -> u64;
    #[link_name = "fn_454fc"]
    pub fn ii_open_access(a0: u64);
    #[link_name = "fn_4553c"]
    pub fn ii_reset_registers(a0: u64);
    #[link_name = "fn_456c4"]
    pub fn cpu_clock_fields(nasid: u64, rec: u64);
    #[link_name = "fn_45884"]
    pub fn find_in_list(head: u64, kind: u64) -> u64;
    #[link_name = "fn_458ec"]
    pub fn append_to_list(nasid: u64, rec: u64) -> u64;
    #[link_name = "fn_459ec"]
    pub fn board_is_ip31(node: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_45ad8"]
    pub fn memory_component(base: u64, node: u64, slot: u64);
    /// Callers pass 2 to 3 arguments; the callee's own count is not established.
    #[link_name = "fn_45d04"]
    pub fn hub_component(base: u64, node: u64, ...);
    #[link_name = "fn_45f18"]
    pub fn cpu_component(base: u64, node: u64, b: u64, fill: u64);
    #[link_name = "fn_461fc"]
    pub fn local_slot_byte(v: u64) -> u64;
    #[link_name = "fn_4629c"]
    pub fn new_board_record(nasid: u64) -> u64;
    #[link_name = "fn_46360"]
    pub fn heap_size(kind: u64) -> i64;
    #[link_name = "fn_463d0"]
    pub fn start_node_table(nasid: u64);
    #[link_name = "fn_46494"]
    pub fn init_node_heaps(a0: u64, a1: u64, a2: u64, a3: u64) -> u64;
    #[link_name = "fn_4667c"]
    pub fn bzero(p: u64, len: u64) -> u64;
    #[link_name = "fn_4669c"]
    pub fn letters_differ(list: u64, mask: u64) -> u64;
    #[link_name = "fn_46728"]
    pub fn clear_disable_field(a: u64, b: u64);
    #[link_name = "fn_46790"]
    pub fn memory_disable_list(a: u64) -> u64;
    #[link_name = "fn_46a90"]
    pub fn swap_size_fields(v: u64) -> u64;
    #[link_name = "fn_46b84"]
    pub fn route_lookup_cached(blk: u64, from: u64, to: u64, flag: u64) -> i64;
    #[link_name = "fn_46d68"]
    pub fn find_record_index(blk: u64, key: u64) -> i64;
    #[link_name = "fn_46dc0"]
    pub fn read_text_byte(a: u64) -> u64;
    #[link_name = "fn_46e08"]
    pub fn collect_linked_records(base: u64, i: u64, out: u64);
    #[link_name = "fn_46f2c"]
    pub fn or_in_at_nibble_run(a: u64, b: u64) -> u64;
    #[link_name = "fn_46f64"]
    pub fn probe_widget0(nasid: u64) -> u64;
    #[link_name = "fn_470a0"]
    pub fn probe_neighbour(nasid: u64) -> u64;
    #[link_name = "fn_47174"]
    pub fn discover_neighbours(flags: u64) -> i64;
    #[link_name = "fn_47308"]
    pub fn compare_words(a: u64, b: u64, len: u64) -> i64;
    #[link_name = "fn_47364"]
    pub fn memset(p: u64, c: u64, len: u64) -> u64;
    #[link_name = "fn_474a8"]
    pub fn next_board_entry(rec: u64, from: u64, kind: u64) -> u64;
    #[link_name = "fn_475d0"]
    pub fn node_memory_shape(nasid: u64, size: u64, shift: u64);
    #[link_name = "fn_47668"]
    pub fn prepare_destination(a0: u64, a1: u64, a2: u64, a3: u64, a4: u64) -> i64;
    #[link_name = "fn_478d0"]
    pub fn local_node_setting() -> i64;
    #[link_name = "fn_4791c"]
    pub fn str_compare_unbounded(a: u64, b: u64) -> i64;
    #[link_name = "fn_4793c"]
    pub fn store_lladdr_per_cpu_record(blk: u64);
    #[link_name = "fn_479f8"]
    pub fn find_next_console_node(blk: u64, a: u64, b: u64, c: u64) -> i64;
    #[link_name = "fn_47c9c"]
    pub fn load_baseio_prom(a: u64, b: u64, c: u64);
    #[link_name = "fn_482f0"]
    pub fn note_hub_boards();
    #[link_name = "fn_484c0"]
    pub fn choose_xbox_nasid(blk: u64);
    #[link_name = "fn_48634"]
    pub fn announce_master(blk: u64);
    #[link_name = "fn_4899c"]
    pub fn report_hub_status_change(blk: u64);
    #[link_name = "fn_48b08"]
    pub fn check_frequencies(blk: u64);
    #[link_name = "fn_491e8"]
    pub fn set_hub_fences(blk: u64, a: u64);
    #[link_name = "fn_492d0"]
    pub fn test_node_cpus(blk: u64, a: u64);
    #[link_name = "fn_49634"]
    pub fn dump_error_nodes_with_labels() -> u64;
    #[link_name = "fn_4966c"]
    pub fn describe_modules(a: u64);
    #[link_name = "fn_49a20"]
    pub fn read_meta_router_nic(blk: u64, a: u64);
    #[link_name = "fn_49bc4"]
    pub fn read_module_nic() -> u64;
    #[link_name = "fn_4a008"]
    pub fn read_router_nics();
    #[link_name = "fn_4a308"]
    pub fn link_pass(blk: u64, a: u64) -> i64;
    #[link_name = "fn_4a5e0"]
    pub fn add_routers(blk: u64, a: u64) -> i64;
    #[link_name = "fn_4a82c"]
    pub fn mark_headless(blk: u64);
    #[link_name = "fn_4a90c"]
    pub fn update_modules(a: u64, b: u64);
    #[link_name = "fn_4aa70"]
    pub fn check_sn_name(blk: u64) -> i64;
    #[link_name = "fn_4abb8"]
    pub fn meta_router_setup(blk: u64, a: u64);
    #[link_name = "fn_4add4"]
    pub fn set_console(blk: u64);
    #[link_name = "fn_4af78"]
    pub fn clear_stale_entry_flags(blk: u64);
    #[link_name = "fn_4afd0"]
    pub fn erect_fences(blk: u64);
    #[link_name = "fn_4b1e8"]
    pub fn isolate_excluded_entries(blk: u64);
    #[link_name = "fn_4b33c"]
    pub fn mark_entries(blk: u64);
    #[link_name = "fn_4b438"]
    pub fn check_partitions(blk: u64) -> u64;
    #[link_name = "fn_4b5fc"]
    pub fn assign_router_partitions(blk: u64);
    #[link_name = "fn_4b70c"]
    pub fn all_hubs_numbered(blk: u64) -> u64;
    #[link_name = "fn_4b778"]
    pub fn settle_bank_variables(a: u64);
    #[link_name = "fn_4bcc4"]
    pub fn return_zero(a: u64);
    #[link_name = "fn_4bccc"]
    pub fn build_node_config(a: u64, b: u64);
    #[link_name = "fn_4c61c"]
    pub fn set_partition_ids(a: u64);
    #[link_name = "fn_4c81c"]
    pub fn update_hub_nasids(blk: u64, a: u64);
    #[link_name = "fn_4c980"]
    pub fn drop_empty_banks(a: u64);
    #[link_name = "fn_4caec"]
    pub fn test_banks(a: u64, b: u64, c: u64, d: u64) -> i64;
    #[link_name = "fn_4cf50"]
    pub fn copy_cstr(dst: u64, src: u64) -> u64;
    #[link_name = "fn_4cfa8"]
    pub fn check_node_groups(blk: u64);
    #[link_name = "fn_4d28c"]
    pub fn fill_directory(premium: u64, start: u64, end: u64);
    #[link_name = "fn_4d320"]
    pub fn set_port_field(a: u64) -> u64;
    #[link_name = "fn_4d3bc"]
    pub fn set_neighbour_ports() -> i64;
    #[link_name = "fn_4d61c"]
    pub fn poll_link(state: u64) -> u64;
    #[link_name = "fn_4d6a4"]
    pub fn set_neighbour_ids() -> i64;
    #[link_name = "fn_4d8a8"]
    pub fn distribute_routing_tables() -> i64;
    #[link_name = "fn_4dd10"]
    pub fn build_routing_tables(blk: u64) -> i64;
    #[link_name = "fn_4def0"]
    pub fn calculate_nasids(blk: u64, x: u64) -> i64;
    #[link_name = "fn_4e888"]
    pub fn dump_table_4e888(blk: u64, f: u64, x: u64);
    #[link_name = "fn_4ebb8"]
    pub fn sweep_routers(blk: u64);
    #[link_name = "fn_4ec64"]
    pub fn write_eeprom_byte_after_check(a: u64, b: u64) -> i64;
    #[link_name = "fn_4ecb0"]
    pub fn set_linked_records_byte(blk: u64, x: u64, y: u64);
    #[link_name = "fn_4ed34"]
    pub fn vote_module_number(blk: u64, x: u64) -> i64;
    #[link_name = "fn_4ee80"]
    pub fn vote_partition_id(blk: u64, x: u64) -> i64;
    #[link_name = "fn_4efcc"]
    pub fn read_neighbour_ports(blk: u64, x: u64);
    #[link_name = "fn_4f0d0"]
    pub fn read_eeprom_byte_after_check(a: u64) -> u64;
    #[link_name = "fn_4f118"]
    pub fn global_barrier(a: u64);
    #[link_name = "fn_4f414"]
    pub fn elect_master(a: u64);
    #[link_name = "fn_4f770"]
    pub fn check_hub_clock_ratio(a: u64, b: u64, c: u64) -> i64;
    #[link_name = "fn_4fd54"]
    pub fn list_neighbour_mismatches(blk: u64, x: u64);
    #[link_name = "fn_4fe4c"]
    pub fn discover_connectivity(blk: u64, flags: u64) -> u64;
    #[link_name = "fn_50320"]
    pub fn first_entry(rec: u64, kind: u64) -> u64;
    #[link_name = "fn_50340"]
    pub fn local_link_diag(mode: u64) -> u64;
    #[link_name = "fn_504f4"]
    pub fn bte_diag(mode: u64) -> u64;
    #[link_name = "fn_507f4"]
    pub fn fill_cpu_clock(nasid: u64, slot: u64) -> i64;
    #[link_name = "fn_50910"]
    pub fn copy_config_blocks(rec: u64);
    #[link_name = "fn_50a28"]
    pub fn set_hub_entry_halfword(nasid: u64);
    #[link_name = "fn_50ad4"]
    pub fn discover_local_widget(rec: u64, flags: u64);
    #[link_name = "fn_50d6c"]
    pub fn midplane_board(base: u64, rec: u64) -> u64;
    #[link_name = "fn_50fc0"]
    pub fn widget_is_plain_if_enabled(widget: u64) -> u64;
    #[link_name = "fn_50ff8"]
    pub fn node_board(base: u64, a: u64) -> u64;
    #[link_name = "fn_511d4"]
    pub fn init_table_entry(nasid: u64, index: u64);
    #[link_name = "fn_51228"]
    pub fn init_node_heaps_for_caller(v: u64);
    #[link_name = "fn_51244"]
    pub fn file_memory_shape(nasid: u64);
    #[link_name = "fn_512d8"]
    pub fn fill_page_registers(nasid: u64);
    #[link_name = "fn_513b0"]
    pub fn clear_load_ranges(flag: u64) -> i64;
    #[link_name = "fn_53698"]
    pub fn interrupt_mask_clear(a0: u64);
    #[link_name = "fn_53744"]
    pub fn print_hub_diag_failure(name: u64, t: u64, cpu: u64);
    #[link_name = "fn_537d8"]
    pub fn make_diag_code(a: u64, b: u64) -> u64;
    #[link_name = "fn_537e4"]
    pub fn wait_register_13(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_53870"]
    pub fn interrupt_mask_set(a0: u64);
    #[link_name = "fn_5390c"]
    pub fn hub_block_write_local(hub: u64, a: u64, reg: u64, value: u64) -> i64;
    #[link_name = "fn_53954"]
    pub fn hub_block_read_local(a: u64, b: u64, c: u64, out: u64) -> i64;
    #[link_name = "fn_5399c"]
    pub fn read_hub_io_requests(a: u64, b: u64) -> u64;
    #[link_name = "fn_53a70"]
    pub fn read_hub_ni_status(a: u64, b: u64);
    #[link_name = "fn_53b14"]
    pub fn read_hub_io_state(a: u64, b: u64);
    #[link_name = "fn_53c2c"]
    pub fn read_hub_md_errors(a: u64, b: u64);
    #[link_name = "fn_53d30"]
    pub fn read_hub_pi_errors(a: u64, b: u64);
    #[link_name = "fn_53e3c"]
    pub fn hub_error_count_ok() -> u64;
    #[link_name = "fn_53f34"]
    pub fn parse_command_words(a0: u64, a1: *mut u8, a2: u64, a3: u64) -> i64;
    #[link_name = "fn_541c0"]
    pub fn l1_exchange(a0: u64, a1: u64) -> i64;
    /// Callers pass 8 to 11 arguments; the callee's own count is not established.
    #[link_name = "fn_5435c"]
    pub fn i2c_transfer(ctx: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64, ...) -> i64;
    /// Takes lock `bit` of `MD_PERF_CNT0`, waiting up to `timeout` microseconds.
    #[link_name = "fn_546b0"]
    pub fn acquire_lock(bit: u64, timeout: u64) -> i64;
    #[link_name = "fn_54794"]
    pub fn ring_take_string(ctx: u64, buf: u64, len: u64) -> i64;
    #[link_name = "fn_5485c"]
    pub fn node_slot_id(nasid: u64) -> u64;
    #[link_name = "fn_54888"]
    pub fn copy_status_block();
    #[link_name = "fn_548b0"]
    pub fn print_name_tag(name: u64, flags: u64);
    #[link_name = "fn_548fc"]
    pub fn spin_then_store_flag() -> u64;
    #[link_name = "fn_54924"]
    pub fn format_board_label(code: u64, out: u64) -> u64;
    #[link_name = "fn_549b8"]
    pub fn local_slot_id() -> u64;
    #[link_name = "fn_549dc"]
    pub fn move_bytes(dst: u64, src: u64, len: u64) -> u64;
    #[link_name = "fn_54d54"]
    pub fn copy_table_to_node();
    #[link_name = "fn_54d88"]
    pub fn mark_listed(a: u64, b: u64);
    #[link_name = "fn_54e20"]
    pub fn string_length(s: u64) -> u64;
    #[link_name = "fn_54e84"]
    pub fn call_table_entry_6();
    /// Callers pass 2 to 5 arguments; the callee's own count is not established.
    #[link_name = "fn_54ecc"]
    pub fn report_with_local_node(level: u64, text: u64, ...) -> u64;
    #[link_name = "fn_54f1c"]
    pub fn clear_prom_ranges(v: u64);
    #[link_name = "fn_55030"]
    pub fn unset_variable(nasid: u64, name: u64, flags: u64) -> u64;
    #[link_name = "fn_55104"]
    pub fn set_variable(nasid: u64, name: u64, value: u64, flags: u64) -> u64;
    #[link_name = "fn_55220"]
    pub fn change_disable_setting(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> u64;
    #[link_name = "fn_55590"]
    pub fn parse_decimal(s: u64) -> i32;
    #[link_name = "fn_5566c"]
    pub fn find_char(s: u64, c: u64) -> u64;
    /// Clears bit `n` of `MD_PERF_CNT0`, which releases the lock taken by `acquire_lock`.
    #[link_name = "fn_556d8"]
    pub fn clear_perf_cnt0_bit(n: u64);
    #[link_name = "fn_5571c"]
    pub fn lock_bit(lock: u64) -> u64;
    #[link_name = "fn_55738"]
    pub fn copy_prom_to_ram(v: u64);
    #[link_name = "fn_55918"]
    pub fn record_status_code(code: u64);
    #[link_name = "fn_559cc"]
    pub fn swap_bank_size_fields();
    #[link_name = "fn_55a98"]
    pub fn test_directory_and_memory();
    #[link_name = "fn_55e9c"]
    pub fn bank_address_and_size(nasid: u64, bank: u64, base: u64, size: u64);
    #[link_name = "fn_55f48"]
    pub fn disabled_banks_word();
    #[link_name = "fn_55fd8"]
    pub fn read_bank_size_fields(nasid: u64, buf: u64) -> u64;
    #[link_name = "fn_56038"]
    pub fn hub_interrupt_diag();
    #[link_name = "fn_562cc"]
    pub fn read_module_ident(a0: u64, a1: u64, a2: u64) -> i64;
    #[link_name = "fn_56548"]
    pub fn pi_error_ack() -> u64;
    #[link_name = "fn_56610"]
    pub fn console_printf_locked(fmt: u64, a1: u64);
    #[link_name = "fn_566c8"]
    pub fn probe_memory_banks(nasid: u64, out: *mut u64) -> u64;
    #[link_name = "fn_568ec"]
    pub fn md_refresh_setup(nasid: u64, period: u64) -> u64;
    #[link_name = "fn_569a8"]
    pub fn slot_nibble() -> u64;
    #[link_name = "fn_569cc"]
    pub fn debug_printf(fmt: u64, ...) -> u64;
    #[link_name = "fn_56a24"]
    pub fn ioc3_uart_setup(p: u64);
    #[link_name = "fn_56ad0"]
    pub fn uart_attach();
    #[link_name = "fn_56b9c"]
    pub fn xtalk_probe_widget();
    #[link_name = "fn_56d68"]
    pub fn node_link_bringup();
    #[link_name = "fn_56e5c"]
    pub fn llp_pfail_workaround();
    #[link_name = "fn_5706c"]
    pub fn ni_reset_state();
    #[link_name = "fn_5714c"]
    pub fn pi_error_setup();
    #[link_name = "fn_57288"]
    pub fn hub_clear_errors();
    #[link_name = "fn_572d8"]
    pub fn hub_node_init();
    #[link_name = "fn_57384"]
    pub fn checkpoint(code: u64);
    #[link_name = "fn_573dc"]
    pub fn set_discovery_flags();
    #[link_name = "fn_57474"]
    pub fn flags_scratch_sync(a: u64);
    #[link_name = "fn_57558"]
    pub fn read_edited_line(buf: u64, n: u64, timeout: u64, default: u64) -> u64;
    #[link_name = "fn_57844"]
    pub fn console_printf(fmt: u64, ...) -> u64;
    #[link_name = "fn_57894"]
    pub fn console_select_by_spec(buf: u64, spec: u64, a: u64, b: u64, c: u64);
    #[link_name = "fn_57a7c"]
    pub fn env_hex_setting();
    #[link_name = "fn_57afc"]
    pub fn strtoul(buf: u64, end: u64, base: u64) -> u64;
    #[link_name = "fn_57e78"]
    pub fn apply_cpu_disable_vars();
    #[link_name = "fn_580e8"]
    pub fn fold_module_id_into_flags(a0: u64);
    #[link_name = "fn_581b4"]
    pub fn format_string(buf: u64, fmt: u64, ...) -> u64;
    #[link_name = "fn_5820c"]
    pub fn set_display_name();
    #[link_name = "fn_582e8"]
    pub fn read_module_id_bytes();
    #[link_name = "fn_583b8"]
    pub fn for_each_node_entry();
    #[link_name = "fn_58438"]
    pub fn init_node_context(rec: u64, nasid: u64);
    #[link_name = "fn_5847c"]
    pub fn wait_remote_byte_change();
    #[link_name = "fn_58520"]
    pub fn init_remote_register_pair();
    #[link_name = "fn_585a8"]
    pub fn cpu_is_master() -> u64;
    #[link_name = "fn_5862c"]
    pub fn wait_for_pi_handshake();
    #[link_name = "fn_5878c"]
    pub fn sync_with_peer_cpu();
    #[link_name = "fn_588e0"]
    pub fn show_failure_leds(code: u64, sev: u64);
    #[link_name = "fn_58a40"]
    pub fn report_diag_failure(name: u64, code: u64, msg: u64) -> u64;
    #[link_name = "fn_58ac4"]
    pub fn error_code_text(v: u64) -> u64;
    #[link_name = "fn_58b30"]
    pub fn set_fp3_if_nonzero(a: u64) -> u64;
    #[link_name = "fn_58b60"]
    pub fn env_lookup(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64;
    #[link_name = "fn_5a7a0"]
    pub fn vector_read_register(blk: u64, entry: u64, reg: u64, out: u64) -> i64;
    #[link_name = "fn_5a854"]
    pub fn vector_write_register(blk: u64, entry: u64, reg: u64, v: u64) -> i64;
    #[link_name = "fn_5a908"]
    pub fn timer_base_word() -> u64;
    #[link_name = "fn_5aa28"]
    pub fn return_minus_one(text: u64);
    #[link_name = "fn_5aa30"]
    pub fn return_zero_a(a0: u64) -> u64;
    #[link_name = "fn_5aa80"]
    pub fn cpu_number() -> u64;
    #[link_name = "fn_5ab14"]
    pub fn set_led(a0: u64);
    #[link_name = "fn_5ab98"]
    pub fn write_node_indexed_register(node: u64, reg: u64, v: u64) -> u64;
    #[link_name = "fn_5ac1c"]
    pub fn node_number_5ac1c() -> u64;
    /// The real-time counter in microseconds.
    #[link_name = "fn_5ad4c"]
    pub fn usec_now() -> u64;
    #[link_name = "fn_5ad88"]
    pub fn delay_usec(us: u64) -> u64;
    #[link_name = "fn_5ae10"]
    pub fn read_epc() -> u64;
    #[link_name = "fn_5ae1c"]
    pub fn read_bad_vaddr() -> u64;
    #[link_name = "fn_5ae28"]
    pub fn read_cause_5ae28() -> u64;
    #[link_name = "fn_5ae34"]
    pub fn read_lladdr() -> u64;
    #[link_name = "fn_5ae40"]
    pub fn write_lladdr(v: u64);
    #[link_name = "fn_5ae70"]
    pub fn save_context(buf: u64) -> u64;
    /// Arms the bus-error catcher: stores the old handler in `*old` and returns 0, or returns
    #[link_name = "fn_5aee4"]
    pub fn set_handler(buf: u64, old: u64) -> u64;
    #[link_name = "fn_5af4c"]
    pub fn set_handler_plain(old: u64);
    #[link_name = "fn_5af80"]
    pub fn run_on_stack_then_take_largest(list: u64, entry: u64, stack: u64, arg: u64) -> u64;
}
