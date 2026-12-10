//! The command line: no argument shows `os_type`; `nt` or `irix` sets it (`/y` skips the question, `/stage` also sets `OSMODE`).

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Nt,
    Irix,
}

impl Value {
    pub fn name(self) -> &'static [u8] {
        match self {
            Value::Nt => b"nt",
            Value::Irix => b"irix",
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Action {
    Show,
    Set { value: Value, yes: bool, stage: bool },
    Usage,
}

/// Whether to restart after `os_type` was set: only with the privilege, a successful set and `want` read back, else the value stays as written.
pub fn may_restart(privilege: i32, set_status: i32, read_back: Option<&[u16]>, want: Value) -> bool {
    privilege >= 0 && set_status >= 0 && read_back.is_some_and(|v| v.iter().copied().eq(want.name().iter().map(|&c| u16::from(c))))
}

/// The arguments after the program's own name, which may be quoted.
fn arguments(line: &[u8]) -> &[u8] {
    match line.first() {
        Some(b'"') => line.get(1..).and_then(|l| l.iter().position(|&c| c == b'"').map(|i| &l[i + 1..])).unwrap_or(&[]),
        _ => line.iter().position(|&c| c == b' ' || c == b'\t').map_or(&[], |i| &line[i..]),
    }
}

pub fn parse(line: &[u8]) -> Action {
    let (mut value, mut yes, mut stage, mut any) = (None, false, false, false);
    for word in arguments(line).split(|&c| c == b' ' || c == b'\t' || c == 0).filter(|w| !w.is_empty()) {
        any = true;
        if word.eq_ignore_ascii_case(b"/y") {
            yes = true;
        } else if word.eq_ignore_ascii_case(b"/stage") {
            stage = true;
        } else if word.eq_ignore_ascii_case(b"nt") && value.is_none() {
            value = Some(Value::Nt);
        } else if word.eq_ignore_ascii_case(b"irix") && value.is_none() {
            value = Some(Value::Irix);
        } else {
            return Action::Usage;
        }
    }
    match (value, any) {
        (Some(value), _) => Action::Set { value, yes, stage },
        (None, false) => Action::Show,
        (None, true) => Action::Usage,
    }
}
