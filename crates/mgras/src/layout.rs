//! Where the host-interface registers the FIFO writer and the state check use sit, by host: the XIO widget of an Octane or
//! Origin (HQ4) or the GIO64 slot of an Indigo2 (HQ3). gr4 `software/kernel/interrupts-and-hq3-group.md` pairs the two groups; most
//! HQ3 rows are inferred, and the registers it has no pairing for are not in this table.
use mgras_defs::hq3;
use mgras_defs::mgras::{
    HQ4_NORMAL_FIFO_OFFSET, HQ_FIFO_STATUS_OFFSET, HQ_GL_DMA_STATUS_OFFSET, HQ_GL_DMA_STATUS_WAIT_MASK, HQ_GL_STATUS_OFFSET, HQ_GL_STATUS_PIPE_IDLE,
};

use crate::fifo::FLOW_HIGH;

/// Where the board sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// A widget on the Octane's or an Origin's crosstalk: HQ4.
    Xio,
    /// A slot of the Indigo2's GIO64 bus: HQ3.
    Gio,
}

/// The HQ3 register unit is one 32-bit word counted from the microcode RAM at 0x40000 (`pc` at word 0x1800 is byte 0x46000).
const fn gio(reg: u64) -> u32 {
    0x4_0000 + 4 * reg as u32
}

/// The display-bus device windows (XMAP, VC3, board words) sit 0x10000 lower on the GIO board than on the XIO one: 0x61c00 and
/// 0x62038 in the IP28 kernel's stores against 0x71c00 and 0x72038 on the Octane (gr4 `MGRAS.h`, inferred).
const GIO_DCB_SHIFT: u32 = 0x1_0000;

/// The XIO board's command window, where the IRIX kernel stores its GL command words (gr4 `gl-commands.md`, "Port and status offsets"; a
/// software expectation). Whether it is the FIFO the packets reach at `0x20400` is open (gr4 `two-re.md`, open questions).
pub const GL_COMMAND_WINDOW: u32 = 0x12_0400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The 64-bit command port the packets go to.
    pub fifo_port: u32,
    /// Where 32-bit GL command words go: the kernel's command window on an XIO board, the user FIFO the kernel also uses on a GIO one.
    pub gl_port: u32,
    /// The word whose low bits are the command FIFO's level.
    pub fifo_status: u32,
    pub fifo_level_mask: u32,
    /// Packets are sent while the level is below this.
    pub fifo_high: u32,
    /// Level units one packet takes: two where it goes as two 32-bit stores.
    pub packet_words: u32,
    /// The host status word and its pipeline-idle bit.
    pub status: u32,
    pub status_idle: u32,
    /// The word whose `dma_wait_mask` bits clear when the DMA engines are done.
    pub dma_status: u32,
    pub dma_wait_mask: u32,
    dcb_shift: u32,
}

impl Host {
    pub const fn layout(self) -> Layout {
        match self {
            // thresholds: the public driver's (software expectation); the rest as `mgras-defs` rates them
            Host::Xio => Layout {
                fifo_port: HQ4_NORMAL_FIFO_OFFSET,
                gl_port: GL_COMMAND_WINDOW,
                fifo_status: HQ_FIFO_STATUS_OFFSET,
                fifo_level_mask: 0xff,
                fifo_high: FLOW_HIGH,
                packet_words: 1,
                status: HQ_GL_STATUS_OFFSET,
                status_idle: HQ_GL_STATUS_PIPE_IDLE,
                dma_status: HQ_GL_DMA_STATUS_OFFSET,
                dma_wait_mask: HQ_GL_DMA_STATUS_WAIT_MASK,
                dcb_shift: 0,
            },
            // level mask 0x7f: the IP28 kernel's polls of the FIFO word. The limit is the mark the PROM programs (30) less the two
            // the kernel leaves free before each store
            Host::Gio => Layout {
                fifo_port: gio(hq3::cfifo_user::OFFSET),
                gl_port: gio(hq3::cfifo_user::OFFSET),
                fifo_status: gio(hq3::fifo_status::OFFSET),
                fifo_level_mask: 0x7f,
                fifo_high: 28,
                packet_words: 2,
                status: gio(hq3::status::OFFSET),
                status_idle: HQ_GL_STATUS_PIPE_IDLE,
                dma_status: gio(hq3::dma_busy::OFFSET),
                dma_wait_mask: HQ_GL_DMA_STATUS_WAIT_MASK,
                dcb_shift: GIO_DCB_SHIFT,
            },
        }
    }

    /// The code the display node carries for the host.
    pub const fn code(self) -> u32 {
        match self {
            Host::Xio => 0,
            Host::Gio => 1,
        }
    }

    pub const fn from_code(c: u32) -> Option<Host> {
        match c {
            0 => Some(Host::Xio),
            1 => Some(Host::Gio),
            _ => None,
        }
    }
}

impl Layout {
    /// A display-bus device register, given its offset on an XIO board.
    pub const fn dcb(&self, xio_offset: u32) -> u32 {
        xio_offset - self.dcb_shift
    }
}
