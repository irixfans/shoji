//! ice1724.dll: the user-mode half of ice1724.sys, which winmm loads in place of mmdrv.dll and the mixer DLL. Everything is in `audioglue` and `sgiaudio`.
#![no_std]

audioglue::dll!(b"ice1724");
