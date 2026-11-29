//! rad1.dll: the user-mode half of rad1.sys, which winmm loads in place of mmdrv.dll and the mixer DLL. Everything is in `audioglue` and `sgiaudio`.
#![no_std]

audioglue::dll!(b"rad1");
