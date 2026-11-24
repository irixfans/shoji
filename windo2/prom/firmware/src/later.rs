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

pub mod menu_actions {
    later! {
        menu_actions_fn_01269c(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_012ec0(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_012ff8(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_0130c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_013304(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_013628(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_0136c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_0136d4(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_013ed8(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_013f00(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_014588(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_014638(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_01466c(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_0147e8(a: u32, b: u32, c: u32, d: u32) -> u32;
        menu_actions_fn_012528() -> u32;
        menu_actions_fn_0125a8() -> u32;
        menu_actions_fn_012678() -> u32;
        menu_actions_fn_0129f4() -> u32;
        menu_actions_fn_012988() -> u32;
        menu_actions_fn_012ac4() -> u32;
    }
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

pub mod date_time {
    later! {
        date_time_fn_00e430(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_time_fn_00e888(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_time_fn_026150(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_time_fn_0263d8(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_02650c(a: u32, b: u32, c: u32, d: u32) -> u32;
        rtc_read_byte_wrapper(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_time_fn_026630(a: u32, b: u32, c: u32, d: u32) -> u32;
        rtc_read_all(a: u32, b: u32, c: u32, d: u32) -> u32;
        rtc_init_clock(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_time_fn_026800(a: u32, b: u32, c: u32, d: u32) -> u32;
        time_to_seconds(a: u32, b: u32, c: u32, d: u32) -> u32;
        date_command(argc: u32, argv: *mut *mut u8, env: u32, table: u32) -> u32;
        rtc_get_time(a: u32);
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

pub mod arcs_loader {
    later! {
        loader_list_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_014858(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_014928(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_01499c(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_014c48(a: u32, b: u32, c: u32, d: u32) -> u32;
        warning(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_014db8(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_014de0(a: u32, b: u32, c: u32, d: u32) -> u32;
        loadbin(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_0154c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_015818(a: u32, b: u32, c: u32, d: u32) -> u32;
        loadit(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_015b08(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_015b64(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_015cc4(a: u32, b: u32, c: u32, d: u32) -> u32;
        arcs_loader_fn_015e2c(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod boot_env_defaults {
    later! {
        check_boot_variables(a: u32, b: u32, c: u32, d: u32) -> u32;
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

pub mod net_stack {
    later! {
        net_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_0204d8(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020518(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020608(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_02072c(a: u32, b: u32, c: u32, d: u32) -> u32;
        ifstrategy(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_0209bc(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020a0c(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020b54(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020bf0(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_driver_dispatch(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_clear_state(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020d88(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020e08(a: u32, b: u32, c: u32, d: u32) -> u32;
        _free_socket(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020f1c(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020fd4(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_020ff0(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_021200(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_021350(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_021520(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_0216f0(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_0217bc(a: u32, b: u32, c: u32, d: u32) -> u32;
        mbuf_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        warning_0251ec(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_025314(a: u32, b: u32, c: u32, d: u32) -> u32;
        arp_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_02685c(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_0268c8(a: u32, b: u32, c: u32, d: u32) -> u32;
        arpwhohas(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_026ba8(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_stack_fn_026e50(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod loader_reloc {
    later! {
        loader_reloc_fn_0217f0(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_02187c(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_0218e8(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_021b48(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_021d88(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_0222d8(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_022414(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_0224dc(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_022534(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_022578(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_0225c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_02272c(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_reloc_fn_022850(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod net_boot {
    later! {
        tftp_init(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_029cd8(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftp_helper(a: u32, b: u32, c: u32, d: u32) -> u32;
        bootpopen(a: u32, b: u32, c: u32, d: u32) -> u32;
        bootpread(a: u32, b: u32, c: u32, d: u32) -> u32;
        bootpclose(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02ad34(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02adfc(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02ae24(a: u32, b: u32, c: u32, d: u32) -> u32;
        bootp(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftp(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftpread(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02b48c(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftprecv(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftpack(a: u32, b: u32, c: u32, d: u32) -> u32;
        tftpabort(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02ba80(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bb54(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bbc0(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bcc0(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bd60(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bed8(a: u32, b: u32, c: u32, d: u32) -> u32;
        net_boot_fn_02bf48(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod loader_elf64 {
    later! {
        loader_elf64_fn_032e00(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_033018(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_033078(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_0335e0(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_033728(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_0343c4(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_0346d0(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_0346f8(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034818(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034870(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034974(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034a70(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034ba8(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034c30(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_034e90(a: u32, b: u32, c: u32, d: u32) -> u32;
        loader_elf64_fn_0353a8(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_return_stub_035810(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod libc_endian_cksum {
    later! {
        unlisted_return_stub_04100c(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_041028(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod boot_device_select {
    later! {
        partition(a: u32, b: u32, c: u32, d: u32) -> u32;
        warning(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}
