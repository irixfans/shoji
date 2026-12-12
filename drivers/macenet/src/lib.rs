//! NDIS 3.0 miniport for the O2's MACE Ethernet MAC, on the MACE's internal bus. The chip logic is in
//! `mace-eth`, the request answers in `ndis-eth`; this is the NDIS glue (see the README). One adapter.
//! The station address is the `NetworkAddress` registry value if there is one, else the PROM's
//! `eaddr` through the HAL, else the device-specific data of its hardware-description node; with none the adapter does not start.
#![no_std]
#![no_builtins]
#![feature(asm_experimental_arch)]

use core::arch::asm;
use core::cell::Cell;
use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr::{self, addr_of_mut};

use mace_eth::{Block, Bus, Nic, SHARED_ALIGN, SHARED_BYTES};
use mmio::Io;
use ndis_eth::addr::{self, Mac, Source};
use ndis_eth::{self as info, Adapter as InfoAdapter, Consts, Oid, Profile, Reply, Set, SetError, Settings, HEADER, MAX_FRAME};
use nt_bindings::kernel as nk;
use nt_bindings::ndis as nd;
use ntglue::{dbg, dbg_hex, wstr, UnicodeString};

extern "C" {
    fn HalGetEnvironmentVariable(var: *const u8, len: u16, buf: *mut u8) -> u32;
    fn ZwOpenKey(handle: *mut *mut c_void, access: u32, attributes: *mut c_void) -> i32;
    fn ZwQueryValueKey(key: *mut c_void, name: *mut UnicodeString, class: u32, info: *mut c_void, len: u32, got: *mut u32) -> i32;
    fn ZwClose(handle: *mut c_void) -> i32;
    fn RtlInitUnicodeString(dst: *mut UnicodeString, src: *const u16);
    fn MmMapIoSpace(pa: i64, len: u32, cache: u8) -> *mut c_void;
    fn MmUnmapIoSpace(va: *mut c_void, len: u32);
}

const NAME: &str = "macenet";
const KEY_READ: u32 = 0x0002_0019;
const OBJ_CASE_INSENSITIVE: u32 = 0x40;
/// `KeyValuePartialInformation`.
const KEY_VALUE_PARTIAL_INFORMATION: u32 = 2;

/// NDIS version the miniport declares, major in the high byte.
const NDIS_VERSION: u16 = 0x0300;
/// One page of the MACE window holds the registers.
const MAP_LEN: u32 = 0x1000;
/// The MAC's CRIME interrupt cause: the HAL's bus level for an internal bus is the CRIME bit.
const LEVEL: u32 = 3;
const PROFILE: Profile =
    Profile { vendor: b"SGI MACE Ethernet\0", link_speed: 1_000_000, buffer_space: 65536, block_size: 2048 };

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

/// The chip's registers, in the window NDIS mapped; the offset from the block's start is the address.
/// They are doublewords, which a 32-bit kernel reaches with `ld` and `sd`.
struct Mapped {
    base: *mut u8,
}

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        if bytes != 8 {
            return 0;
        }
        let (hi, lo): (u32, u32);
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "ld {t}, 0({a})",
                "dsra32 {hi}, {t}, 0",
                "sll {lo}, {t}, 0",
                ".set pop",
                a = in(reg) self.base.add(pa as usize), t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
                options(nostack),
            );
        }
        (u64::from(hi) << 32) | u64::from(lo)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        if bytes != 8 {
            return;
        }
        let (hi, lo) = ((v >> 32) as u32, v as u32);
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "dsll32 {t}, {hi}, 0",
                "dsll32 {u}, {lo}, 0",
                "dsrl32 {u}, {u}, 0",
                "or {t}, {t}, {u}",
                "sd {t}, 0({a})",
                ".set pop",
                a = in(reg) self.base.add(pa as usize), hi = in(reg) hi, lo = in(reg) lo, t = out(reg) _, u = out(reg) _,
                options(nostack),
            );
        }
    }
    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}

impl Bus for Mapped {
    fn stall_us(&mut self, us: u32) {
        unsafe { nk::KeStallExecutionProcessor(us) }
    }
}

struct Adapter {
    handle: nd::NDIS_HANDLE,
    nic: Nic<Mapped>,
    settings: Settings,
    interrupt: nd::NDIS_MINIPORT_INTERRUPT,
    regs: *mut c_void,
    shared_va: *mut c_void,
    shared_pa: nd::NDIS_PHYSICAL_ADDRESS,
    shared_len: u32,
    send_stalled: bool,
    /// The frame being indicated, for `TransferData`.
    cur_rx: Option<mace_eth::Rx>,
}

// In .data, not .bss: the NT 3.5 linker gives .bss a raw size and no file offset, which the loader
// may not take.
#[link_section = ".data"]
static mut ADAPTER: MaybeUninit<Adapter> = MaybeUninit::zeroed();
#[link_section = ".data"]
static mut LIVE: bool = false;

unsafe fn adapter<'a>(ctx: nd::NDIS_HANDLE) -> &'a mut Adapter {
    &mut *(ctx as *mut Adapter)
}

/// Run `f` with the interrupt held off: NDIS's way to share registers with the ISR.
unsafe fn locked<F: FnOnce(&mut Nic<Mapped>) -> R, R>(a: &mut Adapter, f: F) -> R {
    struct Call<F, R> {
        nic: *mut Nic<Mapped>,
        f: Option<F>,
        r: Option<R>,
    }
    unsafe extern "C" fn run<F: FnOnce(&mut Nic<Mapped>) -> R, R>(c: nd::PVOID) -> nd::BOOLEAN {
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

/// The PROM's `eaddr` through the HAL, which reads the board's DS2502 ID chip as the stock PROM does
/// (the flash body has no `eaddr`); `None` when the chip does not answer.
unsafe fn eaddr() -> Option<Mac> {
    // bench build: leave the node's block as the only machine source
    if cfg!(feature = "test-hooks") {
        return None;
    }
    let mut text = [0u8; 32];
    if HalGetEnvironmentVariable(b"eaddr\0".as_ptr(), 31, text.as_mut_ptr()) != 0 {
        return None;
    }
    let n = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    addr::parse(&text[..n])
}

/// A 6-byte device-specific block in the network controller's hardware-description node, if it has one.
/// `NdisMQueryAdapterResources` fails (c00000bb) on NT 4.0, so the loader's copy of the ARC node is read.
unsafe fn node_address() -> Option<Mac> {
    for bus in 0..16u32 {
        let mut path = [0u16; 128];
        let n = key_path(&mut path, bus);
        if let Some(mac) = node_value(&mut path[..n]) {
            return Some(mac);
        }
    }
    None
}

const KEY_ROOT: &str = "\\Registry\\Machine\\Hardware\\Description\\System\\MultifunctionAdapter\\";
const KEY_TAIL: &str = "\\NetworkController\\0";

/// `KEY_ROOT`, the adapter number and `KEY_TAIL` as UTF-16; returns the length.
fn key_path(out: &mut [u16; 128], bus: u32) -> usize {
    let mut n = 0;
    let mut put = |c: u8| {
        out[n] = u16::from(c);
        n += 1;
    };
    KEY_ROOT.bytes().for_each(&mut put);
    if bus >= 10 {
        put(b'0' + (bus / 10) as u8);
    }
    put(b'0' + (bus % 10) as u8);
    KEY_TAIL.bytes().for_each(&mut put);
    n
}

unsafe fn node_value(path: &mut [u16]) -> Option<Mac> {
    let mut name = UnicodeString { length: (path.len() * 2) as u16, max: (path.len() * 2) as u16, buffer: path.as_ptr() };
    let mut oa: nk::OBJECT_ATTRIBUTES = core::mem::zeroed();
    nk::InitializeObjectAttributes(&mut oa, (&mut name as *mut UnicodeString).cast(), OBJ_CASE_INSENSITIVE, ptr::null_mut(), ptr::null_mut());
    let mut key: *mut c_void = ptr::null_mut();
    if ZwOpenKey(&mut key, KEY_READ, (&mut oa as *mut nk::OBJECT_ATTRIBUTES).cast()) < 0 {
        return None;
    }
    let mut value = UnicodeString { length: 0, max: 0, buffer: ptr::null() };
    RtlInitUnicodeString(&mut value, wstr!("Configuration Data"));
    // KEY_VALUE_PARTIAL_INFORMATION: TitleIndex, Type, DataLength, then the data
    let mut buf = [0u32; 64];
    let mut got = 0u32;
    let st = ZwQueryValueKey(key, &mut value, KEY_VALUE_PARTIAL_INFORMATION, buf.as_mut_ptr().cast(), size_of::<[u32; 64]>() as u32, &mut got);
    ZwClose(key);
    if st < 0 {
        return None;
    }
    let bytes = core::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), size_of::<[u32; 64]>());
    let len = buf[2] as usize;
    addr::from_registry_value(bytes.get(12..12 + len)?)
}

/// The station address, in the order registry override, PROM `eaddr`, the node's data; a source is
/// only read when the ones before it gave nothing usable. The source used, or why not, is logged.
unsafe fn station_address(cfg: nd::NDIS_HANDLE) -> Result<Mac, addr::Refusal> {
    let registry = registry_value(cfg);
    let from = Cell::new("");
    let mut hal = || {
        let a = eaddr();
        if a.is_some() {
            from.set("the PROM's eaddr");
        }
        a
    };
    let mut node = || {
        let a = node_address();
        if a.is_some() {
            from.set("the node's data");
        }
        a
    };
    let r = addr::pick(registry.as_ref().map(|(b, n)| &b[..(*n).min(16)]), &mut [&mut hal, &mut node]);
    match &r {
        Ok((_, Source::Registry)) => dbg(NAME, "station address from NetworkAddress"),
        Ok((_, Source::Machine)) => dbg(NAME, from.get()),
        Err(e) => dbg(NAME, e.reason()),
    }
    r.map(|(m, _)| m)
}

fn phys(lo: u32) -> nd::NDIS_PHYSICAL_ADDRESS {
    let mut p: nd::NDIS_PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

fn low(p: nd::NDIS_PHYSICAL_ADDRESS) -> u32 {
    unsafe { p.QuadPart as u32 }
}

fn high(p: nd::NDIS_PHYSICAL_ADDRESS) -> u32 {
    unsafe { (p.QuadPart >> 32) as u32 }
}

/// Reads the CRIME ID through a short-lived mapping to choose the byte-order rule this image follows. The mapping is the
/// kernel's, not NDIS's: the display driver owns CRIME's range, and `NdisMMapIoSpace` fails on that conflict.
unsafe fn detect_byte_order() -> bool {
    let crime_va = MmMapIoSpace(crime::BASE as i64, MAP_LEN, 0);
    if crime_va.is_null() {
        dbg(NAME, "cannot map CRIME");
        return false;
    }
    let rule = crime::rule::init_at(&mut Mapped { base: crime_va.cast() }, 0);
    MmUnmapIoSpace(crime_va, MAP_LEN);
    if let Err(id) = rule {
        dbg_hex(NAME, "CRIME ID matches no byte-order rule, high word ", Some((id >> 32) as u32));
        dbg_hex(NAME, "CRIME ID matches no byte-order rule, low word ", Some(id as u32));
    }
    rule.is_ok()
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

    let Ok(mac) = station_address(cfg) else {
        return status(nd::K_NDIS_STATUS_ADAPTER_NOT_FOUND);
    };
    if !detect_byte_order() {
        return status(nd::K_NDIS_STATUS_ADAPTER_NOT_FOUND);
    }
    let mut regs: *mut c_void = ptr::null_mut();
    if nd::NdisMMapIoSpace(&mut regs, handle, phys(mace_eth::BASE as u32), MAP_LEN) != OK {
        dbg(NAME, "cannot map the MAC");
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }

    // NDIS makes the DMA adapter only when a bus master asks for map registers; none are used (the ring
    // is one common buffer), so one register of a frame's size is enough
    if nd::NdisMAllocateMapRegisters(handle, 0, 1, 1, MAX_FRAME as u32) != OK {
        nd::NdisMUnmapIoSpace(handle, regs, MAP_LEN);
        dbg(NAME, "no DMA adapter");
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }
    let shared_len = (SHARED_BYTES + SHARED_ALIGN) as u32;
    let mut shared_va: *mut c_void = ptr::null_mut();
    let mut shared_pa: nd::NDIS_PHYSICAL_ADDRESS = phys(0);
    nd::NdisMAllocateSharedMemory(handle, shared_len, 0, &mut shared_va, &mut shared_pa);
    let release = |shared: bool| {
        if shared {
            nd::NdisMFreeSharedMemory(handle, shared_len, 0, shared_va, shared_pa);
        }
        nd::NdisMFreeMapRegisters(handle);
        nd::NdisMUnmapIoSpace(handle, regs, MAP_LEN);
    };
    if shared_va.is_null() || high(shared_pa) != 0 || low(shared_pa) as u64 + shared_len as u64 > 1 << 32 {
        release(!shared_va.is_null());
        dbg(NAME, "no shared memory below 4 GiB");
        return status(nd::K_NDIS_STATUS_RESOURCES);
    }
    dbg_hex(NAME, "MAC registers at ", Some(mace_eth::BASE as u32));
    dbg_hex(NAME, "ring block at bus address ", Some(low(shared_pa)));
    let skew = (SHARED_ALIGN as u32 - low(shared_pa) % SHARED_ALIGN as u32) % SHARED_ALIGN as u32;
    let blk = Block { va: shared_va.cast::<u8>().add(skew as usize), bus: low(shared_pa) + skew };

    let Ok(nic) = Nic::new(Mapped { base: regs.cast() }, 0, blk, mac) else {
        release(true);
        return status(nd::K_NDIS_STATUS_RESOURCES);
    };
    (ctx as *mut Adapter).write(Adapter {
        handle,
        nic,
        settings: Settings::new(),
        interrupt: core::mem::zeroed(),
        regs,
        shared_va,
        shared_pa,
        shared_len,
        send_stalled: false,
        cur_rx: None,
    });
    let a = adapter(ctx);

    let st = nd::NdisMRegisterInterrupt(&mut a.interrupt, handle, LEVEL, LEVEL, 1, 0, nd::_KINTERRUPT_MODE_LevelSensitive);
    if st != OK {
        dbg_hex(NAME, "interrupt registration failed ", Some(st as u32));
        release(true);
        return st;
    }
    nd::NdisMRegisterAdapterShutdownHandler(handle, ctx, Some(mp_shutdown));
    if locked(a, |n| n.init()).is_err() {
        nd::NdisMDeregisterAdapterShutdownHandler(handle);
        nd::NdisMDeregisterInterrupt(&mut a.interrupt);
        release(true);
        dbg(NAME, "chip init failed");
        return status(nd::K_NDIS_STATUS_HARD_ERRORS);
    }
    match a.nic.phy() {
        Some(p) => dbg_hex(NAME, "PHY at MII address ", Some(p as u32)),
        None => dbg(NAME, "no PHY answered"),
    }
    dbg_hex(NAME, "up, bus level ", Some(LEVEL));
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
    nd::NdisMUnmapIoSpace(a.handle, a.regs, MAP_LEN);
    LIVE = false;
}

/// Stop the DMA before the machine restarts so it cannot write into RAM the next boot stage uses.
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
    let a = adapter(ctx);
    a.nic.link();
    a.nic.check_hang() as nd::BOOLEAN
}

unsafe extern "C" fn mp_reset(addressing_reset: nd::PBOOLEAN, ctx: nd::NDIS_HANDLE) -> nd::NDIS_STATUS {
    let a = adapter(ctx);
    // the filter and the station address survive a restart: init reapplies them
    *addressing_reset = 0;
    match locked(a, |n| n.reset()) {
        Ok(_) => OK,
        Err(_) => status(nd::K_NDIS_STATUS_HARD_ERRORS),
    }
}

/// The bytes of an NDIS buffer. NDIS buffers are nonpaged and mapped; one that is not is refused
/// rather than mapped here.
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
        stats: a.nic.stats,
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
            if o == Oid::MulticastList {
                apply_filter(a);
            }
            OK
        }
        Ok(Set::FilterChanged) => {
            *read = len;
            apply_filter(a);
            OK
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

/// The hash follows both the filter and the list, so either changing reprograms it.
unsafe fn apply_filter(a: &mut Adapter) {
    let f = a.settings.filter;
    let mut list = [[0u8; 6]; info::MAX_MCAST];
    let n = a.settings.multicast().len();
    list[..n].copy_from_slice(a.settings.multicast());
    locked(a, |nic| nic.set_filter(f, &list[..n]));
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// The ndis-eth constants that stand for DDK values must agree with the DDK.
const _: () = {
    assert!(ndis_eth::filter::DIRECTED == nd::NDIS_PACKET_TYPE_DIRECTED);
    assert!(ndis_eth::filter::MULTICAST == nd::NDIS_PACKET_TYPE_MULTICAST);
    assert!(ndis_eth::filter::ALL_MULTICAST == nd::NDIS_PACKET_TYPE_ALL_MULTICAST);
    assert!(ndis_eth::filter::BROADCAST == nd::NDIS_PACKET_TYPE_BROADCAST);
    assert!(ndis_eth::filter::PROMISCUOUS == nd::NDIS_PACKET_TYPE_PROMISCUOUS);
    assert!(addr::TYPE_DEVICE_SPECIFIC as i32 == nd::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as i32);
};

// Layouts checked against clang's for the same headers (mipsel o32); the host build has host layouts,
// so these only run in the MIPS build.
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
    // the resource list layout `addr::from_resource_list` reads
    assert!(size_of::<nd::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == addr::LIST_DESC);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_LIST, Count) == 4);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == addr::LIST_HEADER);
    assert!(offset_of!(nd::CM_PARTIAL_RESOURCE_DESCRIPTOR, u) == 4);
};
