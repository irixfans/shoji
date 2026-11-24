//! Addresses and values the halt and restart handlers use.

/// The first stage's entry in flash; called with the start reason in the first argument.
pub const FIRST_STAGE_ENTRY: u32 = 0xbfc0_0000;
/// The start reason that asks the first stage to start the firmware again.
pub const REASON_RESTART: u32 = 7;
/// The first argument the power-off routine receives when the dispatch reaches it after the audio
/// set-up ran with no codec present (stock run, dispatch reason 4).
pub const AV_INIT_LEFTOVER: u32 = 0x8105_0000;
