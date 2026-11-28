//! `HalGetEnvironmentVariable` and `HalSetEnvironmentVariable` over the PROM's environment in the Timekeeper NVRAM, the store the
//! ARC stage reads at start: what Setup writes (`OSLOADER` and the rest) is what the next boot finds. A name the PROM keeps no
//! field for (`LASTKNOWNGOOD`, `LOADIDENTIFIER`) lives in RAM until restart.
use mmio::Io;
use arcfw::env::{ByteMem, Env, Ip27Nvram, Store};

pub const ESUCCESS: u32 = 0;
pub const EIO: u32 = 8;
pub const ENOENT: u32 = 14;
pub const ENOMEM: u32 = 16;

struct Nv<'a, B: Io> {
    b: &'a mut B,
    base: u64,
}

impl<B: Io> ByteMem for Nv<'_, B> {
    fn rd(&mut self, off: u32) -> u8 {
        self.b.read8(self.base + off as u64)
    }
    fn wr(&mut self, off: u32, v: u8) {
        self.b.write8(self.base + off as u64, v)
    }
}

/// Copy `name`'s value and a NUL into `out`; a value that does not fit is cut and gets `ENOMEM`.
pub fn get<B: Io>(b: &mut B, nvram: u64, env: &mut Env, name: &[u8], out: &mut [u8]) -> u32 {
    Ip27Nvram { m: Nv { b, base: nvram } }.load(env);
    let Some(v) = env.get(name) else { return ENOENT };
    let Some(room) = out.len().checked_sub(1) else { return ENOMEM };
    let n = v.len().min(room);
    out[..n].copy_from_slice(&v[..n]);
    out[n] = 0;
    if n < v.len() { ENOMEM } else { ESUCCESS }
}

pub fn set<B: Io>(b: &mut B, nvram: u64, env: &mut Env, name: &[u8], value: &[u8]) -> u32 {
    let mut store = Ip27Nvram { m: Nv { b, base: nvram } };
    store.load(env); // starts a store that is not valid, as the PROM does, before the checksum is updated in place
    if name.is_empty() || name.contains(&b'=') || !env.set(name, value) {
        return ENOMEM;
    }
    store.save(env, name, value);
    ESUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// A byte-addressed NVRAM for the host: reads and writes land in a vector at `BASE`.
    struct Ram(Vec<u8>);
    const BASE: u64 = 0x100;
    impl Io for Ram {
        fn io_read(&mut self, pa: u64, _bytes: u8) -> u64 {
            self.0[(pa - BASE) as usize] as u64
        }
        fn io_write(&mut self, pa: u64, _bytes: u8, v: u64) {
            self.0[(pa - BASE) as usize] = v as u8;
        }
        fn sync(&mut self) {}
    }

    fn get_s(r: &mut Ram, env: &mut Env, name: &[u8]) -> (u32, Vec<u8>) {
        let mut out = [0xaau8; 140];
        let s = get(r, BASE, env, name, &mut out);
        (s, out.iter().take_while(|&&c| c != 0xaa && c != 0).copied().collect())
    }

    #[test]
    fn a_boot_variable_set_is_there_for_the_next_boot() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let path = b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe";
        assert_eq!(set(&mut r, BASE, &mut Env::new(), b"OSLOADER", path), ESUCCESS);
        // a fresh RAM copy, as after a restart: the NVRAM still has it, under any spelling
        assert_eq!(get_s(&mut r, &mut Env::new(), b"osloader"), (ESUCCESS, path.to_vec()));
        let mut stage = Env::new();
        Ip27Nvram { m: Nv { b: &mut r, base: BASE } }.load(&mut stage);
        assert_eq!(stage.get(b"OSLOADER"), Some(&path[..]));
    }

    #[test]
    fn a_name_the_prom_has_no_field_for_is_kept_for_this_boot_only() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        assert_eq!(set(&mut r, BASE, &mut env, b"LASTKNOWNGOOD", b"True"), ESUCCESS);
        assert_eq!(get_s(&mut r, &mut env, b"LASTKNOWNGOOD"), (ESUCCESS, b"True".to_vec()));
        assert_eq!(get_s(&mut r, &mut Env::new(), b"LASTKNOWNGOOD").0, ENOENT);
    }

    #[test]
    fn an_unknown_name_is_enoent_and_a_small_buffer_cuts_the_value() {
        let mut r = Ram(std::vec![0; 0x8000]);
        let mut env = Env::new();
        assert_eq!(get_s(&mut r, &mut env, b"NOSUCH").0, ENOENT);
        set(&mut r, BASE, &mut env, b"OSLOADFILENAME", b"\\WINNT");
        let mut out = [0xffu8; 4];
        assert_eq!(get(&mut r, BASE, &mut env, b"OSLOADFILENAME", &mut out), ENOMEM);
        assert_eq!(out, *b"\\WI\0");
        assert_eq!(set(&mut r, BASE, &mut env, b"A=B", b"1"), ENOMEM);
    }
}
