//! maceaud.dll: the user-mode half of maceaud.sys, which winmm loads in place of mmdrv.dll and the mixer DLL. Everything is in `audioglue` and `sgiaudio`.
#![no_std]

use audioglue::sgiaudio::mixer::{Extras, Source, COMPONENT_SRC_LINE, COMPONENT_SRC_MICROPHONE};

// DAC1 feeds the headphone, speaker and side line-out jacks (IRIX names that output "Speaker/Line Out") and DAC2 the rear line out ("Line Out 2");
// the recording comes from the line input or the microphone. Inferred jack map, no board schematic held.
const EXTRAS: Extras = Extras {
    out2: Some(("Line Out 2", "Line Out 2")),
    sources: &[
        Source { short: "Line In", long: "Line In", component: COMPONENT_SRC_LINE },
        Source { short: "Microphone", long: "Microphone", component: COMPONENT_SRC_MICROPHONE },
    ],
};

audioglue::dll!(b"maceaud", "Speaker", "Speaker/Line Out", EXTRAS);
