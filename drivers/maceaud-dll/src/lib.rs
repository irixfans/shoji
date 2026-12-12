//! maceaud.dll: the user-mode half of maceaud.sys, which winmm loads in place of mmdrv.dll and the mixer DLL. Everything is in `audioglue` and `sgiaudio`.
#![no_std]

// The one line is DAC1, which feeds the headphone, speaker and side line-out jacks; IRIX names that output "Speaker/Line Out" (inferred jack map).
audioglue::dll!(b"maceaud", "Speaker", "Speaker/Line Out");
