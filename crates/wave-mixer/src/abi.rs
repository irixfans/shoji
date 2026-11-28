//! `mmsystem.h`'s UNICODE mixer structures, field for field: the layouts `mxdMessage` fills in and a program passes to the mixer functions.
//! The two that end in a pointer are packed to 4 bytes so the pointer sits at byte 20 on the 64-bit host too.

#[repr(C)]
pub struct CapsW {
    pub mid: u16,
    pub pid: u16,
    pub version: u32,
    pub name: [u16; 32],
    pub support: u32,
    pub dests: u32,
}

#[repr(C)]
pub struct Target {
    pub ty: u32,
    pub device: u32,
    pub mid: u16,
    pub pid: u16,
    pub version: u32,
    pub name: [u16; 32],
}

#[repr(C)]
pub struct LineW {
    pub size: u32,
    pub dest: u32,
    pub source: u32,
    pub id: u32,
    pub flags: u32,
    pub user: u32,
    pub component: u32,
    pub channels: u32,
    pub connections: u32,
    pub controls: u32,
    pub short: [u16; 16],
    pub long: [u16; 64],
    pub target: Target,
}

#[repr(C)]
pub struct ControlW {
    pub size: u32,
    pub id: u32,
    pub ty: u32,
    pub flags: u32,
    pub multiple: u32,
    pub short: [u16; 16],
    pub long: [u16; 64],
    pub bounds: [u32; 6],
    pub metrics: [u32; 6],
}

/// the pointer sits at byte 20 on the 32-bit target; packing keeps it there on the 64-bit host
#[repr(C, packed(4))]
pub struct LineControls {
    pub size: u32,
    pub line: u32,
    pub id_or_type: u32,
    pub count: u32,
    pub each: u32,
    pub controls: *mut ControlW,
}

#[repr(C, packed(4))]
pub struct Details {
    pub size: u32,
    pub id: u32,
    pub channels: u32,
    pub items: u32,
    pub each: u32,
    pub values: *mut u32,
}

