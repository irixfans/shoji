//! The driver's messages and names, copied from the stock firmware's read-only data; the address of each is above it.

#![allow(dead_code)]

// 0x8104d6c0
pub const MSG_REGISTERING: &[u8] = b"adp78_earlyinit: registering myself with PCI inf.\n\0";
// 0x8104d6f4
pub const NAME_INTEGRAL: &[u8] = b"integral\0";
// 0x8104d700
pub const NAME_OPTIONAL_PCI: &[u8] = b"optional PCI\0";
// 0x8104d710
pub const MSG_REGISTER_FAILED: &[u8] = b"adp78_earlyinit: pci_register for %s scsi failed\n\0";
// 0x8104d744
pub const MSG_ATTACH_BASES: &[u8] = b"adp78attach: e_base3 (config) 0x%x e_base (device regs) 0x%x\n\0";
// 0x8104d784
pub const MSG_FOUND: &[u8] = b"adaptec found at slot %d; assigning controller number %d\n\0";
// 0x8104d7c0
pub const MSG_ALREADY_ATTACHED: &[u8] = b"adp78attach: adap %d already attached\n\0";
// 0x8104d7e8
pub const MSG_INIT_FAILED: &[u8] = b"adp78edtinit: init_adapter failed\0";
// 0x8104d80c
pub const NODE_NAME: &[u8] = b"ADP7880\0";
// 0x8104d814
pub const MSG_NO_DETACH: &[u8] = b"adp78detach: don't know how to detach\n\0";
// 0x8104d83c
pub const MSG_ERROR: &[u8] = b"adp78error\n\0";
// 0x8104d848
pub const MSG_ALLOC_RANGE: &[u8] = b"allocsubchannel: adap %d targ %d lun %d out of range\n\0";
// 0x8104d880
pub const MSG_ALLOC_ADAPTER: &[u8] = b"allocsubchannel: bad adapter number %d\n\0";
// 0x8104d8a8
pub const MSG_ALLOC_BUSY: &[u8] = b"allocsubchannel: adapter %d targ %d lun %d is busy\n\0";
// 0x8104d8dc
pub const MSG_FREE_NULL: &[u8] = b"freesubchannel: got null sp\n\0";
// 0x8104d8fc
pub const MSG_FREE_BAD: &[u8] = b"freesubchannel: bad free adap %d targ %d\n\0";
// 0x8104d928
pub const MSG_DOSCSI_ADAPTER: &[u8] = b"doscsi: bad adapter number %d\n\0";
// 0x8104d948
pub const MSG_CORRUPT: &[u8] = b"scb is corrupted.  is 0x%x should be 0x%x\n\0";
// 0x8104da1c
pub const MSG_INQ_ADAPTER: &[u8] = b"scsi_inq: bad adapter number %d\n\0";
// 0x8104da40
pub const MSG_INQ_ERROR: &[u8] = b"scsi_inq: error 0x%x status 0x%x\n\0";
// 0x8104da64
pub const MSG_MODESEL_ADAPTER: &[u8] = b"scsi_inq: bad adapter number %d\n\0";
// 0x8104da88
pub const MSG_MODESEL_ERROR: &[u8] = b"scsi_modesel: error 0x%x status 0x%x\n\0";
// 0x8104dab0
pub const MSG_POLLING: &[u8] = b"polling for command complete\n\0";
// 0x8104dad0
pub const MSG_PCI_ERROR: &[u8] = b"PCI error during SCSI command on controller %d count %d\n\0";
// 0x8104db0c
pub const MSG_PCI_LATCH: &[u8] = b"pci_err_stat 0x%x pci_error_addr 0x%x\n\0";
// 0x8104db34
pub const MSG_PCI_STATUS_A: &[u8] = b"Adaptec PCI status 0x%x\n\0";
// 0x8104db50
pub const MSG_CLEAR_ERROR: &[u8] = b"Attempt to clear error\n\0";
// 0x8104db68
pub const MSG_PCI_STATUS_B: &[u8] = b"Adaptec PCI status 0x%x\n\0";
// 0x8104db84
pub const MSG_TIMED_OUT: &[u8] = b"SCSI command timed out on (%d, %d).\n\0";
// 0x8104dbac
pub const MSG_TIMED_OUT_COUNT: &[u8] = b"count %d ad_timeoutval %d intstat 0x%x\n\0";
// 0x8104dbd4
pub const MSG_FINISHED_POLLING: &[u8] = b"finished polling\n\0";
// 0x8104dbe8
pub const MSG_COMPLETED: &[u8] = b"PH_ScbCompleted: ctrl %d target %d\n\0";
// 0x8104dc0c
pub const MSG_PENDING: &[u8] = b"ScbCompleted: SP_Stat SCB_PENDING\0";
// 0x8104dc30
pub const MSG_ABORTED: &[u8] = b"scb command aborted ctrl %d target %d\n\0";
// 0x8104dc58
pub const MSG_OVERFLOW: &[u8] = b"SCSI overflow or underflow on (%d,%d).\0";
// 0x8104dc80
pub const MSG_HARD_ERROR: &[u8] = b"SCSI Hard Error on (%d,%d) \0";
// 0x8104dc9c
pub const MSG_NEWLINE_A: &[u8] = b"\n\0";
// 0x8104dca0
pub const MSG_CDB: &[u8] = b"cdb: \0";
// 0x8104dca8
pub const MSG_INVALID_COMMAND: &[u8] = b"PH_ScbCompleted: SP_Stat INV_SCB_CMD\0";
// 0x8104dcd0
pub const MSG_UNKNOWN_CODE: &[u8] = b"PH_ScbCompleted: unknown code 0x%x\n\0";
// 0x8104dcf4
pub const MSG_RESET_STUCK: &[u8] = b"reset not turned off hv=0x%x\n\0";
// 0x8104dd14
pub const MSG_CONFIG_DONE: &[u8] = b"init_cfp_struct: completed\n\0";
// 0x8104dd30
pub const VAR_HOST_ID: &[u8] = b"scsihostid\0";
// 0x8104dd3c
pub const MSG_BAD_HOST_ID: &[u8] = b"bad scsihostid?? %d.  Set to default of 0\n\0";
// 0x8104dd68
pub const VAR_SHARED_DISK: &[u8] = b"shared_disk_hack\0";
// 0x8104dd7c
pub const MSG_SHARED_DISK: &[u8] = b"shared_disk_hack = %s\n\0";
// 0x8104dd94
pub const MSG_HOST_ID_7: &[u8] = b"setting adap %d scsiid to 7\n\0";
// 0x8104ddb4
pub const VAR_SYNC_ENABLE: &[u8] = b"scsi_syncenable\0";
// 0x8104ddc4
pub const MSG_NO_MAPBP: &[u8] = b"*** don't know how to dma_mapbp ***\n\0";
// 0x8104ddec
pub const MSG_DMA_MAP: &[u8] = b"adp_dma_map: sgp 0x%x addr 0x%x bytes 0x%x view 0x%x\n\0";
// 0x8104de24
pub const MSG_DMA_KSEG2: &[u8] = b"adp_dma_map: KSEG2 addr? 0x%x\0";
// 0x8104de44
pub const MSG_DMA_FIRST: &[u8] = b"adp_dma_map: sg %d addr 0x%x len 0x%x\n\0";
// 0x8104de6c
pub const MSG_DMA_NEXT: &[u8] = b"adp_dma_map: sg %d addr 0x%x len 0x%x\n\0";
// 0x8104de94
pub const MSG_UNKNOWN_STATUS: &[u8] = b"convert_hastatus: unknown status 0x%x\n\0";
// 0x8104debc
pub const MSG_BUS_FREE: &[u8] = b"unexpected bus free (hastat 0x%x) -- check cabling\0";
// 0x8104def0
pub const MSG_PHASE_ERROR: &[u8] = b"phase error (hastat 0x%x) -- check cabling\0";
// 0x8104df1c
pub const MSG_UNKNOWN_HARD: &[u8] = b"unknown harderror (hastat 0x%x)\0";
// 0x8104df3c
pub const FMT_HEX_BYTE: &[u8] = b"%x \0";
// 0x8104df40
pub const MSG_NEWLINE_B: &[u8] = b"\n\0";
// 0x8104e010
pub const MSG_RESET_BUS_DONE: &[u8] = b"reset SCSI bus completed\n\0";
// 0x8104e02c
pub const MSG_RESET_CHANNEL_DONE: &[u8] = b"reset channel completed\n\0";
// 0x8104e048
pub const MSG_NON_INITIATOR: &[u8] = b"unknown non-initiator mode command\n\0";
// 0x8104e06c
pub const MSG_SETTING_NEGO: &[u8] = b"Ph_ResetChannel: setting nego for %d targets\n\0";
// 0x8104e09c
pub const MSG_TARGET_OPTION: &[u8] = b"targ %d: config_ptr->Cf_ScsiOption 0x%x\n\0";
// 0x8104e0c8
pub const MSG_RESETTING_BUS: &[u8] = b"Resetting SCSI bus\n\0";
// 0x8104e0dc
pub const MSG_RESTARTING: &[u8] = b"Restarting sequencer\n\0";
// 0x8104e0f4
pub const MSG_ABORT_NULL: &[u8] = b"Ph_TargetAbort: null scb even though active_scb index is %d\n\0";
// 0x8104e134
pub const MSG_SET_NEED_NEGO: &[u8] = b"Ph_SetNeedNego: for target %d\n\0";
// 0x8104e154
pub const MSG_NEGOTIATE: &[u8] = b"Ph_Negotiate: targ %d Cf_ScsiOption 0x%x negoinprog 0x%x\n\0";
// 0x8104e190
pub const MSG_SYNC_NEGO: &[u8] = b"Ph_SyncNego\n\0";
// 0x8104e1a0
pub const MSG_SYNC_PHASE: &[u8] = b"Ph_SyncNego: ph_extmsgo did not end in miphase, phase = 0x%x\0";
// 0x8104e1e0
pub const MSG_SYNC_REJECTED: &[u8] = b"Ph_SyncNego: rejected; negoInProg 0x%x\n\0";
// 0x8104e208
pub const MSG_WIDE_SENDING: &[u8] = b"Ph_WideNego: sending out wide message\n\0";
// 0x8104e230
pub const MSG_WIDE_PHASE: &[u8] = b"Ph_WideNego: ph_extmsgo did not end in miphase, phase = 0x%x\0";
// 0x8104e270
pub const MSG_WIDE_REJECTED: &[u8] = b"Ph_WideNego: wide negotiation rejected; negoinprog 0x%x\n\0";
// 0x8104e2ac
pub const MSG_EXT_TARGET: &[u8] = b"Ph_ExtMsgi: targ %d\n\0";
// 0x8104e2c4
pub const MSG_EXT_BYTE: &[u8] = b"[%d] = 0x%x\n\0";
// 0x8104e2d4
pub const MSG_EXT_DONE: &[u8] = b"Ph_ExtMsgi: done with targ %d, scsi_rate 0x%x\n\0";
// 0x8104e304
pub const MSG_HANDLE_MSGI: &[u8] = b"Ph_HandleMsgi: \n\0";
// 0x8104e318
pub const MSG_SELTO: &[u8] = b"Ph_IntSelto: config_ptr 0x%x scb_ptr 0x%x\n\0";
// 0x8104e344
pub const MSG_SELTO_MISMATCH: &[u8] = b"IntSelto: scb %d does not match adp_curr_scb_num %d\n\0";
// 0x8104e37c
pub const MSG_NEW_SCB: &[u8] = b"new scb %d scb_ptr 0x%x\n\0";
// 0x8104e398
pub const MSG_INT_FREE: &[u8] = b"Ph_IntFree: scb %d scb_ptr 0x%x\n\0";
// 0x8104e3bc
pub const MSG_CANNOT_PAUSE: &[u8] = b"SCSI chip malfunction (cannot pause) hcntrl=0x%x\n\0";
// 0x8104e3f0
pub const MSG_NOT_PAUSED: &[u8] = b"Ph_ReadIntstat: sequencer not paused hcntrl=0x%x\n\0";
// 0x8104e424
pub const MSG_FAST20_MAP: &[u8] = b"Ph_LogFast20Map: map 0x%x reg_value 0x%x\n\0";
// 0x8104e450
pub const MSG_ENQUE: &[u8] = b"Ph_OptimaEnque: sending %d phys 0x%x virt 0x%x\n\0";
// 0x8104e480
pub const FMT_HEX_WORD: &[u8] = b"0x%x \0";
// 0x8104e488
pub const MSG_NEWLINE_C: &[u8] = b"\n\0";
// 0x8104e48c
pub const MSG_CMD_COMPLETE_BAD: &[u8] = b"Ph_OptimaCmdComplete: bad scb_num %d\n\0";
// 0x8104e4b4
pub const MSG_CMD_COMPLETE_NULL: &[u8] = b"Ph_OptimaCmdComplete: NULL scb_ptr scb_num %d\n\0";
// 0x8104e4e4
pub const MSG_REQUEST_SENSE: &[u8] = b"OptimaRequestSense: sense_ptr 0x%x sense_len 0x%x\n\0";
// 0x8104e518
pub const MSG_PTR_ARRAYS: &[u8] = b"SCB_PTR_ARRAY 0x%x QOUT_PTR_ARRAY 0x%x\n\0";
// 0x8104e540
pub const MSG_MOV_PTR: &[u8] = b"MovPtrToScratch: 0x%x <- 0x%x\n\0";
// 0x8104e560
pub const MSG_ABORT_ACTIVE: &[u8] = b"Ph_OptimaAbortActive scb 0x%x\0";
// 0x8104ec44
pub const VAR_SHARED_DISK_SCAN: &[u8] = b"shared_disk_hack\0";
// 0x8104ec58
pub const MSG_SHARED_DISK_SCAN: &[u8] = b"shared_disk_hack = %s\n\0";
// 0x8104ec70
pub const MSG_MINTARG: &[u8] = b"setting adap %d mintarg to %d\n\0";
// 0x8104ec90
pub const STR_SPACE: &[u8] = b" \0";
// 0x8104ec94
pub const NAME_DISK: &[u8] = b"disk\0";
// 0x8104ec9c
pub const NAME_REMOVABLE: &[u8] = b"removable \0";
// 0x8104eca8
pub const NAME_EMPTY_A: &[u8] = b"\0";
// 0x8104ecac
pub const NAME_DISK_CTRL: &[u8] = b"disk ctrl\0";
// 0x8104ecb8
pub const NAME_FLOPPY: &[u8] = b"floppy\0";
// 0x8104ecc0
pub const NAME_SCSIDISK: &[u8] = b"scsidisk\0";
// 0x8104eccc
pub const NAME_SCSI_DISK: &[u8] = b"scsi disk\0";
// 0x8104ecd8
pub const NAME_TAPE: &[u8] = b"tape\0";
// 0x8104ece0
pub const FMT_TYPE: &[u8] = b" type %d\0";
// 0x8104ecec
pub const NAME_TAPE_CTRL: &[u8] = b"tape ctrl\0";
// 0x8104ecf8
pub const NAME_SCSI_TAPE: &[u8] = b"scsi tape\0";
// 0x8104ed04
pub const NAME_CDROM: &[u8] = b"CDROM\0";
// 0x8104ed0c
pub const FMT_DEVICE_TYPE: &[u8] = b" device type %u\0";
// 0x8104ed1c
pub const NAME_OTHER_CTRL: &[u8] = b"other ctrl\0";
// 0x8104ed28
pub const NAME_SCSI_DEVICE: &[u8] = b"scsi device\0";
// 0x8104ed34
pub const NAME_EMPTY_B: &[u8] = b"\0";
// 0x8104ed38
pub const MSG_SCSI_LINE: &[u8] = b"SCSI %s%s (%d,%d\0";
// 0x8104ed4c
pub const NAME_EMPTY_C: &[u8] = b"\0";
// 0x8104ed54
pub const MSG_CLOSE_LINE: &[u8] = b")\n\0";
// 0x8104fd20
pub const MSG_CURR_SCB_MISMATCH: &[u8] = b"adp_curr_scb_num does not match\n\0";
// 0x8104fd44
pub const MSG_NO_QOUT: &[u8] = b"no valid QOUT_PTR_ARRAY\n\0";
// 0x8104fd60
pub const MSG_ABNORMAL: &[u8] = b"processing abnormal interrupt\n\0";
// 0x8104fd80
pub const MSG_LOOP: &[u8] = b"loop %d: int_status 0x%x sstat1 0x%x\n\0";
// 0x8104fda8
pub const MSG_EXT_RESET: &[u8] = b"SCSI: external device signaled bus reset\n\0";
// 0x8104fdd4
pub const MSG_SEQ_INT: &[u8] = b"Sequencer int_status 0x%x scb_index 0x%x scb 0x%x\n\0";
// 0x8104fe08
pub const MSG_SCSI_INT: &[u8] = b"SCSI interrupt, sstat1 0x%x\n\0";
// 0x8104fe28
pub const MSG_BRKINT: &[u8] = b"BRKINT\n\0";
// 0x8104ff40
pub const MSG_SWIZZLE_LEN: &[u8] = b"osm_swizzle: len not mod 4 (%d)!\0";
// 0x8104ff64
pub const MSG_SWIZZLE_ALIGN: &[u8] = b"osm_swizzle: buf addr not mod 4 (0x%x)!\0";
