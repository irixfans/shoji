//! Finding a port the way stock `Serial` does: the firmware's SerialController nodes, the debugger's port, the resource
//! claim, and the first free device and COM names.

use core::ffi::c_void;
use core::ptr::{null, null_mut, read_volatile};
use ntglue::{wstr, NtStatus, RtlInitUnicodeString, UnicodeString, SUCCESS};

pub const INTERNAL: u32 = 0;
pub const PCI_BUS: u32 = 5;
pub const CONFLICTING_ADDRESSES: NtStatus = 0xc000_0018u32 as i32;
pub const NAME_COLLISION: NtStatus = 0xc000_0035u32 as i32;
const CM_PORT: u8 = 1;
const CM_INTERRUPT: u8 = 2;
const CM_DEVICE_SPECIFIC: u8 = 5;
const SHARE_DRIVER_EXCLUSIVE: u32 = 2;
const SERIAL_CONTROLLER: u32 = 17;
/// `MaximumInterfaceType`: the bus types the node query walks.
const BUS_TYPES: u32 = 16;
const MAX_NODES: usize = 8;
/// How many names `first_free` tries before it gives up.
pub const MAX_TRIES: u32 = 256;
/// Room for `\Device\<base><n>` and its NUL, in UTF-16 units.
pub const NAME_CAP: usize = 48;

/// A port range as the firmware node (or the chip, where the tree lists none) gives it, untranslated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortNode {
    pub interface: u32,
    pub bus: u32,
    pub start: u64,
    pub len: u32,
    /// The Port descriptor's memory flag: a register window, not I/O ports.
    pub memory: bool,
    /// The node's Interrupt descriptor; none while the tree gives no vector, which keeps the port polled.
    pub irq: Option<Irq>,
}

/// An Interrupt descriptor as `HalGetInterruptVector` takes it: the bus-relative level and vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Irq {
    pub level: u32,
    pub vector: u32,
    /// The descriptor's latched flag; a level-sensitive interrupt is otherwise.
    pub latched: bool,
}

/// The first Port and first Interrupt descriptor of a node's configuration data (a full resource descriptor), on the bus the
/// query found them under. A node with no Port descriptor is no port.
pub fn parse_node(interface: u32, bus: u32, data: &[u8]) -> Option<PortNode> {
    let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?));
    // after the node's own interface and bus: the list's version and revision, the count, then 16-byte descriptors
    let mut at = 16;
    let mut port = None;
    let mut irq = None;
    for _ in 0..word(12)? {
        // data cut short after the port still leaves the port
        let Some(head) = word(at) else { break };
        match head as u8 {
            CM_PORT if port.is_none() => {
                let (lo, hi, len) = (word(at + 4)?, word(at + 8)?, word(at + 12)?);
                port = Some((u64::from(lo) | u64::from(hi) << 32, len, head >> 16 & 1 == 0));
                at += 16;
            }
            CM_INTERRUPT if irq.is_none() => {
                irq = Some(Irq { level: word(at + 4)?, vector: word(at + 8)?, latched: head >> 16 & 1 == 1 });
                at += 16;
            }
            // DeviceSpecific data follows its descriptor
            CM_DEVICE_SPECIFIC => at = at.checked_add(16)?.checked_add(word(at + 4)? as usize)?,
            _ => at = at.checked_add(16)?,
        }
    }
    let (start, len, memory) = port?;
    Some(PortNode { interface, bus, start, len, memory, irq })
}

/// ControllerInformation is the identifier, the configuration data, then the component information: a node's ports are in slot 1.
pub unsafe extern "C" fn collect(
    ctx: *mut c_void,
    _path: *const UnicodeString,
    bus_type: u32,
    bus: u32,
    _bus_info: *const *const u8,
    _ctl_type: u32,
    _ctl: u32,
    ctl_info: *const *const u8,
    _periph_type: u32,
    _periph: u32,
    _periph_info: *const *const u8,
) -> NtStatus {
    let found = &mut *ctx.cast::<Nodes>();
    let info = if ctl_info.is_null() { null() } else { *ctl_info.add(1) };
    if !info.is_null() {
        // KEY_VALUE_FULL_INFORMATION: the data's offset from the start and its length are at 8 and 12
        let at = read_volatile(info.add(8).cast::<u32>()) as usize;
        let len = read_volatile(info.add(12).cast::<u32>()) as usize;
        let node = parse_node(bus_type, bus, core::slice::from_raw_parts(info.add(at), len));
        if let (Some(n), Some(slot)) = (node, found.list.get_mut(found.n)) {
            *slot = n;
            found.n += 1;
        }
    }
    SUCCESS
}

/// Every SerialController node under any bus type, as stock `Serial` finds its ports.
pub unsafe fn nodes() -> Nodes {
    let mut found = Nodes::new();
    let ctl_type = SERIAL_CONTROLLER;
    for bus_type in 0..BUS_TYPES {
        IoQueryDeviceDescription(&bus_type, null(), &ctl_type, null(), null(), null(), collect, (&mut found as *mut Nodes).cast());
    }
    found
}

/// The physical address of the port the kernel debugger uses, the variable's own value (`*KdComPortInUse` in C), or none when 0.
pub unsafe fn debugger_port() -> Option<u32> {
    let port = read_volatile(read_volatile(&raw const KD_COM_PORT_IN_USE));
    (port != 0).then_some(port)
}

/// A name in `buf` as the `UNICODE_STRING` the object manager takes.
pub fn unicode(buf: &[u16; NAME_CAP], len: usize) -> UnicodeString {
    UnicodeString { length: 2 * len as u16, max: 2 * NAME_CAP as u16, buffer: buf.as_ptr() }
}

/// What the claim and the conflict policy need of a port.
pub enum Pick {
    Port(PortNode),
    /// `*KdComPortInUse` is this port: the kernel debugger has it.
    Debugger,
}

/// The node listed for `own`'s range, else `own` itself, unless the debugger has that port.
pub fn pick(nodes: &[PortNode], own: PortNode, debugger: Option<u32>) -> Pick {
    let node = nodes.iter().find(|n| n.start == own.start).copied().unwrap_or(own);
    if debugger.is_some_and(|d| d == node.start as u32) {
        Pick::Debugger
    } else {
        Pick::Port(node)
    }
}

/// The most ports one driver claims and creates.
pub const MAX_PORTS: usize = 8;
/// The count, then per port a full descriptor: interface, bus, version, count and one four-word Port descriptor.
const CLAIM_WORDS: usize = 1 + MAX_PORTS * 8;

/// The resource list `IoReportResourceUsage` takes for a driver's ports, and whether it may override a conflict.
pub struct Claim {
    list: [u32; CLAIM_WORDS],
    len: usize,
    pub override_conflict: bool,
}

impl Claim {
    /// One full descriptor per node, as a node can sit on its own bus. `hal_reported`: the HAL has already claimed the
    /// range, so a conflict with it is expected.
    pub fn new(nodes: impl IntoIterator<Item = PortNode>, hal_reported: bool) -> Claim {
        let mut c = Claim { list: [0; CLAIM_WORDS], len: 1, override_conflict: hal_reported };
        for node in nodes.into_iter().take(MAX_PORTS) {
            let flags = u32::from(!node.memory);
            c.list[0] += 1;
            c.push(&[
                node.interface,
                node.bus,
                0x0001_0001,
                1,
                u32::from(CM_PORT) | SHARE_DRIVER_EXCLUSIVE << 8 | flags << 16,
                node.start as u32,
                (node.start >> 32) as u32,
                node.len,
            ]);
        }
        c
    }

    fn push(&mut self, words: &[u32]) {
        for (slot, &w) in self.list.iter_mut().skip(self.len).zip(words) {
            *slot = w;
        }
        self.len += words.len();
    }

    pub fn words(&self) -> &[u32] {
        self.list.get(..self.len).unwrap_or(&[])
    }
}

/// A port the driver goes on to create: the chip's index for it and the node claimed for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub index: usize,
    pub node: PortNode,
}

/// The ports kept after the debugger's was left out, in the chip's order.
pub struct Chosens {
    list: [Chosen; MAX_PORTS],
    n: usize,
}

impl Chosens {
    pub fn new() -> Chosens {
        let none = Chosen { index: 0, node: PortNode { interface: 0, bus: 0, start: 0, len: 0, memory: false, irq: None } };
        Chosens { list: [none; MAX_PORTS], n: 0 }
    }

    pub fn push(&mut self, c: Chosen) {
        if let Some(slot) = self.list.get_mut(self.n) {
            *slot = c;
            self.n += 1;
        }
    }

    pub fn as_slice(&self) -> &[Chosen] {
        self.list.get(..self.n).unwrap_or(&[])
    }
}

/// The tree's SerialController nodes, as `nodes` found them.
pub struct Nodes {
    list: [PortNode; MAX_NODES],
    n: usize,
}

impl Nodes {
    pub fn new() -> Nodes {
        Nodes { list: [PortNode { interface: 0, bus: 0, start: 0, len: 0, memory: false, irq: None }; MAX_NODES], n: 0 }
    }

    pub fn as_slice(&self) -> &[PortNode] {
        self.list.get(..self.n).unwrap_or(&[])
    }
}

pub type Callout = unsafe extern "C" fn(
    ctx: *mut c_void,
    path: *const UnicodeString,
    bus_type: u32,
    bus: u32,
    bus_info: *const *const u8,
    ctl_type: u32,
    ctl: u32,
    ctl_info: *const *const u8,
    periph_type: u32,
    periph: u32,
    periph_info: *const *const u8,
) -> NtStatus;

extern "C" {
    fn IoQueryDeviceDescription(
        bus_type: *const u32,
        bus: *const u32,
        ctl_type: *const u32,
        ctl: *const u32,
        periph_type: *const u32,
        periph: *const u32,
        callout: Callout,
        ctx: *mut c_void,
    ) -> NtStatus;
    /// The HAL's `KdComPortInUse` through its import slot, which holds the variable's address.
    #[link_name = "__imp_KdComPortInUse"]
    static KD_COM_PORT_IN_USE: *const u32;
    fn IoReportResourceUsage(
        class: *const UnicodeString,
        driver: *mut c_void,
        driver_list: *const u32,
        driver_len: u32,
        device: *mut c_void,
        device_list: *const u32,
        device_len: u32,
        override_conflict: u8,
        conflict: *mut u8,
    ) -> NtStatus;
}

/// Claims the ports for the driver in one report; an overlapping claim that is not overridden is an error.
pub unsafe fn claim_ports(driver: *mut c_void, claim: &Claim) -> Result<(), NtStatus> {
    let words = claim.words();
    call(driver, words.as_ptr(), 4 * words.len() as u32, claim.override_conflict)
}

unsafe fn call(driver: *mut c_void, list: *const u32, len: u32, override_conflict: bool) -> Result<(), NtStatus> {
    let mut class = UnicodeString { length: 0, max: 0, buffer: null() };
    RtlInitUnicodeString(&mut class, wstr!("LOADED SERIAL DRIVER RESOURCES"));
    let mut conflict = 0u8;
    let st = IoReportResourceUsage(&class, driver, list, len, null_mut(), null(), 0, u8::from(override_conflict), &mut conflict);
    if st != SUCCESS {
        Err(st)
    } else if conflict != 0 && !override_conflict {
        Err(CONFLICTING_ADDRESSES)
    } else {
        Ok(())
    }
}

/// Gives back the driver's claim by reporting an empty resource list (a list count of 0).
pub unsafe fn release(driver: *mut c_void) -> Result<(), NtStatus> {
    let none = 0u32;
    call(driver, &none, 4, false)
}

/// Calls `make(n)` for `first`, `first + 1`, ... until it does not report a name collision.
pub fn first_free(first: u32, mut make: impl FnMut(u32) -> NtStatus) -> Result<u32, NtStatus> {
    for n in first..first + MAX_TRIES {
        match make(n) {
            SUCCESS => return Ok(n),
            NAME_COLLISION => {}
            st => return Err(st),
        }
    }
    Err(NAME_COLLISION)
}

/// `parts` and the decimal `n`, NUL-terminated, in `out`; returns the length without the NUL.
pub fn numbered(parts: &[&str], n: u32, out: &mut [u16; NAME_CAP]) -> usize {
    let mut digits = [0u8; 10];
    let mut d = digits.len();
    let mut rest = n;
    while d > 0 {
        d -= 1;
        if let Some(c) = digits.get_mut(d) {
            *c = b'0' + (rest % 10) as u8;
        }
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let text = parts.iter().flat_map(|p| p.as_bytes()).chain(digits.get(d..).unwrap_or(&[]));
    let mut len = 0;
    for (slot, &b) in out.iter_mut().take(NAME_CAP - 1).zip(text) {
        *slot = u16::from(b);
        len += 1;
    }
    if let Some(nul) = out.get_mut(len) {
        *nul = 0;
    }
    len
}
