//! Routines of stages the firmware does not rebuild yet, under the module
//! map's names. Each stops the machine where it is called, so reaching one
//! is visible rather than silently skipped.

macro_rules! later {
    ($($name:ident($($a:ident: $t:ty),*) $(-> $r:ty)?;)*) => {$(
        pub fn $name($(_: $t),*) $(-> $r)? {
            let _ = ($(stringify!($a),)*);
            crate::unreached(stringify!($name))
        }
    )*};
}

pub mod monitor_commands {
    later! {
        version_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        init_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_command_helper_39980(a: u32, b: u32, c: u32, d: u32) -> u32;
        reboot_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03e0d4(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03e160(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03e30c(a: u32, b: u32, c: u32, d: u32) -> u32;
        print_usage(a: u32, b: u32, c: u32, d: u32) -> u32;
        help_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03e4c8(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03f350(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03f644(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03f734(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_03f7f8(a: u32, b: u32, c: u32, d: u32) -> u32;
        auto_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        exit_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_046e00(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_046e98(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_commands_fn_046eb8(a: u32, b: u32, c: u32, d: u32) -> u32;
        ls_command(a: u32, b: u32, c: u32, d: u32) -> u32;
        monitor_command_loop(a: u32, b: *const u8, c: u32, d: u32) -> u32;
    }
    /// The monitor's command table, which is empty until the monitor is rebuilt.
    pub fn command_table() -> u32 {
        static TABLE: [u32; 4] = [0; 4];
        TABLE.as_ptr() as u32
    }
}

pub mod boot_start_system {
    later! {
        boot_start_system_fn_047570(a: u32, b: u32, c: u32, d: u32) -> u32;
        boot_start_system_fn_047740(a: u32, b: u32, c: u32, d: u32) -> u32;
        boot_start_system_fn_047cc0(a: u32, b: u32, c: u32, d: u32) -> u32;
        boot_start_system_fn_048d30(a: u32, b: u32, c: u32, d: u32) -> u32;
        boot_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        single_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        go_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        start_system(a: u32, b: u32, c: *const u8) -> u32;
        boot_start_system_fn_045d80(level: u32, fmt: *const u8, a: u32) -> u32;
    }
}

pub mod password {
    later! {
        unlisted_code_025a4c(a: u32, b: u32, c: u32, d: u32) -> u32;
        password_fn_025cf8(a: u32, b: u32, c: u32, d: u32) -> u32;
        password_fn_025edc(a: u32, b: u32, c: u32, d: u32) -> u32;
        password_fn_026060(a: u32, b: u32, c: u32, d: u32) -> u32;
        password_fn_0260a8(a: u32, b: u32, c: u32, d: u32) -> u32;
        passwd_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        resetpw_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        check_prom_password() -> u32;
    }
}

pub mod memory_commands {
    later! {
        set_memory(a: u32, b: u32, c: u32, d: u32) -> u32;
        get_memory(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_00b9c0(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_00b9f4(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_00bb3c(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_00be10(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_00be40(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_015e80(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_015f50(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_016014(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_0161ec(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_016230(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_0162cc(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_0163a0(a: u32, b: u32, c: u32, d: u32) -> u32;
        memory_commands_fn_023ca0(a: u32, b: u32, c: u32, d: u32) -> u32;
        checksum_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        dump_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        fill_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        get_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        put_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
    }
}

pub mod env_commands {
    later! {
        private_vector_1(a: u32, b: u32, c: u32, d: u32) -> u32;
        env_commands_fn_00b350(a: u32, b: u32, c: u32, d: u32) -> u32;
        env_commands_fn_00b4c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        env_commands_fn_00b4f8(a: u32, b: u32, c: u32, d: u32) -> u32;
        printenv_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        resetenv_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        setenv_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        unsetenv_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
    }
}

pub mod hinv {
    later! {
        hinv_fn_03f830(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_03f8b4(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_03f954(a: u32, b: u32, c: u32, d: u32) -> u32;
        print_component_data(a: u32, b: u32, c: u32, d: u32) -> u32;
        print_component_raw(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_print_summary(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_040778(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_0455d0(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_045644(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_fn_0456e4(a: u32, b: u32, c: u32, d: u32) -> u32;
        hinv_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
    }
}

pub mod mace_ec {
    later! {
        ec_reset_interface(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_mdio_read(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_0075b4(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_007650(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_mdio_probe(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_007834(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_007c2c(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_00803c(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_0083a8(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_ioctl(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_ioctl_0087d0(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_008838(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_0088ec(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_008cd4(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_open(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_close(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_009010(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_helper_a(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_helper_b(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_phy_name(a: u32, b: u32, c: u32, d: u32) -> u32;
        ec_build_peripheral(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_install(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_009328(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_009330(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_fn_0094c0(a: u32, b: u32, c: u32, d: u32) -> u32;
        mace_ec_test(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod trap_vectors {
    later! {
        reset_exception_state();
    }
}

pub mod scsi_adaptec {
    later! {
        adp78_earlyinit(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp78attach(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp78detach(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_0194b4(a: u32, b: u32, c: u32, d: u32) -> u32;
        allocsubchannel(a: u32, b: u32, c: u32, d: u32) -> u32;
        freesubchannel(a: u32, b: u32, c: u32, d: u32) -> u32;
        doscsi(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_019868(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_019914(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_i(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_inq(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_inq_019ac4(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_poll_command_complete(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_scb_completed(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_a(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_b(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp78_reset_chip(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_pci_write_cfg(a: u32, b: u32, c: u32, d: u32) -> u32;
        init_cfp_struct(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp78_set_host_id(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_h(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_cache_inval_for_dma(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_dma_mapbp(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_dma_map(a: u32, b: u32, c: u32, d: u32) -> u32;
        convert_hastatus(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01ab50(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01abc0(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_reset_channel_and_bus(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_pci_read_helper(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01af78(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01afb0(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01afe8(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_01b014(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01b030(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_reset_channel(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01b2a0(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01b424(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_reset_bus_helper(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01b654(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01b6e0(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_targetabort(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01ba20(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_01ba30(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01ba4c(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_setneednego(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_negotiate(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01bf20(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_syncnego(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_widenego(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_extmsgi(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01ca30(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_handlemsgi(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_int_selto(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01cea4(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_intfree(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d048(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d088(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_01d198(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_pause_sequencer(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_clear_error_bit(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d2b8(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_read_intstat(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_helper_j(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d458(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_logfast20map(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_optima_enque(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d870(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01d904(a: u32, b: u32, c: u32, d: u32) -> u32;
        ph_optimacmdcomplete(a: u32, b: u32, c: u32, d: u32) -> u32;
        optimarequestsense(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_01dc9c(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_helper_k(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01dce8(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_return_stub_01dd28(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_optima_ptr_arrays(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_01deec(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_mov_ptr_to_scratch(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01e028(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_add_scsi_adapter_node(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01e43c(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_01e4a8(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_scan_targets(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_scb_dispatch(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_0245d0(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_abnormal_interrupt(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_c(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_stub_d(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_helper_e(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_helper_f(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_024b84(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_024bb0(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_024bd0(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_024c08(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_isr_helper(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_024dd0(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_helper_g(a: u32, b: u32, c: u32, d: u32) -> u32;
        scsi_adaptec_fn_024eac(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_swizzle_helper(a: u32, b: u32, c: u32, d: u32) -> u32;
        osm_swizzle(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_read_u8(a: u32, b: u32, c: u32, d: u32) -> u32;
        adp_write_u8(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_return_stub_025874(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod libc_endian_cksum {
    later! {
        unlisted_return_stub_04100c(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_041028(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}
