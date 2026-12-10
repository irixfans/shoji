//! OpenHCI 1.0a operational registers (section 7), as offsets from the controller's memory BAR.
#![allow(dead_code)] // a register map lists what the part has, not only what the driver uses

pub const REVISION: u32 = 0x00;
pub const CONTROL: u32 = 0x04;
pub const COMMAND_STATUS: u32 = 0x08;
pub const INTERRUPT_STATUS: u32 = 0x0c;
pub const INTERRUPT_ENABLE: u32 = 0x10;
pub const INTERRUPT_DISABLE: u32 = 0x14;
pub const HCCA: u32 = 0x18;
pub const CONTROL_HEAD_ED: u32 = 0x20;
pub const CONTROL_CURRENT_ED: u32 = 0x24;
pub const BULK_HEAD_ED: u32 = 0x28;
pub const BULK_CURRENT_ED: u32 = 0x2c;
pub const FM_INTERVAL: u32 = 0x34;
pub const FM_NUMBER: u32 = 0x3c;
pub const PERIODIC_START: u32 = 0x40;
pub const LS_THRESHOLD: u32 = 0x44;
pub const RH_DESCRIPTOR_A: u32 = 0x48;
pub const RH_DESCRIPTOR_B: u32 = 0x4c;
pub const RH_STATUS: u32 = 0x50;
pub const RH_PORT_STATUS: u32 = 0x54;

// HcControl
pub const CTRL_CBSR_4_1: u32 = 3;
pub const CTRL_PLE: u32 = 1 << 2;
pub const CTRL_CLE: u32 = 1 << 4;
pub const CTRL_IR: u32 = 1 << 8;
pub const CTRL_HCFS_MASK: u32 = 3 << 6;
pub const CTRL_HCFS_OPERATIONAL: u32 = 2 << 6;

// HcCommandStatus
pub const CMD_HCR: u32 = 1 << 0;
pub const CMD_CLF: u32 = 1 << 1;
pub const CMD_OCR: u32 = 1 << 3;

// HcInterruptStatus and HcInterruptEnable/Disable
pub const INT_WDH: u32 = 1 << 1;
pub const INT_SF: u32 = 1 << 2;
pub const INT_RHSC: u32 = 1 << 6;
/// HcInterruptEnable and HcInterruptDisable only: MasterInterruptEnable.
pub const INT_MIE: u32 = 1 << 31;
pub const INT_ALL: u32 = 0xc000_007f;

// HcRhDescriptorA: NumberDownstreamPorts, PowerSwitchingMode (per port when set), NoPowerSwitching and
// OverCurrentProtectionMode (per port when set). IRIX writes PSM and OCPM and nothing else.
pub const RHA_NDP: u32 = 0xff;
pub const RHA_PSM: u32 = 1 << 8;
pub const RHA_NPS: u32 = 1 << 9;
pub const RHA_OCPM: u32 = 1 << 11;
/// HcRhDescriptorB: every port power controlled on its own, none marked non-removable.
pub const RHB_PER_PORT: u32 = 0xffff_0000;

// HcRhStatus: ClearGlobalPower and SetGlobalPower
pub const RHS_LPS: u32 = 1 << 0;
pub const RHS_LPSC: u32 = 1 << 16;

// HcRhPortStatus, read and write meanings
pub const PORT_CCS: u32 = 1 << 0;
pub const PORT_PES: u32 = 1 << 1;
pub const PORT_PRS: u32 = 1 << 4;
pub const PORT_PPS: u32 = 1 << 8;
pub const PORT_LSDA: u32 = 1 << 9;
pub const PORT_CSC: u32 = 1 << 16;
pub const PORT_PESC: u32 = 1 << 17;
pub const PORT_PRSC: u32 = 1 << 20;
/// Write: ClearPortEnable, SetPortEnable, SetPortReset, SetPortPower and ClearPortPower
/// share the bit positions of the status bits they act on, and the change bits clear on a 1.
pub const PORT_CLEAR_POWER: u32 = PORT_LSDA;
pub const PORT_CHANGES: u32 = 0x1f_0000;

pub const FRAME_INTERVAL: u32 = 0x2edf;
pub const FRAME_INTERVAL_TOGGLE: u32 = 1 << 31;
/// HcLSThreshold's value in the specification's reset column.
pub const LS_THRESHOLD_DEFAULT: u32 = 0x628;
