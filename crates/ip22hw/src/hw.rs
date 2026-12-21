//! The raw operations the HAL needs from the CPU: CACHE, coprocessor 0 and the TLB.

/// What the HAL asks of the board-level secondary cache on R4600, R4700 and R5000 modules, which
/// is not controlled by CACHE operations (software expectation: Linux `sc-ip22.c`). The HAL wipes
/// and disables it and never enables it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardCache {
    /// Writes every line from `first` to `last` (cache indexes, 32-byte steps), emptying it.
    Wipe { first: u32, last: u32 },
    Disable,
}

/// What the HAL asks of the CPU and the board besides device registers, which are [`mmio::Io`]
/// (coprocessor 0 and CACHE are [`mips_cpu`]'s): the hardware backend reaches them through KSEG1 with 8- and 32-bit accesses only (no 64-bit
/// access and no byte swap: word registers keep their value and 8-bit registers are byte accesses
/// at word offset +0, design section 3).
pub trait Hw: mmio::Io + mips_cpu::Cp0 + mips_cpu::Cache + mips_cpu::RamStore32 {
    fn board_cache(&mut self, op: BoardCache);

    fn config(&mut self) -> u32;
    /// A plain cached 32-bit load from RAM through KSEG0 or KSEG1, not a device register.
    fn ram_load32(&mut self, addr: u32) -> u32;
    /// Writes one TLB entry (4 KiB pages, PageMask 0).
    fn tlb_write_indexed(&mut self, index: u32, hi: u32, lo0: u32, lo1: u32);
}
