//! The Adaptec AIC-7880 SCSI driver: registration with the PCI layer, attach, the per-target request
//! records, command submission and polled completion, chip and bus reset, the host id and DMA mapping
//! for the chip's scatter-gather list, and the target scan that adds the disks, tapes and CD-ROMs to
//! the configuration tree. The negotiation and interrupt handlers are in `scsi_adaptec_phases`.
//!
//! Records are addressed by 32-bit address, with offsets in `scsi_adaptec_regs`.

pub use crate::scsi_adaptec_phases::*;

use crate::rt::Global;
use crate::scsi_adaptec_ext::*;
use crate::scsi_adaptec_regs::*;
use crate::scsi_adaptec_text::*;

/// The driver's debug switch: non-zero prints the progress messages. A real word in memory, as SGI's is, so the
/// monitor can set it.
#[unsafe(no_mangle)]
pub static ADP_VERBOSE: Global<u32> = Global::new(0);
/// The target of the command last started, for the interrupt handlers.
pub static CURRENT_TARGET: Global<u32> = Global::new(0);
/// Set for a controller number whose attach failed.
static ATTACH_FAILED: Global<[u32; MAX_ADAPTERS as usize]> = Global::new([0; MAX_ADAPTERS as usize]);
/// The adapter record of each controller number, 0 for none.
static ADAPTERS: Global<[u32; MAX_ADAPTERS as usize]> = Global::new([0; MAX_ADAPTERS as usize]);
/// The two driver records the PCI layer keeps: the integral chip and the optional PCI card.
static DRIVER_RECORDS: Global<[[u32; 10]; 2]> = Global::new([[0; 10]; 2]);
/// The host id of each controller number (stock's own initial values).
static HOST_IDS: Global<[u32; MAX_ADAPTERS as usize]> = Global::new([0; MAX_ADAPTERS as usize]);
/// Per-target option template: stock reads its first byte for every target, not the target's.
const TARGET_OPTION_TEMPLATE: u8 = 3;
/// Per controller number: a configuration byte, a flag for bit 2 and a flag for bits 4:3 of the
/// configuration flags.
const CONFIG_BYTE_19: u8 = 0x10;
const CONFIG_FLAG_BIT_2: u32 = 1;
const CONFIG_FLAGS_BITS_4_3: u32 = 0;
/// The INQUIRY and MODE SELECT(6) command blocks. The INQUIRY's second byte takes the lun.
static INQUIRY_CDB: Global<[u8; 8]> = Global::new([0x12, 0, 0, 0, 0x40, 0, 0, 0]);
static MODE_SELECT_CDB: Global<[u8; 8]> = Global::new([0x15, 0x10, 0, 0, 0x0c, 0, 0, 0]);
/// The configuration data the scan hands to the tree for a node, and the two component templates:
/// class, type, flags, version and revision, key, affinity, data size, identifier length and address.
static CONTROLLER_TEMPLATE: Global<[u32; 9]> = Global::new([CLASS_CONTROLLER, 0, 0, VERSION_REVISION, 0, 0, 0, 0, 0]);
static PERIPHERAL_TEMPLATE: Global<[u32; 9]> = Global::new([CLASS_PERIPHERAL, 0, 0, VERSION_REVISION, 0, 1, 0, 0, 0]);
/// The scan's tree name for the adapter node: set from `adp_add_scsi_adapter_node`.
static ADAPTER_NODE_TEMPLATE: Global<[u32; 9]> = Global::new([CLASS_ADAPTER, TYPE_SCSI_ADAPTER, 0, VERSION_REVISION, 0, 1, 0, 0, 0]);
/// Whether the scan lists each device it finds on the console.
static LIST_DEVICES: Global<u32> = Global::new(0);

/// The adapter record for controller `n`, or 0.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adapter(n: u32) -> u32 {
    ADAPTERS.get().get(n as usize).copied().unwrap_or(0)
}

/// Whether the debug switch is on.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn verbose() -> bool {
    *ADP_VERBOSE.get() != 0
}

/// Register the integral and the optional-PCI chip with the PCI layer, then clear the adapter table;
/// -1 when the PCI layer refuses one.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp78_earlyinit(_parent: u32) -> u32 {
    if verbose() {
        printf(MSG_REGISTERING, &[]);
    }
    for which in 0..2usize {
        let (device, name) = if which == 0 { (DEVICE_INTEGRAL, NAME_INTEGRAL) } else { (DEVICE_OPTIONAL, NAME_OPTIONAL_PCI) };
        let rec = &mut DRIVER_RECORDS.get()[which];
        rec[0] = code_addr(adp78attach as *const () as usize);
        rec[1] = code_addr(adp78detach as *const () as usize);
        rec[2] = code_addr(scsi_adaptec_fn_0194b4 as *const () as usize);
        rec[3] = VENDOR_ADAPTEC;
        rec[4] = device;
        rec[5] = u32::MAX;
        rec[6] = 0;
        rec[7] = 0;
        rec[8] = 0;
        // The PCI layer reads the record through the bus accessors, big-endian words.
        for w in rec.iter_mut() {
            *w = crate::be::Be::be(*w);
        }
        let record = rec.as_ptr() as usize as u32;
        if pci_register(record) != 0 {
            printf(MSG_REGISTER_FAILED, &[static_addr(name)]);
            return u32::MAX;
        }
    }
    *ADAPTERS.get() = [0; MAX_ADAPTERS as usize];
    0
}

/// The installer record the tree walker calls: `adp78_earlyinit` with its answer dropped.
pub extern "C" fn adp78_earlyinit_installer(parent: u32) {
    adp78_earlyinit(parent);
}

/// The slot a PCI config handle names: the five bits above bit 10.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_a(handle: u32) -> u32 {
    (handle & 0xf800) >> 11
}

/// The controller number of a slot.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_b(slot: u32) -> u32 {
    slot.wrapping_sub(1)
}

/// The PCI layer found a chip: build its adapter record, reset it and add its node. 0, or -1 when
/// the controller number is taken or the chip does not reset.
pub extern "C" fn adp78attach(record: u32, device: u32, parent: u32) -> u32 {
    if verbose() {
        printf(MSG_ATTACH_BASES, &[rw(device + PCIDEV_HANDLE), rw(device + PCIDEV_OFFSET)]);
    }
    let slot = adp_stub_a(rw(device + PCIDEV_HANDLE));
    let number = adp_stub_b(slot);
    if verbose() {
        printf(MSG_FOUND, &[slot, number]);
    }
    if adapter(number) != 0 {
        printf(MSG_ALREADY_ATTACHED, &[number]);
        return u32::MAX;
    }
    let a = malloc(A_SIZE);
    memset_zero(a, A_SIZE);
    wb(a + A_ZERO, 0);
    wb(a + A_NUMBER, number);
    wb(a + A_SLOT, slot);
    ww(a + A_BASE, rw(device + PCIDEV_OFFSET).wrapping_add(PCI_WINDOW_BASE) | KSEG1);
    ww(a + A_PCI_HANDLE, rw(device + PCIDEV_HANDLE));
    wb(a + A_REVISION, pci_get_cfg(rw(device + PCIDEV_HANDLE), PCI_REVISION_REG));
    if rw(record + REC_DEVICE) == DEVICE_OPTIONAL {
        ww(a + A_FLAGS, rw(a + A_FLAGS) | A_FLAG_OPTIONAL);
    }
    if adp78_reset_chip(a) != 0 {
        free(a);
        printf(MSG_INIT_FAILED, &[]);
        if let Some(f) = ATTACH_FAILED.get().get_mut(number as usize) {
            *f = 1;
        }
        return u32::MAX;
    }
    wb(a + A_HOST_ID, rb(rw(a + A_CONFIG) + C_HOST_ID));
    if let Some(s) = ADAPTERS.get().get_mut(number as usize) {
        *s = a;
    }
    adp_add_scsi_adapter_node(parent, static_addr(NODE_NAME), number);
    0
}

/// Detaching is not supported: say so.
pub extern "C" fn adp78detach(_record: u32, _device: u32, _parent: u32) -> u32 {
    printf(MSG_NO_DETACH, &[]);
    0
}

/// The PCI layer's error callback.
pub extern "C" fn scsi_adaptec_fn_0194b4(_record: u32, _device: u32, _parent: u32) -> u32 {
    printf(MSG_ERROR, &[]);
    0
}

/// The request record and command block for (`adapter`, `target`, `lun`), made for one command;
/// 0 when the numbers are out of range or the slot is busy.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn allocsubchannel(adapter_no: u32, target: u32, lun: u32) -> u32 {
    if (adapter_no as i32) >= MAX_ADAPTERS as i32 || (target as i32) >= MAX_TARGETS as i32 || (lun as i32) >= MAX_LUNS as i32 {
        printf(MSG_ALLOC_RANGE, &[adapter_no, target, lun]);
        return 0;
    }
    let a = adapter(adapter_no);
    if a == 0 {
        printf(MSG_ALLOC_ADAPTER, &[adapter_no]);
        return 0;
    }
    let slot = a + (target << 5) + (lun << 2);
    if rw(slot + A_REQUESTS) != 0 || rw(slot + A_BLOCKS) != 0 {
        printf(MSG_ALLOC_BUSY, &[adapter_no, target, lun]);
        return 0;
    }
    let request = malloc(R_SIZE);
    memset_zero(request, R_SIZE);
    ww(slot + A_REQUESTS, request);
    let block = malloc(B_SIZE);
    memset_zero(block, B_SIZE);
    adp_stub_h(block, rw(a + A_CONFIG), request, rw(a + A_SEQ_BUFFER), target);
    ww(slot + A_BLOCKS, block);
    wb(request + R_ADAPTER, adapter_no);
    wb(request + R_TARGET, target);
    wb(request + R_LUN, lun);
    request
}

/// Give back the request record and command block of `request`.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn freesubchannel(request: u32) {
    if request == 0 {
        printf(MSG_FREE_NULL, &[]);
        return;
    }
    let n = rb(request + R_ADAPTER);
    let a = adapter(n);
    let target = rb(request + R_TARGET);
    let lun = rb(request + R_LUN);
    if a == 0 || rw(a + (target << 5) + (lun << 2) + A_REQUESTS) == 0 || rw(a + (target << 5) + (lun << 2) + A_BLOCKS) == 0 {
        printf(MSG_FREE_BAD, &[n, target]);
        return;
    }
    free(rw(a + (target << 5) + (lun << 2) + A_REQUESTS));
    free(rw(a + (rb(request + R_TARGET) << 5) + (rb(request + R_LUN) << 2) + A_BLOCKS));
    ww(a + (rb(request + R_TARGET) << 5) + (rb(request + R_LUN) << 2) + A_REQUESTS, 0);
    ww(a + (rb(request + R_TARGET) << 5) + (rb(request + R_LUN) << 2) + A_BLOCKS, 0);
}

/// Run the command in `request`: prepare its block, start it and poll until it completes or times out.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn doscsi(request: u32) {
    let n = rb(request + R_ADAPTER);
    let a = adapter(n);
    if a == 0 {
        printf(MSG_DOSCSI_ADAPTER, &[n]);
        return;
    }
    let slot = a + (rb(request + R_TARGET) << 5) + (rb(request + R_LUN) << 2);
    let block = rw(slot + A_BLOCKS);
    if request != rw(block + B_REQUEST) {
        printf(MSG_CORRUPT, &[rw(block + B_REQUEST), request]);
    }
    adp_cache_inval_for_dma(block, request);
    ww(a + A_ACTIVE, request);
    let ticks = rw(request + R_TIMEOUT_MS) / 100;
    ww(a + A_TIMEOUT, ticks);
    if (ticks as i32) <= 0 {
        ww(a + A_TIMEOUT, 1);
    }
    *CURRENT_TARGET.get() = rb(block + B_TARGET);
    adp_scb_dispatch(block);
    if adp_poll_command_complete(a) != 0 {
        ww(request + R_STATUS, 2);
        wb(request + R_SCSI_STATUS, 0);
    }
    wb(block + B_STATE, 0);
    wb(block + B_KIND, 0);
    wb(block + B_FLAGS_B, 0);
    memset_zero(block + B_CDB_COPY, B_CDB_COPY_MAX);
    ww(a + A_ACTIVE, 0);
    ww(a + A_TIMEOUT, 0);
}

/// Hooks the original leaves empty.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_i(_adapter: u32, _on: u32) {}

/// INQUIRY (target, lun) on `adapter`: the 0x40 reply bytes in a buffer the driver keeps, or 0.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_inq(adapter_no: u32, target: u32, lun: u32) -> u32 {
    let adapter_no = adapter_no & 0xff;
    let a = adapter(adapter_no);
    if a == 0 {
        printf(MSG_INQ_ADAPTER, &[adapter_no]);
        return 0;
    }
    let slot = a + ((target & 0xff) << 5) + ((lun & 0xff) << 2);
    let mut reply = rw(slot + A_INQUIRY);
    if reply == 0 {
        reply = malloc(0x40);
        ww(slot + A_INQUIRY, reply);
    }
    memset_zero(reply, 0x40);
    let lun = lun & 0xff;
    let request = allocsubchannel(adapter_no, target & 0xff, lun);
    let mut transfer = [0u32; (X_SIZE / 4) as usize];
    let xfer = transfer.as_mut_ptr() as usize as u32;
    memset_zero(xfer, X_SIZE);
    ww(xfer + X_LENGTH, 0x40);
    ww(xfer + X_FLAGS, 9);
    INQUIRY_CDB.get()[1] = (lun << 5) as u8;
    ww(xfer + X_BUFFER, reply);
    ww(request + R_CDB, INQUIRY_CDB.as_ptr() as usize as u32);
    ww(request + R_CDB_LENGTH, 6);
    ww(request + R_DATA, xfer);
    ww(request + R_DONE, 0);
    ww(request + R_TIMEOUT_MS, 1000);
    ww(request + R_RESERVED, 0);
    let mut tries = 1;
    loop {
        doscsi(request);
        tries += 1;
        if tries >= 2 || rb(request + R_SCSI_STATUS) != 2 {
            break;
        }
    }
    if rw(request + R_STATUS) != 0 || rb(request + R_SCSI_STATUS) != 0 {
        if verbose() {
            printf(MSG_INQ_ERROR, &[rw(request + R_STATUS), rb(request + R_SCSI_STATUS)]);
        }
        freesubchannel(request);
        return 0;
    }
    freesubchannel(request);
    reply
}

/// MODE SELECT (target, lun) with a block of 0xC bytes saying block length 0x200; not used by the scan
/// of disks, which sends it only for CD-ROMs.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_inq_019ac4(adapter_no: u32, target: u32, lun: u32) {
    let a = adapter(adapter_no);
    if a == 0 {
        printf(MSG_MODESEL_ADAPTER, &[adapter_no]);
        return;
    }
    let data = malloc(0xc);
    memset_zero(data, 0xc);
    wb(data + 3, 8);
    wb(data + 0xa, 2);
    cache_wb_inval_range(data, 0xc);
    let request = allocsubchannel(adapter_no, target, lun);
    let mut transfer = [0u32; (X_SIZE / 4) as usize];
    let xfer = transfer.as_mut_ptr() as usize as u32;
    memset_zero(xfer, X_SIZE);
    ww(xfer + X_LENGTH, 0xc);
    ww(xfer + X_FLAGS, 8);
    ww(xfer + X_BUFFER, data);
    ww(request + R_DATA, xfer);
    ww(request + R_CDB, MODE_SELECT_CDB.as_ptr() as usize as u32);
    ww(request + R_CDB_LENGTH, 6);
    ww(request + R_DONE, 0);
    ww(request + R_TIMEOUT_MS, 1000);
    ww(request + R_RESERVED, 0);
    let mut tries = 1;
    loop {
        doscsi(request);
        tries += 1;
        if tries >= 3 || rb(request + R_SCSI_STATUS) != 2 {
            break;
        }
    }
    if rw(request + R_STATUS) != 0 || rb(request + R_SCSI_STATUS) != 0 {
        if verbose() {
            printf(MSG_MODESEL_ERROR, &[rw(request + R_STATUS), rb(request + R_SCSI_STATUS)]);
        }
        freesubchannel(request);
        return;
    }
    freesubchannel(request);
    free(data);
}

/// Poll the chip until the command completes, an error ends it or `A_TIMEOUT` thousand polls pass.
/// 0 when it completed; -1 after a PCI error or a timeout.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_poll_command_complete(a: u32) -> u32 {
    let mut count: u32 = 0;
    if verbose() {
        printf(MSG_POLLING, &[]);
    }
    loop {
        let config = rw(a + A_CONFIG);
        adp_pause_sequencer(rw(config + C_BASE));
        let intstat = adp_read_intstat(rw(rw(a + A_CONFIG) + C_BASE));
        let status;
        if intstat & 2 != 0 {
            delay_us(3000);
            status = scsi_adaptec_fn_0245d0(rw(a + A_CONFIG)) & 0xff;
        } else if intstat & 0xd != 0 {
            status = adp_abnormal_interrupt(rw(a + A_CONFIG), intstat & 0xff) & 0xff;
        } else {
            status = 0;
        }
        adp_clear_error_bit(rw(rw(a + A_CONFIG) + C_BASE));
        if status == 2 || status == 4 {
            if verbose() {
                printf(MSG_FINISHED_POLLING, &[]);
            }
            return 0;
        }
        let pci_status = dev_rw(PCI_ERROR_STATUS);
        if pci_status & PCI_ERROR_MASK != 0 {
            let latched = dev_rw(PCI_ERROR_ADDRESS);
            printf(MSG_PCI_ERROR, &[rb(a + A_NUMBER), count]);
            printf(MSG_PCI_LATCH, &[pci_status, latched]);
            dev_ww(PCI_ERROR_STATUS, 0);
            printf(MSG_PCI_STATUS_A, &[pci_get_cfg(rw(a + A_PCI_HANDLE), PCI_COMMAND_REG)]);
            printf(MSG_CLEAR_ERROR, &[]);
            pci_put_cfg(rw(a + A_PCI_HANDLE), PCI_COMMAND_REG, PCI_COMMAND_ENABLE);
            dev_wb(rw(a + A_BASE) + INTSTAT_CLEAR, 0x1f);
            printf(MSG_PCI_STATUS_B, &[pci_get_cfg(rw(a + A_PCI_HANDLE), PCI_COMMAND_REG)]);
            return u32::MAX;
        }
        delay_us(1000);
        count += 1;
        if rw(a + A_TIMEOUT).wrapping_mul(1000) < count {
            printf(MSG_TIMED_OUT, &[rb(a + A_NUMBER), rb(rw(a + A_ACTIVE) + R_TARGET)]);
            let active = rw(a + A_ACTIVE);
            scsi_adaptec_fn_01abc0(rw(active + R_CDB), rw(active + R_CDB_LENGTH));
            printf(MSG_TIMED_OUT_COUNT, &[count, rw(a + A_TIMEOUT), intstat & 0xff]);
            return u32::MAX;
        }
    }
}

/// A command block finished: set the request's status from the chip's and call its completion routine.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_scb_completed(block: u32) {
    let request = rw(block + B_REQUEST);
    if verbose() {
        printf(MSG_COMPLETED, &[rb(request + R_ADAPTER), rb(request + R_TARGET)]);
    }
    let n = rb(request + R_ADAPTER);
    let a = adapter(n);
    let state = rb(block + B_STATE) as u8 as i8 as i32;
    let mut run_done = true;
    match state {
        0 => {
            printf(MSG_PENDING, &[]);
            return;
        }
        1 => {
            ww(request + R_STATUS, 0);
            wb(request + R_SCSI_STATUS, 0);
        }
        2 | 4 => {
            if state == 2 {
                ww(request + R_STATUS, 2);
                printf(MSG_ABORTED, &[n, rb(request + R_TARGET), 2]);
            }
            let status = convert_hastatus(rb(block + B_SCB_STATUS));
            ww(request + R_STATUS, status);
            wb(request + R_SCSI_STATUS, 0);
            let target_status = rb(block + B_STATUS_A) as u8 as i8 as i32;
            if target_status == 2 {
                ww(request + R_STATUS, 0);
                wb(request + R_SCSI_STATUS, 2);
            } else if status == 2 && target_status == 8 {
                ww(request + R_STATUS, 0);
                wb(request + R_SCSI_STATUS, 8);
            } else if status == 2 && rb(block + B_SCB_STATUS) as u8 as i8 == 0x12 {
                let command = rb(block + B_CDB_COPY);
                let residual = rw(rw(a + A_SEQ_BUFFER) + 4);
                if (command == 0x28 || command == 8) && (residual as i32) < 0 && (residual & RESIDUAL_MASK) < 0x200 {
                    ww(request + R_STATUS, 0);
                } else {
                    printf(MSG_OVERFLOW, &[rb(request + R_ADAPTER), rb(request + R_TARGET), 2]);
                }
            } else if status == 2 {
                printf(MSG_HARD_ERROR, &[rb(request + R_ADAPTER), rb(request + R_TARGET), 2]);
                scsi_adaptec_fn_01ab50(rb(block + B_SCB_STATUS));
                printf(MSG_NEWLINE_A, &[]);
                printf(MSG_CDB, &[]);
                scsi_adaptec_fn_01abc0(rw(request + R_CDB), rw(request + R_CDB_LENGTH));
            }
        }
        0x80 => {
            ww(request + R_STATUS, 2);
            wb(request + R_SCSI_STATUS, 0);
            printf(MSG_INVALID_COMMAND, &[]);
        }
        _ => {
            ww(request + R_STATUS, 2);
            wb(request + R_SCSI_STATUS, 0);
            printf(MSG_UNKNOWN_CODE, &[state as u32]);
            run_done = false;
        }
    }
    if run_done {
        let done = rw(request + R_DONE);
        if done != 0 {
            call1(done, request);
        }
    }
}

/// Reset the chip, set up its PCI configuration and its first-time state; 0, or the failure of the
/// configuration setup.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp78_reset_chip(a: u32) -> u32 {
    adp_pci_write_cfg(rw(a + A_PCI_HANDLE), (rw(a + A_BASE) & PHYS_MASK).wrapping_add(PCI_WINDOW_RESET));
    let control = rw(a + A_BASE) + HCNTRL;
    dev_wb(control, 1);
    delay_us(10000);
    dev_wb(control, 4);
    delay_us(10000);
    let mut tries = 0;
    loop {
        let v = dev_rb(control);
        if v & 1 == 0 {
            break;
        }
        printf(MSG_RESET_STUCK, &[v]);
        delay_us(1000);
        tries += 1;
        if tries == 5 {
            break;
        }
    }
    dev_wb(rw(a + A_BASE) + INTSTAT_CLEAR, 0x1f);
    pci_put_cfg(rw(a + A_PCI_HANDLE), PCI_COMMAND_REG, PCI_COMMAND_ENABLE);
    pci_get_cfg(rw(a + A_PCI_HANDLE), PCI_COMMAND_REG);
    dev_ww(PCI_ERROR_STATUS, 0);
    dev_ww(PCI_ERROR_ADDRESS, 0);
    let config = malloc(CFG_SIZE);
    memset_zero(config, CFG_SIZE);
    let rc = init_cfp_struct(a, config);
    if rc != 0 {
        free(config);
        return rc;
    }
    ww(a + A_AUX, malloc(0xc));
    let buffer = malloc(0x1000);
    ww(a + A_SEQ_BUFFER, buffer);
    memset_zero(buffer, 0x1000);
    ww(a + A_CONFIG, config);
    dev_ww(PCI_ERROR_STATUS, 0);
    dev_ww(PCI_ERROR_ADDRESS, 0);
    0
}

/// Put the chip's command, latency and cache-line registers in the state the driver wants.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_pci_write_cfg(handle: u32, _window: u32) {
    pci_put_cfg(handle, PCI_COMMAND_REG, PCI_COMMAND_ENABLE);
    pci_put_cfg(handle, 4, 0x46);
    pci_put_cfg(handle, 0xc, 0x20);
    pci_put_cfg(handle, 0xd, 0x10);
}

fn rmw8(addr: u32, f: impl FnOnce(u32) -> u32) {
    wb(addr, f(rb(addr) as u8 as i8 as i32 as u32));
}

/// Build the controller's configuration record from the adapter and start the chip with it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn init_cfp_struct(a: u32, config: u32) -> u32 {
    let number = rb(a + A_NUMBER);
    wb(config + C_REVISION, rb(a + A_ZERO));
    wh(config + C_HALF_42, 2);
    wh(config + C_HALF_46, 0x10);
    wh(config + C_HALF_44, 0x10);
    rmw8(config + C_FLAGS_2, |v| v & 0xff7f);
    wb(config + C_SLOT, rb(a + A_SLOT));
    ww(config + C_BASE, rw(a + A_BASE));
    let device = pci_get_cfg(rw(a + A_PCI_HANDLE), 2);
    rmw8(config + C_FLAGS_2, |v| v & 0xffbf);
    rmw8(config + C_FLAGS_0, |v| v | 1);
    wb(config + C_BYTE_23, 0x10);
    wh(config + C_HALF_36, 0xffff);
    rmw8(config + C_FLAGS_0, |v| v | 2);
    rmw8(config + C_FLAGS_1, |v| v | 1);
    rmw8(config + C_FLAGS_0, |v| v & 0xffbf);
    rmw8(config + C_FLAGS_1, |v| v | 0x80);
    wh(config + C_HALF_14, 2);
    wh(config + C_DEVICE, device);
    ww(config + C_FLAGS_0, rw(config + C_FLAGS_0) | 0x60);
    wb(config + C_BYTE_17, 0);
    rmw8(config + C_FLAGS_1, |v| v | 8);
    rmw8(config + C_FLAGS_1, |v| v | 4);
    adp78_set_host_id(number, config);
    let queue = malloc(0xe8);
    memset_zero(queue, 0xe8);
    ww(config + C_QUEUE_PHYS, queue & PHYS_MASK);
    ww(config + C_QUEUE, queue);
    let rc = adp_reset_channel_and_bus(config);
    if verbose() {
        printf(MSG_CONFIG_DONE, &[]);
    }
    rc
}

/// Set the host id and the per-target options from the environment.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp78_set_host_id(number: u32, config: u32) {
    let mut wide_mask: u32 = 0;
    let host = getenv(VAR_HOST_ID);
    if host != 0 {
        let value = atoi_hex_or_dec(host);
        wb(config + C_HOST_ID, value);
        if value & 0xff != 0 {
            printf(MSG_BAD_HOST_ID, &[value & 0xff]);
            wb(config + C_HOST_ID, 0);
        }
        HOST_IDS.get()[0] = rb(config + C_HOST_ID);
        // Stock fills controllers 2 to 9 and leaves 1 as it was.
        for slot in 2..MAX_ADAPTERS as usize {
            HOST_IDS.get()[slot] = rb(config + C_HOST_ID);
        }
    } else {
        wb(config + C_HOST_ID, HOST_IDS.get().get(number as usize).copied().unwrap_or(0));
    }
    if number == 1 {
        let shared = getenv(VAR_SHARED_DISK);
        if shared != 0 {
            printf(MSG_SHARED_DISK, &[shared]);
            if atoi_hex_or_dec(shared) != 0 {
                printf(MSG_HOST_ID_7, &[number]);
                wb(config + C_HOST_ID, 7);
            }
        }
    }
    let sync = getenv(VAR_SYNC_ENABLE);
    let mut sync_enable: u32 = 0;
    if sync != 0 {
        let cell = &mut sync_enable as *mut u32 as usize as u32;
        parse_sync_enable(sync, cell);
        sync_enable = rw(cell);
    }
    wb(config + C_BYTE_19, CONFIG_BYTE_19 as u32);
    rmw8(config + C_FLAGS_0, |v| (((CONFIG_FLAG_BIT_2 << 2) & 4) | (v & 0xfffb)) & 0xff);
    rmw8(config + C_FLAGS_0, |v| (((CONFIG_FLAGS_BITS_4_3 << 3) & 0x18) | (v & 0xffe7)) & 0xff);
    let targets = rb(config + C_MAX_TARGETS);
    let mut target: u32 = 0;
    while (target as i32) < targets as i32 {
        let bit = 1u32 << (target & 31);
        let template = TARGET_OPTION_TEMPLATE as u32;
        if template & 2 != 0 {
            wide_mask = (wide_mask | bit) & 0xffff;
        }
        if bit & sync_enable != 0 {
            wh(config + C_SYNC_MASK, rh(config + C_SYNC_MASK) | bit);
            wb(config + C_OPTIONS + target, template & 0xf1);
        } else {
            wh(config + C_SYNC_MASK, rh(config + C_SYNC_MASK) & !bit);
            wb(config + C_OPTIONS + target, 0);
        }
        target += 1;
    }
    wh(config + C_WIDE_MASK, wide_mask);
}

/// Fill a command block: target, adapter configuration, request, the transfer and sense buffers.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_stub_h(block: u32, config: u32, request: u32, buffer: u32, target: u32) {
    wb(block + B_TARGET, target);
    ww(block + B_CONFIG, config);
    ww(block + B_REQUEST, request);
    wb(block + B_KIND, 2);
    ww(block + B_SG_LIST, 0);
    ww(block + B_CDB_PHYS, (block + B_CDB_COPY) & PHYS_MASK);
    rmw8(block + B_FLAGS_A, |v| v & 0xfffe);
    ww(block + B_DATA_BUS, (buffer & PHYS_MASK) | BUS_MEMORY);
    ww(block + B_SG_BUS, ((block + B_SG_COUNT) & PHYS_MASK) | BUS_MEMORY);
}

/// Prepare a command block for `request`: its transfer mapped for the chip, its flags and ids set
/// and its CDB copied in.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_cache_inval_for_dma(block: u32, request: u32) {
    let count = adp_dma_mapbp(block, request);
    if count == u32::MAX {
        return;
    }
    wb(block + B_COUNT, if (count as i32) < 0x100 { count } else { 0xff });
    rmw8(block + B_FLAGS_E, |v| v & 0xff7f);
    rmw8(block + B_FLAGS_A, |v| v & 0xfffd);
    ww(block + B_DONE_WORD, 0);
    rmw8(block + B_FLAGS_E, |v| v | 0x40);
    wb(block + B_SCB_STATUS, 0);
    rmw8(block + B_FLAGS_E, |v| v & 0xffdf);
    rmw8(block + B_FLAGS_A, |v| v & 0xffbf);
    wb(block + B_STATUS_A, 0);
    rmw8(block + B_FLAGS_E, |v| v & 0xfffc);
    wb(block + B_TARGET_LUN, (rb(request + R_TARGET) << 4) | rb(request + R_LUN));
    rmw8(block + B_FLAGS_A, |v| v & 0xfffe);
    ww(block + B_SG_COUNT, 0);
    ww(block + B_SG_LIST, 0);
    ww(block + B_SENSE_AREA, 0);
    wb(block + B_CDB_LEN, rw(request + R_CDB_LENGTH));
    let len = (rw(request + R_CDB_LENGTH).wrapping_add(3) as i32) / 4 * 4;
    memmove(rw(request + R_CDB), block + B_CDB_COPY, len as u32);
    let data = rw(request + R_DATA);
    let length = rw(data + X_LENGTH);
    if length != 0 {
        cache_wb_inval_range(rw(data + X_BUFFER), length);
    }
}

/// The scatter-gather list for the request's transfer, or 0 for none; -1 for a transfer the chip
/// cannot do.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_dma_mapbp(block: u32, request: u32) -> u32 {
    let a = adapter(rb(request + R_ADAPTER));
    let list = rw(a + A_SEQ_BUFFER);
    let data = rw(request + R_DATA);
    let mut count = 0;
    if data != 0 && rw(data + X_LENGTH) != 0 {
        if rw(data + X_FLAGS) & X_FLAGS_DIRECTION == X_FLAGS_BUFFER_POINTER {
            printf(MSG_NO_MAPBP, &[]);
            return u32::MAX;
        }
        count = adp_dma_map(list, rw(data + X_BUFFER), rw(data + X_LENGTH), 0);
    }
    let _ = block;
    if count == 0 {
        count = 1;
        ww(list, 0);
        ww(list + 4, SG_LAST);
        cache_wb_inval_range(list, 8);
    }
    let data = rw(request + R_DATA);
    let length = rw(data + X_LENGTH);
    if length != 0 {
        cache_wb_inval_range(rw(data + X_BUFFER), length);
    }
    count
}

/// Fill `list` with {bus address, length} pairs for `bytes` bytes at `address`, one per 4 KiB page;
/// the number of pairs, or -1 for an address the chip cannot reach or a transfer of 512 pages.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_dma_map(list: u32, address: u32, bytes: u32, view: u32) -> u32 {
    if verbose() {
        printf(MSG_DMA_MAP, &[list, address, bytes, view]);
    }
    let mut address = address;
    if address >= KSEG2_START && address < KSEG2_END {
        printf(MSG_DMA_KSEG2, &[address]);
        return u32::MAX;
    }
    if (address >= KSEG0_START && address < KSEG1_START) || (address >= KSEG1_START && address < KSEG2_START) {
        address &= PHYS_MASK;
    }
    let page_left = 0x1000 - (address & 0xfff);
    let mut piece = if bytes < page_left { bytes } else { page_left };
    ww(list, address | view);
    ww(list + 4, piece);
    if verbose() {
        printf(MSG_DMA_FIRST, &[0, address | view, piece]);
    }
    let mut left = bytes - piece;
    address = address.wrapping_add(piece);
    let mut index: u32 = 1;
    let mut entry = list + 8;
    while left != 0 {
        piece = if left < 0x1000 { left } else { 0x1000 };
        let bus = (address & PHYS_MASK) | view;
        ww(entry, bus);
        ww(entry + 4, piece);
        if verbose() {
            printf(MSG_DMA_NEXT, &[index, bus, piece]);
        }
        index += 1;
        left -= piece;
        address = address.wrapping_add(piece);
        entry += 8;
        if index >= 0x200 {
            return u32::MAX;
        }
    }
    let last = list + index * 8 - 8;
    ww(last + 4, rw(last + 4) | SG_LAST);
    cache_wb_inval_range(list, index * 8);
    index
}

/// The request status for a chip status code.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn convert_hastatus(code: u32) -> u32 {
    match code & 0xff {
        0 | 4 | 5 | 18 | 19 | 20 | 23 | 27 | 28 | 32 | 34 | 35 | 48 => 2,
        17 => 1,
        33 => 5,
        other => {
            printf(MSG_UNKNOWN_STATUS, &[other]);
            2
        }
    }
}

/// Name the reason of a hard error.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01ab50(code: u32) {
    match code & 0xff {
        0x13 => printf(MSG_BUS_FREE, &[code & 0xff]),
        0x14 => printf(MSG_PHASE_ERROR, &[code & 0xff]),
        other => printf(MSG_UNKNOWN_HARD, &[other]),
    }
}

/// Print `n` bytes at `p` in hex, then a newline.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01abc0(p: u32, n: u32) {
    let mut i = 0;
    if (n as i32) > 0 {
        loop {
            printf(FMT_HEX_BYTE, &[rb(p + i)]);
            i += 1;
            if i == n {
                break;
            }
        }
    }
    printf(MSG_NEWLINE_B, &[]);
}

/// Reset the chip's channel and bus, load the sequencer and start it; 0xffff when the sequencer
/// program does not verify.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_reset_channel_and_bus(config: u32) -> u32 {
    let base = rw(config + C_BASE);
    adp_isr_helper(config);
    if adp_pci_read_helper(config) != 0 {
        return 0xffff;
    }
    adp_write_u8(base + SCSIID, rb(config + C_HOST_ID));
    if rh(config + C_DEVICE) == DEVICE_OPTIONAL {
        let control = base + SBLKCTL_B;
        adp_write_u8(control, 0x20);
        while adp_read_u8(control) & 0x80 != 0 {}
        adp_write_u8(control, 0x28);
        let select = base + SBLKCTL_A;
        if rw(config + C_FLAGS_0) << 13 >> 31 != 0 {
            adp_write_u8(select, 0x58);
            adp_write_u8(select, 0x48);
        } else {
            adp_write_u8(select, 0x18);
            adp_write_u8(select, 8);
        }
        adp_write_u8(select, 0);
        adp_write_u8(control, 0);
        let blkctl = base + SBLKCTL;
        adp_write_u8(blkctl, adp_read_u8(blkctl) & 0x3f);
    }
    adp_reset_bus_helper(base);
    if verbose() {
        printf(MSG_RESET_BUS_DONE, &[]);
    }
    adp_reset_channel(config);
    if verbose() {
        printf(MSG_RESET_CHANNEL_DONE, &[]);
    }
    adp_write_u8(base + SEQCTL, 0x32);
    adp_write_u8(base + REG_68, 0x80);
    adp_write_u8(base + REG_86, 0x80);
    adp_write_u8(base + SXFRCTL0, 0x80);
    adp_write_u8(base + NEGO_MASK_MID, !rb(config + C_WIDE_MASK + 1) & 0xff);
    let second = adp_swizzle_helper((adp_swizzle_helper(0x31) + 1) & 0xff);
    adp_write_u8(base + second, !rb(config + C_WIDE_MASK) & 0xff);
    if adp_read_intstat(base) & 0xd != 0 {
        if adp_read_u8(base + CLRSINT1) & 0x20 != 0 {
            scsi_adaptec_fn_01b030(config);
        }
        adp_write_u8(base + CLRINT, 4);
    }
    adp_clear_error_bit(base);
    0
}

/// Load the sequencer program into the chip and read it back to check it; -1 when it differs.
/// The program is data in the stock image, copied at build time (`assets.d/scsi-adaptec.txt`).
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_pci_read_helper(config: u32) -> u32 {
    let base = rw(config + C_BASE);
    adp_write_u8(base + SEQCTL, 0x81);
    adp_write_u8(base + SEQADDR0, 0);
    adp_write_u8(base + SEQADDR1, 0);
    for i in 0..SEQUENCER_LENGTH {
        adp_write_u8(base + SEQRAM, u32::from(crate::assets::byte(SEQUENCER_BASE + i)));
    }
    adp_write_u8(base + SEQCTL, 0x80);
    adp_write_u8(base + SEQCTL, 0x81);
    adp_write_u8(base + SEQADDR0, 0);
    adp_write_u8(base + SEQADDR1, 0);
    for i in 0..SEQUENCER_LENGTH {
        if adp_read_u8(base + SEQRAM) != u32::from(crate::assets::byte(SEQUENCER_BASE + i)) {
            return u32::MAX;
        }
    }
    adp_write_u8(base + SEQCTL, 0x80);
    0
}

/// Add the adapter node (class controller, type SCSI) under `parent` and scan its targets.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_add_scsi_adapter_node(parent: u32, name: u32, number: u32) {
    let length = strlen(name);
    let ident = malloc(length + 1);
    strcpy(ident, name);
    let t = ADAPTER_NODE_TEMPLATE.get();
    t[4] = number;
    t[7] = length + 1;
    t[8] = ident;
    let node = add_child(parent, ADAPTER_NODE_TEMPLATE.as_ptr() as usize as u32, 0);
    adp_scan_targets(node);
}

/// The last status `scsi_adaptec_fn_01e4a8` saw.
static LAST_STATUS: Global<u32> = Global::new(0);
/// START STOP UNIT with the start bit, which the scan sends to a disk it has found.
static START_UNIT_CDB: Global<[u8; 8]> = Global::new([0x1b, 0, 0, 0, 1, 0, 0, 0]);

/// Spin up the disk at (`adapter`, `target`, `lun`); 0.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01e43c(adapter_no: u32, target: u32, lun: u32, _config: u32) -> u32 {
    let buffer = calloc_dma(8);
    scsi_adaptec_fn_01e4a8(adapter_no, target, lun, START_UNIT_CDB.as_ptr() as usize as u32, 6, buffer, 8);
    free_dma(buffer);
    0
}

/// Send a command with up to two retries; `buffer` when it completed, 0 otherwise.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn scsi_adaptec_fn_01e4a8(adapter_no: u32, target: u32, lun: u32, cdb: u32, cdb_len: u32, buffer: u32, length: u32) -> u32 {
    let mut retries: u32 = 2;
    let request = allocsubchannel(adapter_no & 0xff, target & 0xff, lun & 0xff);
    if request == 0 {
        return 0;
    }
    let xfer = calloc(X_SIZE, 1);
    if xfer == 0 {
        return 0;
    }
    ww(request + R_DONE, 0);
    ww(request + R_CDB, cdb);
    ww(request + R_DATA, xfer);
    ww(request + R_TIMEOUT_MS, 0xfa0);
    ww(request + R_CDB_LENGTH, cdb_len);
    let result;
    loop {
        memset_zero(buffer, length);
        ww(xfer + X_BUFFER, buffer);
        ww(xfer + X_LENGTH, length);
        ww(xfer + X_FLAGS, 9);
        doscsi(request);
        let status = rw(request + R_STATUS);
        *LAST_STATUS.get() = status;
        if status == 0 && rb(request + R_SCSI_STATUS) == 0 {
            result = buffer;
            break;
        }
        retries = retries.wrapping_sub(1);
        if retries == 0 || status == 1 {
            result = 0;
            break;
        }
        delay_us(if status == 2 || status == 5 { 0x7a120 } else { 0x2710 });
    }
    freesubchannel(request);
    scsi_glue_hook(xfer);
    result
}

/// Scan the targets of the adapter node `parent`, make a controller node and a peripheral node for
/// each device that answers INQUIRY, and name the driver that serves it.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_scan_targets(parent: u32) {
    let number = rw(parent + crate::config_tree_core::KEY);
    let mut first: u32 = 0;
    adp_stub_i(number & 0xff, 1);
    if number == 1 {
        let hack = getenv(VAR_SHARED_DISK_SCAN);
        if hack != 0 {
            printf(MSG_SHARED_DISK_SCAN, &[hack]);
            if atoi_hex_or_dec(hack) != 0 {
                first = 3;
                printf(MSG_MINTARG, &[number, 3]);
            }
        }
    }
    let limit: u32 = if number == 0 { 5 } else { 0x10 };
    let mut target = first & 0xff;
    let mut name = [0u8; 0x1c];
    let name_at = name.as_mut_ptr() as usize as u32;
    while (first as i32) < limit as i32 && (target as i32) < limit as i32 {
        let host = HOST_IDS.get().get(number as usize).copied().unwrap_or(0);
        if target != host {
            let inquiry = scsi_inq(number & 0xff, target, 0);
            if inquiry != 0 && rb(inquiry) & 0x10 != 0x10 {
                strncpy(name_at, inquiry + 8, 8);
                wb(name_at + 8, 0);
                trim_spaces(name_at);
                strcat(name_at, static_addr(STR_SPACE));
                strncat(name_at, inquiry + 0x10, 0x10);
                wb(name_at + 0x19, 0);
                trim_spaces(name_at);
                let c = CONTROLLER_TEMPLATE.get();
                c[7] = strlen(name_at);
                c[8] = name_at;
                let kind = rb(inquiry);
                let shown_name;
                let shown_prefix;
                let driver;
                let controller;
                let peripheral;
                match kind {
                    0 => {
                        driver = disk_driver_entry();
                        shown_name = static_addr(NAME_DISK);
                        let removable = rb(inquiry + 1) & 0x80 != 0;
                        shown_prefix = static_addr(if removable { NAME_REMOVABLE } else { NAME_EMPTY_A });
                        c[1] = 0xf;
                        c[4] = target;
                        controller = add_child(parent, CONTROLLER_TEMPLATE.as_ptr() as usize as u32, 0);
                        if controller == 0 {
                            config_malloc_failed(NAME_DISK_CTRL);
                        }
                        let p = PERIPHERAL_TEMPLATE.get();
                        let mut data = [0u32; 9];
                        let data_at = data.as_mut_ptr() as usize as u32;
                        if removable {
                            p[1] = 0x1c;
                            p[2] = 0x64;
                            p[6] = 0x24;
                            memset_zero(data_at, 0x24);
                            wh(data_at, 1);
                            wh(data_at + 2, 0xa);
                            ww(data_at + 4, static_addr(NAME_FLOPPY));
                        } else {
                            p[1] = 0x1b;
                            p[2] = 0x60;
                            p[6] = 0x1c;
                            memset_zero(data_at, 0x1c);
                            if number == 0 {
                                scsi_adaptec_fn_01e43c(number & 0xff, target & 0xff, 0, data_at);
                            }
                            wh(data_at, 1);
                            wh(data_at + 2, 0xa);
                            ww(data_at + 4, static_addr(NAME_SCSIDISK));
                        }
                        p[4] = 0;
                        peripheral = add_child(controller, PERIPHERAL_TEMPLATE.as_ptr() as usize as u32, data_at);
                        if peripheral == 0 {
                            config_malloc_failed(NAME_SCSI_DISK);
                        }
                        set_component_key(peripheral, driver);
                        let _ = shown_name;
                    }
                    1 => {
                        driver = tape_driver_entry();
                        shown_prefix = inquiry;
                        let _ = tape_name_suffix(inquiry);
                        sprintf(inquiry, FMT_TYPE, tape_name_suffix(inquiry));
                        shown_name = static_addr(NAME_TAPE);
                        c[1] = 0x10;
                        c[4] = target;
                        controller = add_child(parent, CONTROLLER_TEMPLATE.as_ptr() as usize as u32, 0);
                        if controller == 0 {
                            config_malloc_failed(NAME_TAPE_CTRL);
                        }
                        let p = PERIPHERAL_TEMPLATE.get();
                        p[1] = 0x1d;
                        p[2] = 0x64;
                        p[6] = 0;
                        p[4] = 0;
                        peripheral = add_child(controller, PERIPHERAL_TEMPLATE.as_ptr() as usize as u32, 0);
                        if peripheral == 0 {
                            config_malloc_failed(NAME_SCSI_TAPE);
                        }
                        set_component_key(peripheral, driver);
                    }
                    _ => {
                        let p = PERIPHERAL_TEMPLATE.get();
                        if kind & 0x1f == 5 {
                            c[1] = 0x11;
                            p[1] = 0x1b;
                            p[2] = 0x26;
                            shown_name = static_addr(NAME_CDROM);
                            scsi_inq_019ac4(number, target, 0);
                        } else {
                            c[1] = 0x1a;
                            p[1] = 0x28;
                            p[2] = 0;
                            shown_name = inquiry;
                            sprintf(inquiry, FMT_DEVICE_TYPE, kind & 0x1f);
                        }
                        p[6] = 0;
                        c[4] = target;
                        controller = add_child(parent, CONTROLLER_TEMPLATE.as_ptr() as usize as u32, 0);
                        if controller == 0 {
                            config_malloc_failed(NAME_OTHER_CTRL);
                        }
                        p[4] = 0;
                        peripheral = add_child(controller, PERIPHERAL_TEMPLATE.as_ptr() as usize as u32, 0);
                        if peripheral == 0 {
                            config_malloc_failed(NAME_SCSI_DEVICE);
                        }
                        if rw(controller + crate::config_tree_core::TYPE) == 0x11 {
                            set_component_key(peripheral, disk_driver_entry());
                        }
                        shown_prefix = static_addr(NAME_EMPTY_B);
                    }
                }
                if *LIST_DEVICES.get() != 0 {
                    let tail = if shown_prefix != 0 { shown_prefix } else { static_addr(NAME_EMPTY_C) };
                    console_log(6, MSG_SCSI_LINE, shown_name, tail, number, target);
                    console_log(6, MSG_CLOSE_LINE, 0, 0, 0, 0);
                }
            }
        }
        target = (target + 1) & 0xff;
        if (target as i32) >= limit as i32 {
            break;
        }
    }
    adp_stub_i(number & 0xff, 0);
}

/// Cut trailing spaces off the string at `s`.
fn trim_spaces(s: u32) {
    let end = s + strlen(s);
    let mut p = end - 1;
    if rb(p) == 0x20 {
        loop {
            let before = rb(p - 1);
            wb(p, 0);
            p -= 1;
            if before != 0x20 {
                break;
            }
        }
    }
}

/// Swap the bytes of each word of the `length` bytes at `buffer`, 0xc000 at a time through a bounce
/// buffer; -1 when either is not word aligned.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn osm_swizzle(buffer: u32, length: u32) -> u32 {
    if length & 3 != 0 {
        crate::scsi_adaptec_ext::console_log(4, MSG_SWIZZLE_LEN, length, 0, 0, 0);
        return u32::MAX;
    }
    if buffer & 3 != 0 {
        crate::scsi_adaptec_ext::console_log(4, MSG_SWIZZLE_ALIGN, buffer, 0, 0, 0);
        return u32::MAX;
    }
    let mut at = buffer;
    let mut left = length;
    while left != 0 {
        let piece = if left < 0xc000 { left } else { 0xc000 };
        memmove(at, BOUNCE.as_ptr() as usize as u32, piece);
        left -= piece;
        let mut i = 0;
        while i < piece {
            let src = BOUNCE.as_ptr() as usize as u32 + i;
            wb(at + i, rb(src + 3));
            wb(at + i + 1, rb(src + 2));
            wb(at + i + 2, rb(src + 1));
            wb(at + i + 3, rb(src));
            i += 4;
        }
        at += piece;
    }
    0
}

/// The bounce buffer `osm_swizzle` copies through.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".bss.late"))]
static BOUNCE: Global<[u8; 0xc000]> = Global::new([0; 0xc000]);

/// The read and write of one register byte are in `scsi_adaptec_ext` as `adp_read_u8` and
/// `adp_write_u8`; these are SGI's names for them.
#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_read_u8_item(addr: u32) -> u32 {
    adp_read_u8(addr)
}

#[cfg_attr(feature = "fixture", inline(never))]
pub fn adp_write_u8_item(addr: u32, v: u32) {
    adp_write_u8(addr, v)
}
