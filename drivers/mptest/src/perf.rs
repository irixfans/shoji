//! `NtQuerySystemInformation(SystemProcessorPerformanceInformation)`: one record a processor, as the NT 4.0 kernel lays it out.

/// What one record holds that the report uses. Times are 100 ns.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Cpu {
    pub user: i64,
    pub interrupts: u32,
}

const USER: usize = 16;
const INTERRUPT_COUNT: usize = 40;
/// Records up to the NT 4.0 layout: five 64-bit times, a 32-bit interrupt count, padded to 8 bytes.
const MIN_RECORD: usize = 44;

fn le64(b: &[u8], at: usize) -> Option<i64> {
    Some(i64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The record of processor `cpu` from the `len` bytes the call returned for `cpus` processors. The stride is the returned length over
/// the processor count, so a kernel whose record is longer than NT 4.0's (a later service pack) still reads. None when the length does not
/// divide, or a record is too short to hold the count.
pub fn record(buf: &[u8], len: usize, cpus: usize, cpu: usize) -> Option<Cpu> {
    if cpus == 0 || cpu >= cpus || len % cpus != 0 || len / cpus < MIN_RECORD {
        return None;
    }
    let at = len / cpus * cpu;
    let buf = buf.get(..len)?;
    Some(Cpu { user: le64(buf, at + USER)?, interrupts: le32(buf, at + INTERRUPT_COUNT)? })
}
