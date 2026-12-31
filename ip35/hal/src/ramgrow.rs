//! Gives NT the RAM past what the stage described: in phase 0, before the kernel reads `NonPagedPoolSize` from the hive the loader
//! left in memory, sets it and grows the loader's memory list. From 4092 MiB on, NT's default pool size stops it.

/// The pool set over a 0.
pub const POOL_BYTES: u32 = 48 << 20;
/// A user's own size that NT keeps (it replaces one under 256 KiB) and that leaves the 128 MiB pool room to expand.
const OWN_POOL: core::ops::RangeInclusive<u32> = (256 << 10)..=(96 << 20);
const FREE: u32 = 2;

/// A `LIST_ENTRY`.
#[repr(C)]
pub struct Link {
    pub next: *mut Link,
    pub prev: *mut Link,
}

/// The loader's `MEMORY_ALLOCATION_DESCRIPTOR`.
#[repr(C)]
pub struct Descriptor {
    pub link: Link,
    pub typ: u32,
    pub base: u32,
    pub pages: u32,
}

const BINS: usize = 0x1000;
/// regf: a value length with this bit set keeps the data in the offset field itself.
const INLINE: u32 = 1 << 31;

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Where the allocated cell at `off` in the bins holds its data.
fn cell(hive: &[u8], off: u32) -> Option<usize> {
    let at = BINS.checked_add(off as usize)?;
    ((u32_at(hive, at)? as i32) < 0).then_some(at + 4)
}

/// Whether the name at `at`, one byte a character when `narrow` and UTF-16 otherwise, is `name` in any case.
fn named(hive: &[u8], at: usize, len: u16, narrow: bool, name: &[u8]) -> bool {
    let step = if narrow { 1 } else { 2 };
    usize::from(len) == name.len() * step
        && name.iter().enumerate().all(|(i, c)| {
            let got = if narrow { hive.get(at + i).map(|&b| u16::from(b)) } else { u16_at(hive, at + 2 * i) };
            got.and_then(|g| u8::try_from(g).ok()).is_some_and(|g| g.eq_ignore_ascii_case(c))
        })
}

/// The key `name` in the subkey list at `list`; `depth` stops an `ri` that names itself.
fn in_list(hive: &[u8], list: u32, name: &[u8], depth: u8) -> Option<u32> {
    let at = cell(hive, list)?;
    let sig = hive.get(at..at + 2)?;
    let entry = if sig == b"lf" || sig == b"lh" { 8 } else { 4 };
    (0..usize::from(u16_at(hive, at + 2)?)).find_map(|i| {
        let item = u32_at(hive, at + 4 + i * entry)?;
        if sig == b"ri" {
            return in_list(hive, item, name, depth.checked_sub(1)?);
        }
        let k = cell(hive, item)?;
        let narrow = u16_at(hive, k + 2)? & 0x20 != 0;
        (hive.get(k..k + 2)? == b"nk" && named(hive, k + 0x4c, u16_at(hive, k + 0x48)?, narrow, name)).then_some(item)
    })
}

fn subkey(hive: &[u8], key: u32, name: &[u8]) -> Option<u32> {
    let k = cell(hive, key)?;
    if hive.get(k..k + 2)? != b"nk" || u32_at(hive, k + 0x14)? == 0 {
        return None;
    }
    in_list(hive, u32_at(hive, k + 0x1c)?, name, 1)
}

/// Where the four bytes of `key`'s DWORD value `name` are; NT keeps them in the value's cell.
fn dword(hive: &[u8], key: u32, name: &[u8]) -> Option<usize> {
    let k = cell(hive, key)?;
    if hive.get(k..k + 2)? != b"nk" {
        return None;
    }
    let count = u32_at(hive, k + 0x24)? as usize;
    let list = cell(hive, u32_at(hive, k + 0x28)?)?;
    (0..count.min(hive.len() / 4)).find_map(|i| {
        let v = cell(hive, u32_at(hive, list + 4 * i)?)?;
        let narrow = u16_at(hive, v + 0x10)? & 1 != 0;
        let found = hive.get(v..v + 2)? == b"vk"
            && named(hive, v + 0x14, u16_at(hive, v + 2)?, narrow, name)
            && u32_at(hive, v + 4)? == INLINE | 4
            && u32_at(hive, v + 0xc)? == 4;
        (found && hive.len() >= v + 12).then_some(v + 8)
    })
}

/// The offset in `hive` of the `NonPagedPoolSize` data the kernel will read: the control set `Select\Current` names, as its
/// `CmGetSystemControlValues` finds it.
pub fn pool_value(hive: &[u8]) -> Option<usize> {
    if hive.get(..4)? != b"regf" {
        return None;
    }
    let root = u32_at(hive, 0x24)?;
    let current = u32_at(hive, dword(hive, subkey(hive, root, b"Select")?, b"Current")?)?;
    if current > 999 {
        return None;
    }
    let mut set = *b"ControlSet000";
    for (i, c) in set[10..].iter_mut().enumerate() {
        *c = b'0' + (current / [100, 10, 1][i] % 10) as u8;
    }
    let path: [&[u8]; 4] = [&set, b"Control", b"Session Manager", b"Memory Management"];
    let key = path.iter().try_fold(root, |k, name| subkey(hive, k, name))?;
    dword(hive, key, b"NonPagedPoolSize")
}

/// Grows the highest free descriptor by `pages` if it ends at `end` and `hive` can bound the pool; `Some` holds any offset to zero.
/// # Safety
/// `head` heads a list of `Descriptor`s.
pub unsafe fn grow(head: *const Link, hive: &mut [u8], (end, pages): (u32, u32)) -> Option<Option<usize>> {
    let mut last: Option<*mut Descriptor> = None;
    let mut at = (*head).next;
    while !core::ptr::eq(at, head) {
        let d = at.cast::<Descriptor>();
        if (*d).typ == FREE && last.is_none_or(|l| (*d).base > (*l).base) {
            last = Some(d);
        }
        at = (*at).next;
    }
    let last = last.filter(|&d| (*d).base.checked_add((*d).pages) == Some(end))?;
    let value = pool_value(hive)?;
    let restore = match u32_at(hive, value)? {
        0 => {
            hive[value..value + 4].copy_from_slice(&POOL_BYTES.to_le_bytes());
            Some(value)
        }
        own if OWN_POOL.contains(&own) => None,
        _ => return None,
    };
    (*last).pages += pages;
    Some(restore)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::boxed::Box;
    use std::vec;
    use std::vec::Vec;

    /// A hive of one bin, cells appended as they are made.
    struct Build(Vec<u8>);

    impl Build {
        fn new() -> Build {
            let mut h = vec![0u8; 0x1020];
            h[..4].copy_from_slice(b"regf");
            h[0x1000..0x1004].copy_from_slice(b"hbin");
            Build(h)
        }
        fn cell(&mut self, data: &[u8]) -> u32 {
            let off = (self.0.len() - 0x1000) as u32;
            let len = (data.len() + 4 + 7) & !7;
            self.0.extend_from_slice(&(-(len as i32)).to_le_bytes());
            self.0.extend_from_slice(data);
            self.0.resize(0x1000 + off as usize + len, 0);
            off
        }
        fn value(&mut self, name: &str, data: u32) -> u32 {
            let mut c = vec![0u8; 0x14];
            c[..2].copy_from_slice(b"vk");
            c[2..4].copy_from_slice(&(name.len() as u16).to_le_bytes());
            c[4..8].copy_from_slice(&0x8000_0004u32.to_le_bytes());
            c[8..12].copy_from_slice(&data.to_le_bytes());
            c[12..16].copy_from_slice(&4u32.to_le_bytes());
            c[16..18].copy_from_slice(&1u16.to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            self.cell(&c)
        }
        /// A key; its subkeys go through an `ri` of one `lf` when `ri` is set, as large NT hives do.
        fn key(&mut self, name: &str, keys: &[u32], values: &[u32], ri: bool) -> u32 {
            let mut subkeys = u32::MAX;
            if !keys.is_empty() {
                let mut lf = vec![b'l', b'f'];
                lf.extend_from_slice(&(keys.len() as u16).to_le_bytes());
                for k in keys {
                    lf.extend_from_slice(&k.to_le_bytes());
                    lf.extend_from_slice(&[0; 4]);
                }
                subkeys = self.cell(&lf);
                if ri {
                    let mut c = vec![b'r', b'i', 1, 0];
                    c.extend_from_slice(&subkeys.to_le_bytes());
                    subkeys = self.cell(&c);
                }
            }
            let list: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
            let list = if values.is_empty() { u32::MAX } else { self.cell(&list) };
            let mut c = vec![0u8; 0x4c];
            c[..2].copy_from_slice(b"nk");
            c[2..4].copy_from_slice(&0x20u16.to_le_bytes());
            c[0x14..0x18].copy_from_slice(&(keys.len() as u32).to_le_bytes());
            c[0x1c..0x20].copy_from_slice(&subkeys.to_le_bytes());
            c[0x24..0x28].copy_from_slice(&(values.len() as u32).to_le_bytes());
            c[0x28..0x2c].copy_from_slice(&list.to_le_bytes());
            c[0x48..0x4a].copy_from_slice(&(name.len() as u16).to_le_bytes());
            c.extend_from_slice(name.as_bytes());
            self.cell(&c)
        }
        /// `ControlSet001` holds `first`, `ControlSet002` holds `second`; `None` leaves the value out.
        fn system(current: u32, first: Option<u32>, second: Option<u32>) -> Vec<u8> {
            let mut b = Build::new();
            let mut sets = Vec::new();
            for (name, pool) in [("ControlSet001", first), ("ControlSet002", second)] {
                let other = b.value("PagedPoolSize", 0);
                let mut values = vec![other];
                if let Some(v) = pool {
                    values.push(b.value("NonPagedPoolSize", v));
                }
                let mm = b.key("Memory Management", &[], &values, false);
                let sm = b.key("Session Manager", &[mm], &[], false);
                let control = b.key("Control", &[sm], &[], true);
                sets.push(b.key(name, &[control], &[], false));
            }
            let current = b.value("Current", current);
            let select = b.key("Select", &[], &[current], false);
            sets.push(select);
            let root = b.key("$$$PROTO.HIV", &sets, &[], false);
            b.0[0x24..0x28].copy_from_slice(&root.to_le_bytes());
            b.0
        }
    }

    fn pool(hive: &[u8]) -> Option<u32> {
        pool_value(hive).map(|at| u32::from_le_bytes(hive[at..at + 4].try_into().unwrap()))
    }

    #[test]
    fn the_value_is_the_current_control_sets() {
        assert_eq!(pool(&Build::system(1, Some(11), Some(22))), Some(11));
        assert_eq!(pool(&Build::system(2, Some(11), Some(22))), Some(22));
    }

    #[test]
    fn no_value_where_the_kernel_would_read_none() {
        assert_eq!(pool(&Build::system(1, None, Some(22))), None, "the other set's does not count");
        assert_eq!(pool(&Build::system(3, Some(11), Some(22))), None, "no such control set");
        let good = Build::system(1, Some(11), None);
        for len in 0..good.len() {
            // a short or damaged hive never panics
            let _ = pool_value(&good[..len]);
        }
        assert_eq!(pool(&good), Some(11));
        assert_eq!(pool(&[0u8; 0x2000]), None);
    }

    /// The loader's list: `(type, base, pages)` in order, linked to a head.
    struct List {
        head: Box<Link>,
        descs: Vec<Box<Descriptor>>,
    }

    fn list(d: &[(u32, u32, u32)]) -> List {
        let mut head = Box::new(Link { next: core::ptr::null_mut(), prev: core::ptr::null_mut() });
        let mut descs: Vec<Box<Descriptor>> = d.iter().map(|&(typ, base, pages)| Box::new(Descriptor { link: Link { next: core::ptr::null_mut(), prev: core::ptr::null_mut() }, typ, base, pages })).collect();
        let end = &mut *head as *mut Link;
        let mut next = end;
        for d in descs.iter_mut().rev() {
            d.link.next = next;
            next = &mut d.link;
        }
        head.next = next;
        List { head, descs }
    }

    const END: u32 = 4080 << 8;
    const MORE: (u32, u32) = (END, 4108 << 8);

    fn run(value: Option<u32>, descs: &[(u32, u32, u32)]) -> (bool, Option<u32>, Vec<u32>) {
        let l = list(descs);
        let mut hive = Build::system(1, value, None);
        let grown = unsafe { grow(&*l.head, &mut hive, MORE) };
        (grown.is_some(), grown.flatten().map(|at| u32::from_le_bytes(hive[at..at + 4].try_into().unwrap())), l.descs.iter().map(|d| d.pages).chain(pool(&hive)).collect())
    }

    // out of address order, as the loader's list is after it allocates
    const DESCS: &[(u32, u32, u32)] = &[(2, 0x20001, END - 0x20001), (2, 0x600, 0x100), (6, 0, 2)];

    #[test]
    fn a_zero_is_replaced_and_marked_to_put_back_and_the_last_free_descriptor_grows() {
        assert_eq!(run(Some(0), DESCS), (true, Some(48 << 20), vec![END - 0x20001 + (4108 << 8), 0x100, 2, 48 << 20]));
    }

    #[test]
    fn a_users_own_size_is_kept_and_grows_only_well_under_the_maximum() {
        for own in [256 << 10, 64 << 20, 96 << 20] {
            assert_eq!(run(Some(own), DESCS), (true, None, vec![END - 0x20001 + (4108 << 8), 0x100, 2, own]));
        }
        for own in [4096, (96 << 20) + 1, 128 << 20, u32::MAX] {
            assert_eq!(run(Some(own), DESCS), (false, None, vec![END - 0x20001, 0x100, 2, own]), "{own:#x}");
        }
    }

    #[test]
    fn nothing_changes_without_the_value_or_when_the_list_ends_elsewhere() {
        assert_eq!(run(None, DESCS), (false, None, vec![END - 0x20001, 0x100, 2]));
        let short = [(2, 0x20001, END - 0x20001 - 1), (6, END - 1, 1)];
        assert_eq!(run(Some(0), &short), (false, None, vec![END - 0x20001 - 1, 1, 0]));
        assert_eq!(run(Some(0), &[(6, 0, END)]), (false, None, vec![END, 0]), "no free memory");
    }
}
