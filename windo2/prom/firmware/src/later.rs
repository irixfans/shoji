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
        start_system(a: u32, b: u32, c: *const u8) -> u32;
    }
}

pub mod password {
    later! {
        check_prom_password() -> u32;
    }
}

pub mod gui_toolkit {
    later! {
        gui_toolkit_fn_03bec8(a: *const u8, b: u32, c: u32) -> u32;
        gui_toolkit_fn_03d4e4() -> u32;
        gui_toolkit_fn_03ce0c(a: u32, b: u32, c: u32) -> u32;
        gui_toolkit_fn_03d464(a: u32) -> u32;
        gui_toolkit_fn_03cf2c(a: u32) -> u32;
        gui_toolkit_fn_03cd04(a: u32) -> u32;
        gui_toolkit_fn_03cb9c() -> u32;
        gui_toolkit_fn_03cc80() -> u32;
        gui_toolkit_fn_03d48c() -> u32;
        gui_toolkit_fn_03d4f4() -> u32;
        gui_toolkit_fn_03d580(a: u32, b: u32, c: u32, d: u32) -> u32;
        gui_toolkit_fn_03d67c(a: u32) -> u32;
        gui_toolkit_fn_03d71c(a: u32, b: u32) -> u32;
        gui_toolkit_fn_03d78c(a: u32, b: u32, c: u32) -> u32;
        gui_toolkit_fn_03ed80(a: u32, b: u32) -> u32;
        gui_toolkit_fn_03edf0(a: *const u8, b: u32) -> u32;
        gui_toolkit_fn_048a10() -> u32;
    }
    /// The picture of a menu button: none until the graphical menu is rebuilt (it comes from the
    /// user's image at build time).
    pub fn button_image(_item: u32) -> u32 {
        0
    }
}

pub mod gfx_console_glue {
    later! {
        gfx_console_glue_fn_020290() -> u32;
    }
}

pub mod gfx_crm_driver {
    later! {
        gfx_crm_driver_fn_02fd64(a: *const u8, b: u32) -> u32;
    }
}

pub mod power_off_reset {
    later! {
        power_off(a: u32);
    }
}

pub mod date_time {
    later! {
        rtc_get_time(a: u32);
    }
}

pub mod flash_write {
    later! {
        strlen(area: u32, address: u32, name: *const u8, version: *const u8, pool: u32, length: u32) -> u32;
        flash_write_fn_0396f0(a: u32, b: u32, c: u32) -> u32;
    }
}
