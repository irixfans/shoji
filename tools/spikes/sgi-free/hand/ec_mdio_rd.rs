// MACE Fast-Ethernet PHY bus: 64-bit registers at 0x60, 0x68 and 0x70 of the block; the PROM uses the low word (+4).
const PHY_DATA: u32 = 0x64; // bit 16 busy, bits 15:0 data
const PHY_ADDRESS: u32 = 0x6c; // device 9:5, register 4:0
const PHY_READ_INITIATE: u32 = 0x74; // any write starts a read
const PHY_DATA_BUSY: u32 = 1 << 16;
const EC_PHY_DEVICE: u32 = 0x8105_51e0; // byte: PHY device address found at probe time
const USECWAIT: u32 = 0x8100_6fd0;

/// Read PHY register `reg` over the MAC's serial bus; returns the data word once the bus is no longer busy.
pub unsafe fn ec_mdio_rd(g: &mut Regs, mac: u32, reg: u32) -> u32 {
    let device = ld8(EC_PHY_DEVICE) as i8 as u32;
    st32(mac + PHY_ADDRESS, device << 5 | reg & 0x1f);
    st32(mac + PHY_READ_INITIATE, reg);
    callg(g, USECWAIT, &[25]);
    let mut data = ld32(mac + PHY_DATA);
    while data & PHY_DATA_BUSY != 0 {
        callg(g, USECWAIT, &[25]);
        data = ld32(mac + PHY_DATA);
    }
    data
}

pub unsafe fn h_81007518(g: &mut Regs) {
    let v = ec_mdio_rd(g, g.r[4] as u32, g.r[5] as u32);
    g.r[2] = sx32(v);
}
