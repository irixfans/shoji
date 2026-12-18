//! The console mode switch: puts a console that is the display into a mode and arms its window's
//! button to return to a given address. The calls it makes sit behind `ModeConsole`.

use crate::rt::Global;

/// The registers the console window's button returns through, saved by the switch.
pub static MODE_JUMP: Global<[u32; 13]> = Global::new([0; 13]);
/// Where `text_prompts_resume` carries on after that return.
pub static RESUME_TARGET: Global<u32> = Global::new(0);

/// The button captions by mode (0 Done, 1 Continue, 2 Return); a mode past them has none.
const CAPTIONS: [Option<&[u8]>; 4] = [Some(b"Done\0"), Some(b"Continue\0"), Some(b"Return\0"), None];
const QUIET_ESCAPE: &[u8] = b"\x1b[40h";
const LOUD_ESCAPE: &[u8] = b"\x1b[39h";

pub trait ModeConsole {
    /// Whether console output is the display.
    fn is_terminal(&mut self) -> bool;
    /// Saves the registers in `MODE_JUMP` and makes the stub that jumps to `RESUME_TARGET` its return address.
    fn save_context(&mut self);
    /// Gives the console window's button its caption (a NUL-ended text), or none.
    fn set_caption(&mut self, text: Option<&[u8]>);
    /// Tells the display driver to leave the window through `MODE_JUMP`.
    fn set_jump_buffer(&mut self);
    fn write(&mut self, text: &[u8]);
}

/// Does nothing on a console that is not the display. `quiet` picks which of two escape sequences goes out last.
#[inline(always)]
pub fn switch(c: &mut impl ModeConsole, resume: u32, mode: u32, quiet: u32) {
    if !c.is_terminal() {
        return;
    }
    c.save_context();
    *RESUME_TARGET.get() = resume;
    c.set_caption(CAPTIONS.get(mode as usize).copied().flatten());
    c.set_jump_buffer();
    c.write(if quiet != 0 { QUIET_ESCAPE } else { LOUD_ESCAPE });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What SGI's switch does for each console and mode, recorded under Unicorn (tests/record/console_mode_switch.py).
    const STOCK: &str = include_str!("../tests/console_mode_switch_stock.txt");
    const RESUME: u32 = 0x8100_0578;

    struct Logged {
        terminal: bool,
        log: Vec<String>,
    }

    impl ModeConsole for Logged {
        fn is_terminal(&mut self) -> bool {
            self.log.push("query_terminal".into());
            self.terminal
        }
        fn save_context(&mut self) {
            self.log.push("save_context".into());
        }
        fn set_caption(&mut self, text: Option<&[u8]>) {
            let shown = text.map_or("none".to_string(), |t| String::from_utf8_lossy(&t[..t.len() - 1]).into_owned());
            self.log.push(format!("set_caption {shown}"));
        }
        fn set_jump_buffer(&mut self) {
            self.log.push("set_jump_buffer".into());
        }
        fn write(&mut self, text: &[u8]) {
            self.log.push(format!("write {}", text.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        }
    }

    fn run(terminal: bool, mode: u32, quiet: u32) -> String {
        let mut c = Logged { terminal, log: Vec::new() };
        *RESUME_TARGET.get() = 0;
        switch(&mut c, RESUME, mode, quiet);
        if terminal {
            c.log.push(format!("resume_target {:08x}", *RESUME_TARGET.get()));
        }
        c.log.join("\n") + "\n"
    }

    #[test]
    fn the_mode_switch_matches_the_stock_routine() {
        let mut blocks = 0;
        for block in STOCK.split("== ").skip(1) {
            let (head, expect) = block.split_once('\n').unwrap();
            let word: Vec<&str> = head.split_whitespace().collect();
            let got = match word[0] {
                "plain" => run(false, 0, 0),
                "terminal" => run(true, word[2].parse().unwrap(), word[4].parse().unwrap()),
                other => panic!("{other}"),
            };
            assert_eq!(got, expect, "{head}");
            blocks += 1;
        }
        assert_eq!(blocks, 9);
    }
}
