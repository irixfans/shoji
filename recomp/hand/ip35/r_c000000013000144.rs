/// The monitor's temporary stack in node memory, for before its mapping exists.
///
/// # Safety
/// Reads the Bedrock; it is called before any stack is set up and must stay a leaf that uses none.
#[no_mangle]
pub unsafe extern "C" fn recomp_monitor_stack() -> u64 {
    let id = core::ptr::read_volatile(0x9200_0000_0160_0000u64 as usize as *const u64);
    0xa800_0000_0311_f060 + ((u64::from_be(id) & 0xff_0000_0000) << 1)
}
