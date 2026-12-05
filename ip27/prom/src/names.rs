//! PROM functions called by name. Each binds to SGI's address symbol `fn_<offset>` that `build.rs`
//! defines, so a call lands where SGI's code is entered (the differential harness hooks it there); the name is
//! the one in subsystems.tsv.

unsafe extern "C" {
    /// The real-time counter in microseconds.
    #[link_name = "fn_5ad4c"]
    pub fn usec_now() -> u64;
    /// Takes lock `bit` of `MD_PERF_CNT0`, waiting up to `timeout` microseconds.
    #[link_name = "fn_546b0"]
    pub fn acquire_lock(bit: u64, timeout: u64) -> i64;
    /// Clears bit `n` of `MD_PERF_CNT0`, which releases the lock taken by `acquire_lock`.
    #[link_name = "fn_556d8"]
    pub fn clear_perf_cnt0_bit(n: u64);
    #[link_name = "fn_54e20"]
    pub fn string_length(s: u64) -> u64;
    /// Waits on a node's junk-bus UART. The I2C routines use it to wait for the bus.
    #[link_name = "fn_3978c"]
    pub fn read_junk_uart_byte(node: u64, allow: u64, out: u64) -> i64;
    #[link_name = "fn_3958c"]
    pub fn i2c_write(nasid: u64, slave: u64, data: u64, len: i64, count: u64, timeout: u64, need_idle: u64) -> i64;
    #[link_name = "fn_39954"]
    pub fn i2c_read(nasid: u64, slave: u64, rx: u64, rx_max: i32, rx_count: u64, rx_extra: i64, timeout: u64, need_idle: u64) -> i64;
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
}
