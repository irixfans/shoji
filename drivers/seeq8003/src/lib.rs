//! NDIS 3.0 miniport for the Seeq 8003 behind the Indy's HPC3 Ethernet DMA. The
//! ring, interrupt and request logic is in `seeq8003` and `hpc3`; this is the NDIS glue. The
//! rings are uncached shared memory, so nothing is flushed; send copies and
//! completes at once, receive indicates from the ring buffer. One adapter. The station address is the
//! `NetworkAddress` registry value if there is one, else the network node's 6-byte device-specific
//! block; with neither the adapter does not start.
#![no_std]
#![no_builtins]

use core::cell::Cell;
use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr::{self, addr_of_mut};

use hpc3::{Layout, Regs};
use mmio::Block as RegBlock;
use ndis_eth::addr::{self, Mac, Source};
use ndis_eth::{self as info, Adapter as InfoAdapter, Consts, Oid, Profile, Reply, Set, SetError, Settings};
use seeq8003::enet::{Block, Nic, Rx, Shared, HEADER, MAX_FRAME, RING, SHARED_BYTES, SLOT};
use seeq8003::enet_cfg;
use nt_bindings::kernel as nk;
use nt_bindings::ndis as nd;
use ntglue::dbg;

mod abi;

const NAME: &str = "seeq8003";

/// HPC3 offsets the windows start at, for `RegBlock`'s block-relative offsets.
const CHANNELS_BASE: u32 = Layout::ENET.dma;
const CHIP_BASE: u32 = Layout::ENET.wd;

/// NDIS version the miniport declares, major in the high byte.
const NDIS_VERSION: u16 = 0x0300;

const OIDS: [(u32, Oid); 32] = [
    (nd::OID_GEN_SUPPORTED_LIST, Oid::SupportedList),
    (nd::OID_GEN_HARDWARE_STATUS, Oid::HardwareStatus),
    (nd::OID_GEN_MEDIA_SUPPORTED, Oid::MediaSupported),
    (nd::OID_GEN_MEDIA_IN_USE, Oid::MediaInUse),
    (nd::OID_GEN_MAXIMUM_LOOKAHEAD, Oid::MaximumLookahead),
    (nd::OID_GEN_MAXIMUM_FRAME_SIZE, Oid::MaximumFrameSize),
    (nd::OID_GEN_LINK_SPEED, Oid::LinkSpeed),
    (nd::OID_GEN_TRANSMIT_BUFFER_SPACE, Oid::TransmitBufferSpace),
    (nd::OID_GEN_RECEIVE_BUFFER_SPACE, Oid::ReceiveBufferSpace),
    (nd::OID_GEN_TRANSMIT_BLOCK_SIZE, Oid::TransmitBlockSize),
    (nd::OID_GEN_RECEIVE_BLOCK_SIZE, Oid::ReceiveBlockSize),
    (nd::OID_GEN_VENDOR_ID, Oid::VendorId),
    (nd::OID_GEN_VENDOR_DESCRIPTION, Oid::VendorDescription),
    (nd::OID_GEN_CURRENT_PACKET_FILTER, Oid::CurrentPacketFilter),
    (nd::OID_GEN_CURRENT_LOOKAHEAD, Oid::CurrentLookahead),
    (nd::OID_GEN_DRIVER_VERSION, Oid::DriverVersion),
    (nd::OID_GEN_MAXIMUM_TOTAL_SIZE, Oid::MaximumTotalSize),
    (nd::OID_GEN_PROTOCOL_OPTIONS, Oid::ProtocolOptions),
    (nd::OID_GEN_MAC_OPTIONS, Oid::MacOptions),
    (nd::OID_GEN_MEDIA_CONNECT_STATUS, Oid::MediaConnectStatus),
    (nd::OID_GEN_XMIT_OK, Oid::XmitOk),
    (nd::OID_GEN_RCV_OK, Oid::RcvOk),
    (nd::OID_GEN_XMIT_ERROR, Oid::XmitError),
    (nd::OID_GEN_RCV_ERROR, Oid::RcvError),
    (nd::OID_GEN_RCV_NO_BUFFER, Oid::RcvNoBuffer),
    (nd::OID_802_3_PERMANENT_ADDRESS, Oid::PermanentAddress),
    (nd::OID_802_3_CURRENT_ADDRESS, Oid::CurrentAddress),
    (nd::OID_802_3_MULTICAST_LIST, Oid::MulticastList),
    (nd::OID_802_3_MAXIMUM_LIST_SIZE, Oid::MaximumListSize),
    (nd::OID_802_3_RCV_ERROR_ALIGNMENT, Oid::RcvErrorAlignment),
    (nd::OID_802_3_XMIT_ONE_COLLISION, Oid::XmitOneCollision),
    (nd::OID_802_3_XMIT_MORE_COLLISIONS, Oid::XmitMoreCollisions),
];

const fn supported() -> [u32; OIDS.len()] {
    let mut n = [0; OIDS.len()];
    let mut i = 0;
    while i < OIDS.len() {
        n[i] = OIDS[i].0;
        i += 1;
    }
    n
}
static SUPPORTED: [u32; OIDS.len()] = supported();

const PROFILE: Profile = Profile { vendor: b"SGI HPC3 Seeq 8003 Ethernet\0", link_speed: 100_000, buffer_space: (RING * SLOT) as u32, block_size: SLOT as u32 };

/// The register windows from NDIS. `Layout` offsets are from the HPC3 block, so
/// the window is chosen by range and rebased; accesses are plain volatile.
struct NtBackend {
    chan: *mut u8,
    chip: *mut u8,
}

impl NtBackend {
    fn at(&self, off: u32) -> *mut u8 {
        let (w, base) = if off >= CHIP_BASE { (self.chip, CHIP_BASE) } else { (self.chan, CHANNELS_BASE) };
        unsafe { w.add((off - base) as usize) }
    }
}

impl RegBlock for NtBackend {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { self.at(off).read_volatile() }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { self.at(off).write_volatile(v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { self.at(off).cast::<u32>().read_volatile() }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { self.at(off).cast::<u32>().write_volatile(v) }
    }
    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
    fn stall_us(&mut self, us: u32) {
        unsafe { nk::KeStallExecutionProcessor(us) }
    }
}

/// The ring block is uncached, so there is nothing to flush.
struct Uncached;

impl Shared for Uncached {
    fn sync(&mut self, _: usize, _: usize) {}
}

struct Mapped {
    va: *mut c_void,
    len: u32,
}

struct Adapter {
    handle: nd::NDIS_HANDLE,
    nic: Nic<NtBackend, Uncached>,
    settings: Settings,
    interrupt: nd::NDIS_MINIPORT_INTERRUPT,
    chan: Mapped,
    chip: Mapped,
    shared_va: *mut c_void,
    shared_pa: nd::NDIS_PHYSICAL_ADDRESS,
    shared_len: u32,
    send_stalled: bool,
    /// The frame being indicated, for `TransferData`.
    cur_rx: Option<Rx>,
}

// In .data, not .bss: the NT 3.5 linker gives .bss a raw size and no file
// offset, which the loader may not take (unverified); zeros cost 0.6 KiB.
#[link_section = ".data"]
static mut ADAPTER: MaybeUninit<Adapter> = MaybeUninit::zeroed();
#[link_section = ".data"]
static mut LIVE: bool = false;

unsafe fn adapter<'a>(ctx: nd::NDIS_HANDLE) -> &'a mut Adapter {
    &mut *(ctx as *mut Adapter)
}

/// Run `f` with the interrupt held off: NDIS's way to share registers with
/// the ISR.
unsafe fn locked<F: FnOnce(&mut Nic<NtBackend, Uncached>) -> R, R>(a: &mut Adapter, f: F) -> R {
    struct Call<F, R> {
        nic: *mut Nic<NtBackend, Uncached>,
        f: Option<F>,
        r: Option<R>,
    }
    unsafe extern "C" fn run<F: FnOnce(&mut Nic<NtBackend, Uncached>) -> R, R>(c: nd::PVOID) -> nd::BOOLEAN {
        let c = &mut *(c as *mut Call<F, R>);
        if let Some(f) = c.f.take() {
            c.r = Some(f(&mut *c.nic));
        }
        1
    }
    let mut call = Call { nic: &mut a.nic, f: Some(f), r: None };
    nd::NdisMSynchronizeWithInterrupt(
        &mut a.interrupt,
        run::<F, R> as *const () as nd::PVOID,
        &mut call as *mut Call<F, R> as nd::PVOID,
    );
    call.r.unwrap_unchecked()
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> i32 {
    let mut wrapper: nd::NDIS_HANDLE = ptr::null_mut();
    nd::NdisInitializeWrapper(&mut wrapper, driver, registry, ptr::null_mut());
    let mut c: nd::NDIS30_MINIPORT_CHARACTERISTICS = core::mem::zeroed();
    c.MajorNdisVersion = (NDIS_VERSION >> 8) as u8;
    c.MinorNdisVersion = NDIS_VERSION as u8;
    c.CheckForHangHandler = Some(mp_check_for_hang);
    c.HaltHandler = Some(mp_halt);
    c.HandleInterruptHandler = Some(mp_handle_interrupt);
    c.InitializeHandler = Some(mp_initialize);
    c.ISRHandler = Some(mp_isr);
    c.QueryInformationHandler = Some(mp_query);
    c.ResetHandler = Some(mp_reset);
    c.__bindgen_anon_1.SendHandler = Some(mp_send);
    c.SetInformationHandler = Some(mp_set);
    c.__bindgen_anon_2.TransferDataHandler = Some(mp_transfer_data);
    let st = nd::NdisMRegisterMiniport(
        wrapper,
        (&mut c as *mut nd::NDIS30_MINIPORT_CHARACTERISTICS).cast(),
        size_of::<nd::NDIS30_MINIPORT_CHARACTERISTICS>() as u32,
    );
    if st != status(nd::K_NDIS_STATUS_SUCCESS) {
        nd::NdisTerminateWrapper(wrapper, ptr::null_mut());
    }
    st
}

fn status(k: impl Into<i64>) -> nd::NDIS_STATUS {
    k.into() as nd::NDIS_STATUS
}

const OK: nd::NDIS_STATUS = 0;

/// The adapter's resources: what the configuration tree gave, with the
/// Indy's own values for anything it left out.
struct Found {
    channels: (u32, u32),
    chip: (u32, u32),
    irq: (u32, u32),
    /// The node's station address block, which comes after the registry override.
    node_mac: Option<Mac>,
}

/// The network node's configuration data, copied out by `node_callout`.
struct NodeData {
    buf: [u8; 128],
    len: usize,
}

/// ControllerInformation is the identifier, the configuration data, then the component information: the data is in slot 1.
unsafe extern "C" fn node_callout(
    ctx: *mut c_void,
    _path: *const c_void,
    _bus_type: u32,
    _bus: u32,
    _bus_info: *const *const u8,
    _ctl_type: u32,
    _ctl: u32,
    ctl_info: *const *const u8,
    _periph_type: u32,
    _periph: u32,
    _periph_info: *const *const u8,
) -> i32 {
    let out = &mut *ctx.cast::<NodeData>();
    let info = if ctl_info.is_null() { ptr::null() } else { *ctl_info.add(1) };
    if !info.is_null() && out.len == 0 {
        // KEY_VALUE_FULL_INFORMATION: the data's offset from the start and its length are at 8 and 12
        let at = ptr::read_volatile(info.add(8).cast::<u32>()) as usize;
        let len = (ptr::read_volatile(info.add(12).cast::<u32>()) as usize).min(out.buf.len());
        out.buf[..len].copy_from_slice(core::slice::from_raw_parts(info.add(at), len));
        out.len = len;
    }
    0
}

extern "C" {
    fn IoQueryDeviceDescription(
        bus_type: *const u32,
        bus: *const u32,
        ctl_type: *const u32,
        ctl: *const u32,
        periph_type: *const u32,
        periph: *const u32,
        callout: unsafe extern "C" fn(
            *mut c_void, *const c_void, u32, u32, *const *const u8, u32, u32, *const *const u8, u32, u32, *const *const u8,
        ) -> i32,
        ctx: *mut c_void,
    ) -> i32;
}

/// The firmware tree's network node, under any bus type. NDIS hands a miniport on the internal bus an
/// empty list, so this is where the node's address and windows come from (seen on iris).
unsafe fn node_resources() -> enet_cfg::Resources {
    const NETWORK_CONTROLLER: u32 = 18;
    const BUS_TYPES: u32 = 16;
    let mut node = NodeData { buf: [0; 128], len: 0 };
    let ctl_type = NETWORK_CONTROLLER;
    for bus_type in 0..BUS_TYPES {
        IoQueryDeviceDescription(&bus_type, ptr::null(), &ctl_type, ptr::null(), ptr::null(), ptr::null(), node_callout, (&mut node as *mut NodeData).cast());
    }
    enet_cfg::parse_full(&node.buf[..node.len])
}

unsafe fn find_resources(cfg: nd::NDIS_HANDLE) -> Found {
    let mut buf = [0u32; 64];
    let mut len = size_of::<[u32; 64]>() as u32;
    let mut st: nd::NDIS_STATUS = OK;
    nd::NdisMQueryAdapterResources(&mut st, cfg, buf.as_mut_ptr().cast(), &mut len);
    let bytes = core::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), if st == OK { len as usize } else { 0 });
    let r = enet_cfg::parse(bytes).or(node_resources());
    Found {
        channels: r.channels.unwrap_or(enet_cfg::DEFAULT_CHANNELS),
        chip: r.chip.unwrap_or(enet_cfg::DEFAULT_CHIP),
        irq: r.irq.unwrap_or(enet_cfg::DEFAULT_IRQ),
        node_mac: r.mac,
    }
}

/// The `NetworkAddress` registry value's bytes and length. An unreadable or malformed value looks
/// absent: `NdisReadNetworkAddress` has one failure status for both (unknown which it reports).
unsafe fn registry_value(cfg: nd::NDIS_HANDLE) -> Option<([u8; 16], usize)> {
    let mut st: nd::NDIS_STATUS = OK;
    let mut h: nd::NDIS_HANDLE = ptr::null_mut();
    nd::NdisOpenConfiguration(&mut st, &mut h, cfg);
    if st != OK {
        return None;
    }
    let mut a: *mut c_void = ptr::null_mut();
    let mut len = 0u32;
    nd::NdisReadNetworkAddress(&mut st, &mut a, &mut len, h);
    let mut v = ([0u8; 16], len as usize);
    let found = st == OK && !a.is_null();
    if found {
        // a length over 16 is never a station address, so what is kept need not hold it all
        let n = v.1.min(16);
        v.0[..n].copy_from_slice(core::slice::from_raw_parts(a as *const u8, n));
    }
    nd::NdisCloseConfiguration(h);
    found.then_some(v)
}

/// The station address: the registry override, else the node's block (the PROM's NVRAM address, put
/// there by the stage; unknown whether it does). The source used, or why not, is logged.
unsafe fn station_address(cfg: nd::NDIS_HANDLE, node_mac: Option<Mac>) -> Result<Mac, addr::Refusal> {
    let registry = registry_value(cfg);
    let from = Cell::new("");
    let mut node = || {
        if node_mac.is_some() {
            from.set("the node's data");
        }
        node_mac
    };
    let r = addr::pick(registry.as_ref().map(|(b, n)| &b[..(*n).min(16)]), &mut [&mut node]);
    match &r {
        Ok((_, Source::Registry)) => dbg(NAME, "station address from NetworkAddress"),
        Ok((_, Source::Machine)) => dbg(NAME, from.get()),
        Err(e) => dbg(NAME, e.reason()),
    }
    r.map(|(m, _)| m)
}

unsafe extern "C" fn mp_initialize(
    _open_error: nd::PNDIS_STATUS,
    selected: nd::PUINT,
    media: nd::PNDIS_MEDIUM,
    n_media: nd::UINT,
    handle: nd::NDIS_HANDLE,
    cfg: nd::NDIS_HANDLE,
) -> nd::NDIS_STATUS {
    if LIVE {
        return status(nd::K_NDIS_STATUS_FAILURE);
    }
    let Some(idx) = (0..n_media as usize).find(|&i| *media.add(i) == nd::_NDIS_MEDIUM_NdisMedium802_3) else {
        return status(nd::K_NDIS_STATUS_UNSUPPORTED_MEDIA);
    };
    let ctx = addr_of_mut!(ADAPTER) as nd::NDIS_HANDLE;
    nd::NdisMSetAttributes(handle, ctx, 1, nd::_NDIS_INTERFACE_TYPE_NdisInterfaceInternal);

    let found = find_resources(cfg);
    let Ok(mac) = station_address(cfg, found.node_mac) else {
        return status(nd::K_NDIS_STATUS_ADAPTER_NOT_FOUND);
    };

    let mut chan: *mut c_void = ptr::null_mut();
    let mut chip: *mut c_void = ptr::null_mut();
    if nd::NdisMMapIoSpace(&mut chan, handle, abi::phys(found.channels.0), found.channels.1) != OK {
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }
    if nd::NdisMMapIoSpace(&mut chip, handle, abi::phys(found.chip.0), found.chip.1) != OK {
        nd::NdisMUnmapIoSpace(handle, chan, found.channels.1);
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }

    // NDIS makes the DMA adapter only when a bus master asks for map registers, and shared memory
    // fails without it; none are used (the rings are one common buffer), so one frame's worth will do
    if nd::NdisMAllocateMapRegisters(handle, 0, 1, 1, MAX_FRAME as u32) != OK {
        nd::NdisMUnmapIoSpace(handle, chip, found.chip.1);
        nd::NdisMUnmapIoSpace(handle, chan, found.channels.1);
        dbg(NAME, "no DMA adapter");
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }

    // one page more than the rings need, so the block can start on a page
    let shared_len = SHARED_BYTES as u32 + 4096;
    let mut shared_va: *mut c_void = ptr::null_mut();
    let mut shared_pa: nd::NDIS_PHYSICAL_ADDRESS = abi::phys(0);
    nd::NdisMAllocateSharedMemory(handle, shared_len, 0, &mut shared_va, &mut shared_pa);
    let release = |shared: bool| {
        if shared {
            nd::NdisMFreeSharedMemory(handle, shared_len, 0, shared_va, shared_pa);
        }
        nd::NdisMFreeMapRegisters(handle);
        nd::NdisMUnmapIoSpace(handle, chip, found.chip.1);
        nd::NdisMUnmapIoSpace(handle, chan, found.channels.1);
    };
    if shared_va.is_null() || abi::high(shared_pa) != 0 || abi::low(shared_pa) as u64 + shared_len as u64 > 1 << 32 {
        release(!shared_va.is_null());
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }
    let skew = (4096 - abi::low(shared_pa) % 4096) % 4096;
    let blk = Block { va: shared_va.cast::<u8>().add(skew as usize), pa: abi::low(shared_pa) + skew };

    let regs = Regs::new(NtBackend { chan: chan.cast(), chip: chip.cast() }, Layout::ENET);
    let Ok(nic) = Nic::new(regs, blk, Uncached, mac) else {
        release(true);
        return status(nd::K_NDIS_STATUS_RESOURCES);
    };
    (ctx as *mut Adapter).write(Adapter {
        handle,
        nic,
        settings: Settings::new(),
        interrupt: core::mem::zeroed(),
        chan: Mapped { va: chan, len: found.channels.1 },
        chip: Mapped { va: chip, len: found.chip.1 },
        shared_va,
        shared_pa,
        shared_len,
        send_stalled: false,
        cur_rx: None,
    });
    let a = adapter(ctx);

    let st = nd::NdisMRegisterInterrupt(
        &mut a.interrupt,
        handle,
        found.irq.1,
        found.irq.0,
        1,
        0,
        nd::_KINTERRUPT_MODE_LevelSensitive,
    );
    if st != OK {
        release(true);
        return st;
    }
    nd::NdisMRegisterAdapterShutdownHandler(handle, ctx, Some(mp_shutdown));
    if locked(a, |n| n.init()).is_err() {
        nd::NdisMDeregisterAdapterShutdownHandler(handle);
        nd::NdisMDeregisterInterrupt(&mut a.interrupt);
        release(true);
        return status(nd::K_NDIS_STATUS_HARD_ERRORS);
    }
    LIVE = true;
    *selected = idx as u32;
    OK
}

unsafe extern "C" fn mp_halt(ctx: nd::NDIS_HANDLE) {
    let a = adapter(ctx);
    locked(a, |n| n.halt());
    nd::NdisMDeregisterAdapterShutdownHandler(a.handle);
    nd::NdisMDeregisterInterrupt(&mut a.interrupt);
    nd::NdisMFreeSharedMemory(a.handle, a.shared_len, 0, a.shared_va, a.shared_pa);
    nd::NdisMFreeMapRegisters(a.handle);
    nd::NdisMUnmapIoSpace(a.handle, a.chip.va, a.chip.len);
    nd::NdisMUnmapIoSpace(a.handle, a.chan.va, a.chan.len);
    LIVE = false;
}

/// Stop the DMA before the machine restarts so it cannot write into RAM the
/// next boot stage is using.
unsafe extern "C" fn mp_shutdown(ctx: nd::PVOID) {
    adapter(ctx).nic.halt();
}

unsafe extern "C" fn mp_isr(recognized: nd::PBOOLEAN, queue: nd::PBOOLEAN, ctx: nd::NDIS_HANDLE) {
    let mine = adapter(ctx).nic.isr() as nd::BOOLEAN;
    *recognized = mine;
    *queue = mine;
}

unsafe extern "C" fn mp_handle_interrupt(ctx: nd::NDIS_HANDLE) {
    let a = adapter(ctx);
    let db = (*(a.handle as *mut nd::NDIS_MINIPORT_BLOCK)).EthDB;
    let mut any = false;
    while let Some(rx) = a.nic.rx_poll() {
        a.cur_rx = Some(rx);
        let hdr = rx.ptr as *mut u8;
        let body = rx.len - HEADER;
        nd::EthFilterDprIndicateReceive(
            db,
            rx.ptr as nd::NDIS_HANDLE,
            hdr.cast(),
            hdr.cast(),
            HEADER as u32,
            hdr.add(HEADER).cast(),
            body as u32,
            body as u32,
        );
        any = true;
    }
    a.cur_rx = None;
    if any {
        nd::EthFilterDprIndicateReceiveComplete(db);
    }
    let svc = locked(a, |n| n.service());
    if svc.tx_freed > 0 && a.send_stalled {
        a.send_stalled = false;
        nd::NdisMSendResourcesAvailable(a.handle);
    }
}

unsafe extern "C" fn mp_check_for_hang(ctx: nd::NDIS_HANDLE) -> nd::BOOLEAN {
    adapter(ctx).nic.check_hang() as nd::BOOLEAN
}

unsafe extern "C" fn mp_reset(addressing_reset: nd::PBOOLEAN, ctx: nd::NDIS_HANDLE) -> nd::NDIS_STATUS {
    let a = adapter(ctx);
    // the filter and the station address survive a restart
    *addressing_reset = 0;
    match locked(a, |n| n.reset()) {
        Ok(_) => OK,
        Err(_) => status(nd::K_NDIS_STATUS_HARD_ERRORS),
    }
}

/// The bytes of an NDIS buffer. NDIS buffers are nonpaged and mapped; one
/// that is not is refused rather than mapped here.
unsafe fn buffer(b: nd::PNDIS_BUFFER) -> Option<(*mut u8, usize)> {
    let flags = (*b).MdlFlags as u32;
    if flags & (nd::MDL_MAPPED_TO_SYSTEM_VA | nd::MDL_SOURCE_IS_NONPAGED_POOL) == 0 {
        return None;
    }
    Some(((*b).MappedSystemVa.cast(), (*b).ByteCount as usize))
}

unsafe extern "C" fn mp_send(ctx: nd::NDIS_HANDLE, packet: nd::PNDIS_PACKET, _flags: nd::UINT) -> nd::NDIS_STATUS {
    let a = adapter(ctx);
    let Some(slot) = a.nic.tx_slot() else {
        a.send_stalled = true;
        return status(nd::K_NDIS_STATUS_RESOURCES);
    };
    let mut n = 0usize;
    let mut b = (*packet).Private.Head;
    while !b.is_null() {
        let Some((va, len)) = buffer(b) else {
            return status(nd::K_NDIS_STATUS_FAILURE);
        };
        if n + len > MAX_FRAME {
            return status(nd::K_NDIS_STATUS_INVALID_PACKET);
        }
        ptr::copy_nonoverlapping(va, slot.as_mut_ptr().add(n), len);
        n += len;
        b = (*b).Next;
    }
    if n < HEADER {
        return status(nd::K_NDIS_STATUS_INVALID_PACKET);
    }
    match locked(a, |nic| nic.tx_commit(n)) {
        Ok(()) => OK,
        Err(_) => {
            a.send_stalled = true;
            status(nd::K_NDIS_STATUS_RESOURCES)
        }
    }
}

unsafe extern "C" fn mp_transfer_data(
    packet: nd::PNDIS_PACKET,
    transferred: nd::PUINT,
    ctx: nd::NDIS_HANDLE,
    rx_ctx: nd::NDIS_HANDLE,
    offset: nd::UINT,
    want: nd::UINT,
) -> nd::NDIS_STATUS {
    *transferred = 0;
    let a = adapter(ctx);
    let Some(rx) = a.cur_rx.filter(|r| r.ptr as nd::NDIS_HANDLE == rx_ctx) else {
        return status(nd::K_NDIS_STATUS_FAILURE);
    };
    // the offset counts from the end of the header
    let body = rx.len - HEADER;
    let offset = offset as usize;
    if offset > body {
        return status(nd::K_NDIS_STATUS_FAILURE);
    }
    let mut left = (want as usize).min(body - offset);
    let mut src = rx.ptr.add(HEADER + offset);
    let mut b = (*packet).Private.Head;
    let mut done = 0usize;
    while left > 0 && !b.is_null() {
        let Some((va, len)) = buffer(b) else {
            return status(nd::K_NDIS_STATUS_FAILURE);
        };
        let n = len.min(left);
        ptr::copy_nonoverlapping(src, va, n);
        src = src.add(n);
        left -= n;
        done += n;
        b = (*b).Next;
    }
    *transferred = done as u32;
    OK
}

fn lookup(oid: nd::NDIS_OID) -> Option<Oid> {
    OIDS.iter().find(|&&(n, _)| n == oid).map(|&(_, o)| o)
}

unsafe extern "C" fn mp_query(
    ctx: nd::NDIS_HANDLE,
    oid: nd::NDIS_OID,
    buf: nd::PVOID,
    len: nd::ULONG,
    written: nd::PULONG,
    needed: nd::PULONG,
) -> nd::NDIS_STATUS {
    *written = 0;
    *needed = 0;
    let Some(o) = lookup(oid) else {
        return status(nd::K_NDIS_STATUS_INVALID_OID);
    };
    let a = adapter(ctx);
    let ia = InfoAdapter {
        mac: a.nic.mac(),
        settings: &a.settings,
        stats: a.nic.stats.into(),
        profile: PROFILE,
        supported: &SUPPORTED,
        k: Consts {
            medium_802_3: nd::_NDIS_MEDIUM_NdisMedium802_3 as u32,
            hardware_ready: nd::_NDIS_HARDWARE_STATUS_NdisHardwareStatusReady as u32,
            media_connected: nd::_NDIS_MEDIA_STATE_NdisMediaStateConnected as u32,
            mac_options: nd::NDIS_MAC_OPTION_COPY_LOOKAHEAD_DATA
                | nd::NDIS_MAC_OPTION_TRANSFERS_NOT_PEND
                | nd::NDIS_MAC_OPTION_RECEIVE_SERIALIZED
                | nd::NDIS_MAC_OPTION_NO_LOOPBACK,
            driver_version: NDIS_VERSION,
        },
    };
    let out = core::slice::from_raw_parts_mut(buf.cast::<u8>(), len as usize);
    match info::query(o, &ia, out) {
        Reply::Written(n) => {
            *written = n as u32;
            OK
        }
        Reply::TooShort(n) => {
            *needed = n as u32;
            status(nd::K_NDIS_STATUS_BUFFER_TOO_SHORT)
        }
        Reply::NotSupported => status(nd::K_NDIS_STATUS_NOT_SUPPORTED),
    }
}

unsafe extern "C" fn mp_set(
    ctx: nd::NDIS_HANDLE,
    oid: nd::NDIS_OID,
    buf: nd::PVOID,
    len: nd::ULONG,
    read: nd::PULONG,
    needed: nd::PULONG,
) -> nd::NDIS_STATUS {
    *read = 0;
    *needed = 0;
    let Some(o) = lookup(oid) else {
        return status(nd::K_NDIS_STATUS_INVALID_OID);
    };
    let a = adapter(ctx);
    let data = core::slice::from_raw_parts(buf.cast::<u8>(), len as usize);
    match a.settings.set(o, data) {
        Ok(Set::Done) => {
            *read = len;
            OK
        }
        Ok(Set::FilterChanged) => {
            *read = len;
            let f = a.settings.filter;
            match locked(a, |n| n.set_filter(f)) {
                Ok(()) => OK,
                Err(_) => status(nd::K_NDIS_STATUS_HARD_ERRORS),
            }
        }
        Err(SetError::InvalidLength) => {
            *needed = 4;
            status(nd::K_NDIS_STATUS_INVALID_LENGTH)
        }
        Err(SetError::InvalidData) => status(nd::K_NDIS_STATUS_INVALID_DATA),
        Err(SetError::NotSupported) => status(nd::K_NDIS_STATUS_NOT_SUPPORTED),
        Err(SetError::MulticastFull) => status(nd::K_NDIS_STATUS_MULTICAST_FULL),
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// The seeq8003 constants that stand for DDK values must agree with the DDK.
const _: () = {
    assert!(ndis_eth::filter::DIRECTED == nd::NDIS_PACKET_TYPE_DIRECTED);
    assert!(ndis_eth::filter::MULTICAST == nd::NDIS_PACKET_TYPE_MULTICAST);
    assert!(ndis_eth::filter::ALL_MULTICAST == nd::NDIS_PACKET_TYPE_ALL_MULTICAST);
    assert!(ndis_eth::filter::BROADCAST == nd::NDIS_PACKET_TYPE_BROADCAST);
    assert!(ndis_eth::filter::PROMISCUOUS == nd::NDIS_PACKET_TYPE_PROMISCUOUS);
    assert!(enet_cfg::TYPE_INTERRUPT as i32 == nd::_CM_RESOURCE_TYPE_CmResourceTypeInterrupt as i32);
    assert!(enet_cfg::TYPE_MEMORY as i32 == nd::_CM_RESOURCE_TYPE_CmResourceTypeMemory as i32);
    assert!(enet_cfg::TYPE_DEVICE_SPECIFIC as i32 == nd::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as i32);
};

// Layouts checked against clang's for the same headers (mipsel o32); the
// host build has host layouts, so these only run in the MIPS build.
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(size_of::<nd::NDIS30_MINIPORT_CHARACTERISTICS>() == 60);
    assert!(offset_of!(nd::NDIS30_MINIPORT_CHARACTERISTICS, HaltHandler) == 20);
    assert!(offset_of!(nd::NDIS30_MINIPORT_CHARACTERISTICS, ISRHandler) == 32);
    assert!(offset_of!(nd::NDIS30_MINIPORT_CHARACTERISTICS, SetInformationHandler) == 52);
    assert!(size_of::<nd::NDIS_MINIPORT_INTERRUPT>() == 80);
    assert!(offset_of!(nd::NDIS_MINIPORT_BLOCK, EthDB) == 216);
    assert!(offset_of!(nd::NDIS_PACKET_PRIVATE, TotalLength) == 4);
    assert!(offset_of!(nd::NDIS_PACKET_PRIVATE, Head) == 8);
    assert!(offset_of!(nd::NDIS_PACKET, Private) == 0);
    assert!(size_of::<nd::MDL>() == 28);
    assert!(offset_of!(nd::MDL, Next) == 0);
    assert!(offset_of!(nd::MDL, MdlFlags) == 6);
    assert!(offset_of!(nd::MDL, MappedSystemVa) == 12);
    assert!(offset_of!(nd::MDL, ByteCount) == 20);
    // the resource list layout `enet_cfg` reads
    assert!(size_of::<nd::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == enet_cfg::DESC);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_LIST, Count) == 4);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == enet_cfg::HEADER);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_DESCRIPTOR, u) == 4);
};
