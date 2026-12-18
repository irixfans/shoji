use crate::cmd::{may_restart, parse, Action, Value};

fn set(value: Value, yes: bool, stage: bool) -> Action<'static> {
    Action::Set { value, yes, stage }
}

#[test]
fn no_argument_shows_the_byte() {
    assert_eq!(parse(b"os_type"), Action::Show);
    assert_eq!(parse(b"D:\\os_type.exe  "), Action::Show);
}

#[test]
fn a_value_sets_it_and_asks_first() {
    assert_eq!(parse(b"os_type irix"), set(Value::Irix, false, false));
    assert_eq!(parse(b"os_type NT"), set(Value::Nt, false, false));
}

#[test]
fn the_flags_come_before_or_after_the_value_in_any_case() {
    assert_eq!(parse(b"os_type /y irix"), set(Value::Irix, true, false));
    assert_eq!(parse(b"os_type IRIX /Y /STAGE"), set(Value::Irix, true, true));
}

#[test]
fn a_quoted_program_name_with_spaces_is_not_an_argument() {
    assert_eq!(parse(b"\"C:\\Program Files\\os type.exe\" irix /y"), set(Value::Irix, true, false));
    assert_eq!(parse(b"\"C:\\a b\\os_type.exe\""), Action::Show);
}

#[test]
fn a_program_name_that_is_a_value_does_not_set_anything() {
    assert_eq!(parse(b"irix"), Action::Show);
}

#[test]
fn anything_else_is_usage() {
    for line in [&b"os_type linux"[..], b"os_type /y", b"os_type /stage", b"os_type nt irix", b"os_type irix /x"] {
        assert_eq!(parse(line), Action::Usage, "{}", String::from_utf8_lossy(line));
    }
}

#[test]
fn the_values_are_the_names_the_hal_accepts() {
    assert_eq!(Value::Nt.name(), b"nt");
    assert_eq!(Value::Irix.name(), b"irix");
}

fn wide(s: &str) -> Vec<u16> {
    s.bytes().map(u16::from).collect()
}

#[test]
fn a_granted_privilege_a_good_set_and_the_value_read_back_restart() {
    assert!(may_restart(0, 0, Some(&wide("irix")), Value::Irix));
    assert!(may_restart(0, 0, Some(&wide("nt")), Value::Nt));
}

#[test]
fn a_failed_set_does_not_restart() {
    assert!(!may_restart(0, 0xc000_000du32 as i32, Some(&wide("irix")), Value::Irix));
}

#[test]
fn a_read_back_that_differs_or_is_missing_does_not_restart() {
    assert!(!may_restart(0, 0, Some(&wide("nt")), Value::Irix));
    assert!(!may_restart(0, 0, Some(&wide("irix ")), Value::Irix));
    assert!(!may_restart(0, 0, Some(&[]), Value::Irix));
    assert!(!may_restart(0, 0, None, Value::Irix));
}

#[test]
fn a_refused_privilege_does_not_restart() {
    assert!(!may_restart(0xc000_0061u32 as i32, 0, Some(&wide("irix")), Value::Irix));
}

#[test]
fn var_shows_or_sets_a_variable_and_restarts_only_when_told() {
    let var = |name, value, restart| Action::Var { name, value, restart };
    assert_eq!(parse(b"os_type var COUNTDOWN"), var(b"COUNTDOWN", None, false));
    assert_eq!(parse(b"os_type var COUNTDOWN 7"), var(b"COUNTDOWN", Some(b"7"), false));
    assert_eq!(parse(b"os_type VAR COUNTDOWN 7 /y"), var(b"COUNTDOWN", Some(b"7"), true));
    assert_eq!(parse(b"os_type var /y COUNTDOWN 7"), var(b"COUNTDOWN", Some(b"7"), true));
}

#[test]
fn var_refuses_what_it_cannot_carry_and_never_touches_os_type() {
    for line in [&b"os_type var"[..], b"os_type var COUNTDOWN /y", b"os_type var A B C", b"os_type var os_type nt", b"os_type var NAMETHATISMUCHTOOLONG TOOLONG 1", b"os_type var A 0123456789abcdef", b"os_type var A 1 /x"] {
        assert_eq!(parse(line), Action::Usage, "{}", String::from_utf8_lossy(line));
    }
}
