//! The command line: no argument shows `os_type`; `nt` or `irix` sets it (`/y` skips the question, `/stage` also sets `OSMODE`).
//! `var NAME` shows a firmware variable, `var NAME VALUE` sets it, and `/y` then restarts.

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
pub enum Action<'a> {
    Show,
    Set { value: Value, yes: bool, stage: bool },
    /// A variable other than `os_type`: its value is shown when `value` is `None`; `restart` follows a set.
    Var { name: &'a [u8], value: Option<&'a [u8]>, restart: bool },
    Usage,
}

/// The longest name or value the tool's buffers take.
const MAX_VAR: usize = 15;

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

fn var<'a>(mut words: impl Iterator<Item = &'a [u8]>) -> Action<'a> {
    let (mut name, mut value, mut restart) = (None, None, false);
    for w in &mut words {
        if w.eq_ignore_ascii_case(b"/y") && !restart {
            restart = true;
        } else if name.is_none() && w.first() != Some(&b'/') {
            name = Some(w);
        } else if name.is_some() && value.is_none() && w.first() != Some(&b'/') {
            value = Some(w);
        } else {
            return Action::Usage;
        }
    }
    match name {
        Some(n) if n.len() <= MAX_VAR && value.is_none_or(|v| v.len() <= MAX_VAR) && !n.eq_ignore_ascii_case(b"os_type") && (value.is_some() || !restart) => {
            Action::Var { name: n, value, restart }
        }
        _ => Action::Usage,
    }
}

pub fn parse(line: &[u8]) -> Action<'_> {
    let mut words = arguments(line).split(|&c| c == b' ' || c == b'\t' || c == 0).filter(|w| !w.is_empty()).peekable();
    if words.next_if(|w| w.eq_ignore_ascii_case(b"var")).is_some() {
        return var(words);
    }
    let (mut value, mut yes, mut stage, mut any) = (None, false, false, false);
    for word in words {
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
