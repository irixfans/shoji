//! Host-test stand-ins for the routines the install device search calls. Each logs the way the recorder's stand-ins
//! do, so a run on the stock routines and a run on the Rust compare line by line.

use crate::boot_device_select_regs::SIM_PATH_BUF;
use crate::config_tree_core::ext::{get_cstr, put_cstr, with};
use std::cell::RefCell;

/// One answer of the prompt: the line read, the word the splitter hands back (none: it writes nothing) and its count.
pub struct Prompt {
    pub line: Vec<u8>,
    pub word: Option<Vec<u8>>,
    pub words: u32,
}

/// What a test scripts the firmware to answer.
#[derive(Default)]
pub struct Script {
    pub paths: Vec<(u32, Vec<u8>)>,
    pub prompts: Vec<Prompt>,
    next: usize,
}

thread_local!(static SCRIPT: RefCell<Script> = RefCell::new(Script::default()));

pub fn script<R>(f: impl FnOnce(&mut Script) -> R) -> R {
    SCRIPT.with(|s| f(&mut s.borrow_mut()))
}

fn log(s: String) {
    with(|w| w.log.push(s));
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hinv_path(node: u32) -> u32 {
    let text = script(|s| s.paths.iter().find(|(n, _)| *n == node).map(|(_, t)| t.clone()));
    put_cstr(Some(SIM_PATH_BUF), &text.unwrap_or_else(|| panic!("no path scripted for {node:#x}")));
    log(format!("path {node:#x} -> {SIM_PATH_BUF:#x}"));
    SIM_PATH_BUF
}

pub fn getenv(name: &'static [u8]) -> u32 {
    let at = crate::config_tree_core::ext::getenv(name);
    log(format!("getenv {} -> {at:#x}", hex(&name[..name.len() - 1])));
    at
}

pub fn read_line(buffer: u32) {
    let line = script(|s| s.prompts.get(s.next).map(|p| p.line.clone())).expect("prompt script exhausted");
    put_cstr(Some(buffer), &line);
    log("readline".into());
}

pub fn split_words(line: u32, word: u32) -> u32 {
    let (text, words) = (get_cstr(line), script(|s| s.prompts[s.next].words));
    if let Some(w) = script(|s| s.prompts[s.next].word.clone()) {
        put_cstr(Some(word), &w);
    }
    script(|s| s.next += 1);
    log(format!("split {} -> {words}", hex(&text)));
    words
}
