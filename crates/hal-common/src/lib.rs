//! What every shoji HAL shares. A board supplies its Cause line to IRQL map; the tables
//! the kernel indexes, the export list and the Count/Compare arithmetic come from here.
#![no_std]

#[cfg(test)]
extern crate std;

pub mod clock;
pub mod dma;
pub mod image;
pub mod private;
pub mod resources;
pub mod restart;
#[cfg(target_os = "none")]
pub mod target;

/// HAL export names, in the order the NT 4.0 MIPS HALs list them (ordinals 1 to 69).
pub const EXPORT_NAMES: [&str; 69] = [
    "HalAcquireDisplayOwnership", "HalAdjustResourceList", "HalAllProcessorsStarted",
    "HalAllocateAdapterChannel", "HalAllocateCommonBuffer", "HalAllocateCrashDumpRegisters",
    "HalAssignSlotResources", "HalCalibratePerformanceCounter", "HalCallBios", "HalChangeColorPage",
    "HalDisableSystemInterrupt", "HalDisplayString", "HalEnableSystemInterrupt",
    "HalFlushCommonBuffer", "HalFlushDcachePage", "HalFlushIoBuffers", "HalFreeCommonBuffer",
    "HalGetAdapter", "HalGetBusData", "HalGetBusDataByOffset", "HalGetDmaAlignmentRequirement",
    "HalGetEnvironmentVariable", "HalGetInterruptVector", "HalInitSystem", "HalInitializeProcessor",
    "HalMakeBeep", "HalProcessorIdle", "HalPurgeDcachePage", "HalPurgeIcachePage",
    "HalQueryDisplayParameters", "HalQueryRealTimeClock", "HalReadDmaCounter",
    "HalReportResourceUsage", "HalRequestIpi", "HalReturnToFirmware", "HalSetBusData",
    "HalSetBusDataByOffset", "HalSetDisplayParameters", "HalSetEnvironmentVariable",
    "HalSetProfileInterval", "HalSetRealTimeClock", "HalSetTimeIncrement", "HalStartNextProcessor",
    "HalStartProfileInterrupt", "HalStopProfileInterrupt", "HalSweepDcache", "HalSweepDcacheRange",
    "HalSweepIcache", "HalSweepIcacheRange", "HalTranslateBusAddress", "HalZeroPage",
    "IoAssignDriveLetters", "IoFlushAdapterBuffers", "IoFreeAdapterChannel", "IoFreeMapRegisters",
    "IoMapTransfer", "IoReadPartitionTable", "IoSetPartitionInformation", "IoWritePartitionTable",
    "KdComPortInUse", "KdPortGetByte", "KdPortInitialize", "KdPortPollByte", "KdPortPutByte",
    "KdPortRestore", "KdPortSave", "KeFlushWriteBuffer", "KeQueryPerformanceCounter",
    "KeStallExecutionProcessor",
];

/// The export definition file, for the import library the linker needs.
pub const HAL_DEF: &str = include_str!("../hal.def");

/// `PCR.IrqlMask`: the kernel indexes with Cause bits 15:12 (index 0..15), or with bits
/// 11:8 plus 16 when none of those is set. The highest pending line wins. `line_irql` is the
/// IRQL of Cause line IP0..IP7 and must not decrease with the line number.
pub fn irql_mask(line_irql: &[u8; 8]) -> [u8; 32] {
    let mut t = [0u8; 32];
    for n in 1..16usize {
        let top = (31 - (n as u32).leading_zeros()) as usize;
        t[n] = line_irql[4 + top];
        t[16 + n] = line_irql[top];
    }
    t
}

/// `PCR.IrqlTable`: the Status interrupt mask in force at each IRQL. A line stays enabled
/// only while its IRQL is above the current one.
pub fn irql_table(line_irql: &[u8; 8]) -> [u8; 9] {
    let mut t = [0u8; 9];
    for (irql, m) in t.iter_mut().enumerate() {
        for (line, &l) in line_irql.iter().enumerate() {
            if l as usize > irql {
                *m |= 1 << line;
            }
        }
    }
    t
}

/// The UTF-16 units of `name` in `out`, for the UNICODE_STRING that `IoReportHalResourceUsage` takes.
pub fn utf16_name(name: &str, out: &mut [u16]) -> usize {
    let mut n = 0;
    for (slot, unit) in out.iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_name_copies_every_unit_of_the_name() {
        let mut out = [0u16; 32];
        let n = utf16_name("OrigiNT HAL (IP27)", &mut out);
        assert_eq!(std::string::String::from_utf16(&out[..n]).unwrap(), "OrigiNT HAL (IP27)");
    }

    #[test]
    fn export_names_are_the_def_file_in_ordinal_order() {
        let def: std::vec::Vec<&str> = HAL_DEF.lines().skip(2).map(str::trim).collect();
        assert_eq!(def.len(), 69);
        assert_eq!(def, EXPORT_NAMES);
        assert!(EXPORT_NAMES.windows(2).all(|w| w[0] < w[1]), "ordinals follow alphabetical order, as on the media");
    }

    #[test]
    fn tables_follow_the_line_map() {
        let lines = [1, 2, 3, 4, 5, 5, 6, 7];
        assert_eq!(irql_table(&lines), [0xff, 0xfe, 0xfc, 0xf8, 0xf0, 0xc0, 0x80, 0x00, 0x00]);
        let m = irql_mask(&lines);
        assert_eq!((m[0b1000], m[0b0110], m[16 + 0b0101], m[0], m[16]), (7, 6, 3, 0, 0));
    }
}
