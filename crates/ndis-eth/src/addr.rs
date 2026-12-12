//! Where a miniport's station address comes from: the user's `NetworkAddress` override, else the
//! machine's own source, else refuse. An address is never made up.

pub type Mac = [u8; 6];

/// Why an address cannot be a station address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Invalid {
    Zero,
    Broadcast,
    Multicast,
}

/// The reason the adapter does not start, for the driver to log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The registry value is not 6 bytes.
    RegistryLength,
    RegistryInvalid(Invalid),
    /// The machine has no source for this adapter, or the driver could not read it.
    NoSource,
    MachineInvalid(Invalid),
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Refusal::RegistryLength => "NetworkAddress is not 6 bytes",
            Refusal::RegistryInvalid(i) => match i {
                Invalid::Zero => "NetworkAddress is all zero",
                Invalid::Broadcast => "NetworkAddress is the broadcast address",
                Invalid::Multicast => "NetworkAddress is a multicast address",
            },
            Refusal::NoSource => "no NetworkAddress and the machine gave no station address",
            Refusal::MachineInvalid(i) => match i {
                Invalid::Zero => "the machine's station address is all zero",
                Invalid::Broadcast => "the machine's station address is the broadcast address",
                Invalid::Multicast => "the machine's station address is a multicast address",
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Registry,
    Machine,
}

/// A station address must be unicast, not zero and not broadcast.
pub fn validate(a: &Mac) -> Result<(), Invalid> {
    if *a == [0; 6] {
        Err(Invalid::Zero)
    } else if *a == [0xff; 6] {
        Err(Invalid::Broadcast)
    } else if a[0] & 1 != 0 {
        Err(Invalid::Multicast)
    } else {
        Ok(())
    }
}

/// Parses `xx:xx:xx:xx:xx:xx` in either case, as the PROM's `eaddr` text; trailing NULs are allowed.
pub fn parse(text: &[u8]) -> Option<Mac> {
    let mut end = text.len();
    while end > 0 && text[end - 1] == 0 {
        end -= 1;
    }
    let t = &text[..end];
    if t.len() != 17 {
        return None;
    }
    let mut out = [0u8; 6];
    for (i, o) in out.iter_mut().enumerate() {
        let p = i * 3;
        if i > 0 && t[p - 1] != b':' {
            return None;
        }
        *o = (hex(t[p])? << 4) | hex(t[p + 1])?;
    }
    Some(out)
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// The registry value wins when the key has one, even a bad one: a user's mistake is reported, not
/// papered over with the machine's address. `machine` is `None` when the source is missing or failed. A value NDIS could not parse never gets here:
/// `NdisReadNetworkAddress` reports it as absent, the same as a missing one.
pub fn resolve(registry: Option<&[u8]>, machine: Option<Mac>) -> Result<(Mac, Source), Refusal> {
    if let Some(r) = registry {
        let a: Mac = r.try_into().map_err(|_| Refusal::RegistryLength)?;
        return validate(&a).map(|_| (a, Source::Registry)).map_err(Refusal::RegistryInvalid);
    }
    match machine {
        Some(a) => validate(&a).map(|_| (a, Source::Machine)).map_err(Refusal::MachineInvalid),
        None => Err(Refusal::NoSource),
    }
}

/// Asks each machine source in order and stops at the first valid address, so a later source (a
/// chip read, say) is not touched once an earlier one answered. When none is valid, the first
/// address any source gave is returned, so its fault is reported rather than hidden.
pub fn first_machine(sources: &mut [&mut dyn FnMut() -> Option<Mac>]) -> Option<Mac> {
    let mut first = None;
    for s in sources.iter_mut() {
        if let Some(a) = s() {
            if validate(&a).is_ok() {
                return Some(a);
            }
            first.get_or_insert(a);
        }
    }
    first
}

/// The station address in the decided order: the registry override, else the machine's sources in
/// turn. The sources are not asked at all when the registry has a value, even a bad one.
pub fn pick(
    registry: Option<&[u8]>,
    sources: &mut [&mut dyn FnMut() -> Option<Mac>],
) -> Result<(Mac, Source), Refusal> {
    let machine = if registry.is_some() { None } else { first_machine(sources) };
    resolve(registry, machine)
}

pub const LIST_HEADER: usize = 8;
pub const LIST_DESC: usize = 16;
pub const TYPE_DEVICE_SPECIFIC: u8 = 5;

/// Interface type and bus number ahead of the partial list in a node's "Configuration Data" registry value.
pub const FULL_DESCRIPTOR_HEADER: usize = 8;

/// The 6-byte device-specific block of an NT `CM_PARTIAL_RESOURCE_LIST`: an 8-byte header with the count at 4, then 16-byte
/// descriptors, a device-specific one followed by its data. The driver asserts the layout against
/// the DDK's.
pub fn from_resource_list(list: &[u8]) -> Option<Mac> {
    let u32_at = |o: usize| Some(u32::from_le_bytes(list.get(o..o + 4)?.try_into().ok()?));
    let mut at = LIST_HEADER;
    for _ in 0..u32_at(4)? {
        let d = list.get(at..at + LIST_DESC)?;
        let mut extra = 0usize;
        if d[0] == TYPE_DEVICE_SPECIFIC {
            extra = u32_at(at + 4)? as usize;
            if extra == 6 {
                return list.get(at + LIST_DESC..at + LIST_DESC + 6)?.try_into().ok();
            }
        }
        at = at.checked_add(LIST_DESC)?.checked_add(extra)?;
    }
    None
}

/// The block in a hardware-description node's "Configuration Data" value, a full resource descriptor:
/// the loader stores the ARC node's data there. `NdisMQueryAdapterResources` returns c00000bb for this adapter on NT 4.0.
pub fn from_registry_value(value: &[u8]) -> Option<Mac> {
    from_resource_list(value.get(FULL_DESCRIPTOR_HEADER..)?)
}
