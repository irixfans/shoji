//! The serial recovery loader, which the first stage falls back to.

use crate::hw::Hw;

/// One pass of the recovery loader.
pub fn recover<H: Hw>(_h: &mut H) {}
