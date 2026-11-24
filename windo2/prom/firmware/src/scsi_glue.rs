//! Small helpers of the SCSI path: the unit's name for messages, byte copies that report no
//! failure, the request list and its completion, and the allocation wrappers. Stock keeps the
//! error of the last disk request in one word that the disk driver and the tape driver share.

use crate::rt::Global;
use crate::scsi_command_layer_regs::*;
use crate::scsi_ext::*;

/// The ARCS error of the last request: 0, or the code the request ended with.
pub static DISK_ERROR: Global<u32> = Global::new(0);

// 0x8104f840
static NAME_FORMAT: &[u8] = b"%s%dd%ds%d:\0";

/// Write the unit's name (`prefix` and the three numbers, "dks0d1s2:") to `dst`; returns `dst`.
pub fn scsi_glue_fn_022a20(prefix: u32, dst: u32, controller: u32, target: u32, lun: u32) -> u32 {
    sprintf4(dst, NAME_FORMAT, prefix, controller, target, lun);
    dst
}

/// Copy a user's bytes in; stock's copy cannot fail, so it answers 0.
pub fn scsi_glue_fn_022a74(src: u32, dst: u32, count: u32) -> u32 {
    memmove(src, dst, count);
    0
}

/// Copy bytes out to the user; the same routine as the copy in.
pub fn scsi_glue_fn_022a98(src: u32, dst: u32, count: u32) -> u32 {
    memmove(src, dst, count);
    0
}

/// Put `request` at the end of the list headed at `queue + Q_HEAD`.
pub fn scsi_glue_fn_022abc(queue: u32, request: u32) {
    let head = r32(queue + R_NEXT);
    if head == 0 {
        w32(queue + R_NEXT, request);
        w32(request + R_NEXT, 0);
        return;
    }
    let mut last = head;
    while r32(last + R_NEXT) != 0 {
        last = r32(last + R_NEXT);
    }
    w32(request + R_NEXT, 0);
    w32(last + R_NEXT, request);
}

/// Finish `request`: note an error in the shared word (8 when the request left no code) and mark it done.
pub fn scsi_glue_fn_022b00(request: u32) {
    if r32(request + R_FLAGS) & RF_ERROR != 0 {
        let code = r8(request + R_STATUS);
        *DISK_ERROR.get() = if code != 0 { code } else { 8 };
    }
    w32(request + R_FLAGS, r32(request + R_FLAGS) | RF_DONE);
}

pub fn scsi_glue_fn_022b3c(size: u32) -> u32 {
    malloc(size)
}

pub fn scsi_glue_fn_022b5c(block: u32) {
    free(block);
}
