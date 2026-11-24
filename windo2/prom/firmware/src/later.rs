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

pub mod env_private {
    later! {
        private_vector_1(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}

pub mod trap_vectors {
    later! {
        reset_exception_state();
    }
}

pub mod libc_endian_cksum {
    later! {
        unlisted_return_stub_04100c(a: u32, b: u32, c: u32, d: u32) -> u32;
        unlisted_code_041028(a: u32, b: u32, c: u32, d: u32) -> u32;
    }
}
