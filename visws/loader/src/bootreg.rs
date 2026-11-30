//! What the loader reads from the SYSTEM hive: the boot-start drivers in load order, and the NLS table and OEM font names.
//! The ordering rule was checked against the list SGI's loader hands the kernel on the same hive.
use crate::hive::{Hive, Key, Res, Bad};

pub const MAX_DRIVERS: usize = 48;

/// One boot-start service. Text is ASCII; `image_path` is the hive's own UTF-16 bytes (with their NUL) when the service has one.
#[derive(Clone, Copy)]
pub struct Driver<'a> {
    pub key: Text<32>,
    pub group: Text<48>,
    pub image_path: Option<&'a [u8]>,
    /// 1-based position of the service's tag in its group's tag order, or `u32::MAX`.
    pub tag: u32,
    pub error_control: u32,
    order: (u32, u32, u32),
}

#[derive(Clone, Copy)]
pub struct Text<const N: usize> {
    b: [u8; N],
    n: usize,
}

impl<const N: usize> Text<N> {
    pub const fn empty() -> Self {
        Text { b: [0; N], n: 0 }
    }

    pub fn new(s: &[u8]) -> Res<Self> {
        let mut t = Self::empty();
        t.b.get_mut(..s.len()).ok_or(Bad)?.copy_from_slice(s);
        t.n = s.len();
        Ok(t)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
}

/// The current control set's key.
pub fn control_set(h: &Hive) -> Res<Key> {
    let select = h.path(h.root(), b"Select")?.ok_or(Bad)?;
    let cur = h.value(select, b"Current")?.and_then(|v| v.dword()).ok_or(Bad)?;
    let mut name = *b"ControlSet000";
    for (i, d) in [(10, cur / 100 % 10), (11, cur / 10 % 10), (12, cur % 10)] {
        name[i] = b'0' + d as u8;
    }
    h.path(h.root(), &name)?.ok_or(Bad)
}

/// Index of `group` among the strings of a REG_MULTI_SZ, or the string count when it is not there.
fn group_index(list: &[u8], group: &[u8]) -> u32 {
    let mut n = 0;
    let mut cur = [0u8; 48];
    let (mut len, mut ok) = (0usize, true);
    for c in list.chunks_exact(2) {
        if c == [0, 0] {
            if len == 0 {
                break;
            }
            if ok && cur[..len].eq_ignore_ascii_case(group) {
                return n;
            }
            n += 1;
            (len, ok) = (0, true);
        } else if c[1] == 0 && c[0] < 0x80 && len < cur.len() {
            cur[len] = c[0];
            len += 1;
        } else {
            ok = false;
        }
    }
    n
}

/// Start = 0 services by group order, then tag position (no tag last), then hive order; `boot_fs`, the boot volume's file system
/// driver, is added whatever its Start says, with no tag and error control 3.
pub fn boot_drivers<'a>(h: &Hive<'a>, out: &mut [Option<Driver<'a>>; MAX_DRIVERS], boot_fs: &[u8]) -> Res<usize> {
    let cs = control_set(h)?;
    let order = h.path(cs, b"Control\\ServiceGroupOrder")?.and_then(|k| h.value(k, b"List").ok().flatten()).map_or(&[][..], |v| v.data);
    let gol = h.path(cs, b"Control\\GroupOrderList")?;
    let services = h.path(cs, b"Services")?.ok_or(Bad)?;
    let mut n = 0;
    let mut idx = 0;
    h.each_sub(services, |k| {
        idx += 1;
        let mut nb = [0u8; 32];
        let name = h.name(k, &mut nb)?;
        let is_fs = name.eq_ignore_ascii_case(boot_fs);
        let start = h.value(k, b"Start")?.and_then(|v| v.dword());
        if start != Some(0) && !is_fs {
            return Ok(false);
        }
        let mut gb = [0u8; 48];
        let group = match h.value(k, b"Group")? {
            Some(v) => v.ascii(&mut gb).unwrap_or(b""),
            None => b"",
        };
        let tag_val = if is_fs { None } else { h.value(k, b"Tag")?.and_then(|v| v.dword()) };
        let mut tag = u32::MAX;
        if let (Some(t), Some(g)) = (tag_val, gol) {
            if let Some(v) = h.value(g, group)? {
                let words = v.data.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]));
                if let Some(p) = words.skip(1).position(|w| w == t) {
                    tag = p as u32 + 1;
                }
            }
        }
        let image_path = match h.value(k, b"ImagePath")? {
            Some(v) if v.data.len() >= 2 => Some(v.data),
            _ => None,
        };
        let error_control = if is_fs { 3 } else { h.value(k, b"ErrorControl")?.and_then(|v| v.dword()).unwrap_or(1) };
        let d = Driver {
            key: Text::new(name)?,
            group: Text::new(group)?,
            image_path,
            tag,
            error_control,
            order: (group_index(order, group), tag, idx),
        };
        *out.get_mut(n).ok_or(Bad)? = Some(d);
        n += 1;
        Ok(false)
    })?;
    // insertion sort: the list is a few dozen entries
    for i in 1..n {
        let mut j = i;
        while j > 0 && out[j].map(|d| d.order) < out[j - 1].map(|d| d.order) {
            out.swap(j, j - 1);
            j -= 1;
        }
    }
    Ok(n)
}

/// The file names of the tables the kernel needs: the ANSI and OEM code pages, the case table and the OEM font.
#[derive(Clone, Copy)]
pub struct NlsNames {
    pub ansi: Text<16>,
    pub oem: Text<16>,
    pub case: Text<16>,
    pub font: Text<16>,
}

pub fn nls_names(h: &Hive) -> Res<NlsNames> {
    let cs = control_set(h)?;
    let cp = h.path(cs, b"Control\\NLS\\CodePage")?.ok_or(Bad)?;
    let lang = h.path(cs, b"Control\\NLS\\Language")?.ok_or(Bad)?;
    // a value of the key whose name is itself the text of another value
    let indirect = |key: Key, through: &[u8]| -> Res<Text<16>> {
        let mut b = [0u8; 16];
        let id = h.value(key, through)?.and_then(|v| v.ascii(&mut b).map(|s| s.len())).ok_or(Bad)?;
        let mut f = [0u8; 16];
        let name = h.value(key, &b[..id])?.and_then(|v| v.ascii(&mut f)).ok_or(Bad)?;
        Text::new(name)
    };
    let mut fb = [0u8; 16];
    let font = h.value(cp, b"OEMHAL")?.and_then(|v| v.ascii(&mut fb)).ok_or(Bad)?;
    Ok(NlsNames { ansi: indirect(cp, b"ACP")?, oem: indirect(cp, b"OEMCP")?, case: indirect(lang, b"Default")?, font: Text::new(font)? })
}
