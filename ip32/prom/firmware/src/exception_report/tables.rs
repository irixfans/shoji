//! The field tables `%r` and `%R` print registers by: a mask, a shift, a name, a value format and named
//! values per field, ended by a zero mask. The printf reads them as memory, so the layout is C's.

use core::ptr::null;

#[repr(C)]
pub struct Named {
    pub value: u32,
    pub name: *const u8,
}

#[repr(C)]
pub struct Field {
    pub mask: u32,
    pub shift: i32,
    pub name: *const u8,
    pub sub: *const u8,
    pub values: *const Named,
}

// The tables are read-only and hold pointers to other statics, which is what makes them not Sync.
unsafe impl Sync for Named {}
unsafe impl Sync for Field {}

const fn bit(mask: u32, name: &'static [u8]) -> Field {
    Field { mask, shift: 0, name: name.as_ptr(), sub: null(), values: null() }
}

const END: Field = Field { mask: 0, shift: 0, name: null(), sub: null(), values: null() };

const NO_VALUES: Named = Named { value: 0, name: null() };

/// The exception codes `%r` names (the table of the exception-code word).
pub static EXC_NAMES_VALUES: [Named; 7] = [
    Named { value: 1, name: b"Normal\0".as_ptr() },
    Named { value: 2, name: b"UTLB Miss\0".as_ptr() },
    Named { value: 3, name: b"Breakpoint\0".as_ptr() },
    Named { value: 4, name: b"XUT\0".as_ptr() },
    Named { value: 5, name: b"ECC\0".as_ptr() },
    Named { value: 6, name: b"NMI\0".as_ptr() },
    NO_VALUES,
];

pub static EXC_NAMES: [Field; 2] = [
    Field { mask: u32::MAX, shift: 0, name: b"vector\0".as_ptr(), sub: null(), values: EXC_NAMES_VALUES.as_ptr() },
    END,
];

static IPL_VALUES: [Named; 10] = [
    Named { value: 0x0000, name: b"8\0".as_ptr() },
    Named { value: 0x8000, name: b"7\0".as_ptr() },
    Named { value: 0x0400, name: b"6\0".as_ptr() },
    Named { value: 0x8400, name: b"5\0".as_ptr() },
    Named { value: 0x8400, name: b"4\0".as_ptr() },
    Named { value: 0x8400, name: b"3\0".as_ptr() },
    Named { value: 0x8400, name: b"2\0".as_ptr() },
    Named { value: 0x8600, name: b"1\0".as_ptr() },
    Named { value: 0x8700, name: b"0\0".as_ptr() },
    NO_VALUES,
];

static MODE_VALUES: [Named; 4] = [
    Named { value: 0x10, name: b"USER\0".as_ptr() },
    Named { value: 0x08, name: b"SPRVSR\0".as_ptr() },
    Named { value: 0x00, name: b"KERNEL\0".as_ptr() },
    NO_VALUES,
];

/// Status register fields. DM has mask 0, which ends the table there: ERL, EXL and IE are never named.
pub static STATUS_FIELDS: [Field; 31] = [
    bit(1 << 31, b"CU3\0"),
    bit(1 << 30, b"CU2\0"),
    bit(1 << 29, b"CU1\0"),
    bit(1 << 28, b"CU0\0"),
    bit(1 << 27, b"RP\0"),
    bit(1 << 26, b"FR\0"),
    bit(1 << 25, b"RE\0"),
    bit(1 << 22, b"BEV\0"),
    bit(1 << 21, b"TS\0"),
    bit(1 << 20, b"SR\0"),
    bit(1 << 18, b"CH\0"),
    bit(1 << 17, b"CE\0"),
    bit(1 << 16, b"DE\0"),
    bit(1 << 15, b"IM8\0"),
    bit(1 << 14, b"IM7\0"),
    bit(1 << 13, b"IM6\0"),
    bit(1 << 12, b"IM5\0"),
    bit(1 << 11, b"IM4\0"),
    bit(1 << 10, b"IM3\0"),
    bit(1 << 9, b"IM2\0"),
    bit(1 << 8, b"IM1\0"),
    Field { mask: 0xff00, shift: 0, name: b"IPL\0".as_ptr(), sub: null(), values: IPL_VALUES.as_ptr() },
    bit(1 << 7, b"KX\0"),
    bit(1 << 6, b"SX\0"),
    bit(1 << 5, b"UX\0"),
    Field { mask: 0x18, shift: 0, name: b"MODE\0".as_ptr(), sub: null(), values: MODE_VALUES.as_ptr() },
    bit(0, b"DM\0"),
    bit(1 << 2, b"ERL\0"),
    bit(1 << 1, b"EXL\0"),
    bit(1 << 0, b"IE\0"),
    END,
];

static EXC_VALUES: [Named; 19] = [
    Named { value: 0x00, name: b"INT\0".as_ptr() },
    Named { value: 0x04, name: b"MOD\0".as_ptr() },
    Named { value: 0x08, name: b"RMISS\0".as_ptr() },
    Named { value: 0x0c, name: b"WMISS\0".as_ptr() },
    Named { value: 0x10, name: b"RADE\0".as_ptr() },
    Named { value: 0x14, name: b"WADE\0".as_ptr() },
    Named { value: 0x18, name: b"IBE\0".as_ptr() },
    Named { value: 0x1c, name: b"DBE\0".as_ptr() },
    Named { value: 0x20, name: b"SYSCALL\0".as_ptr() },
    Named { value: 0x24, name: b"BREAK\0".as_ptr() },
    Named { value: 0x28, name: b"II\0".as_ptr() },
    Named { value: 0x2c, name: b"CPU\0".as_ptr() },
    Named { value: 0x30, name: b"OV\0".as_ptr() },
    Named { value: 0x34, name: b"TRAP\0".as_ptr() },
    Named { value: 0x38, name: b"VCEI\0".as_ptr() },
    Named { value: 0x3c, name: b"FPE\0".as_ptr() },
    Named { value: 0x5c, name: b"WATCH\0".as_ptr() },
    Named { value: 0x7c, name: b"VCED\0".as_ptr() },
    NO_VALUES,
];

/// Cause register fields.
pub static CAUSE_FIELDS: [Field; 12] = [
    bit(1 << 31, b"BD\0"),
    Field { mask: 3 << 28, shift: -28, name: b"CE\0".as_ptr(), sub: b"%d\0".as_ptr(), values: null() },
    bit(1 << 15, b"IP8\0"),
    bit(1 << 14, b"IP7\0"),
    bit(1 << 13, b"IP6\0"),
    bit(1 << 12, b"IP5\0"),
    bit(1 << 11, b"IP4\0"),
    bit(1 << 10, b"IP3\0"),
    bit(1 << 9, b"SW2\0"),
    bit(1 << 8, b"SW1\0"),
    Field { mask: 0x7c, shift: 0, name: b"EXC\0".as_ptr(), sub: null(), values: EXC_VALUES.as_ptr() },
    END,
];

/// Cache error register fields.
pub static CACHE_FIELDS: [Field; 11] = [
    bit(1 << 31, b"ER\0"),
    bit(1 << 30, b"EC\0"),
    bit(1 << 29, b"ED\0"),
    bit(1 << 28, b"ET\0"),
    bit(1 << 27, b"ES\0"),
    bit(1 << 26, b"EE\0"),
    bit(1 << 25, b"EB\0"),
    bit(1 << 24, b"EI\0"),
    Field { mask: 0x3ffff8, shift: 0, name: b"SIDX\0".as_ptr(), sub: b"0x%x\0".as_ptr(), values: null() },
    Field { mask: 0x7, shift: 12, name: b"PIDX\0".as_ptr(), sub: b"0x%x\0".as_ptr(), values: null() },
    END,
];
