//! Host runner for the differential test: runs one function of a bytecode image against a flat memory and prints v0 and the
//! memory, so `test_elite.py` can compare them with the original code under Unicorn.
//!
//! Input on stdin, one line each: `code HEX`, `shapes HEX`, `calls HEX` (big-endian words), `native HEX` (base for native
//! word targets), `entry N`, `args N N N N N N N N`, `sp N`, `mem ADDR HEX` (any number), `fn ADDR` (any number: a native
//! function that returns a0 + a1). Output: `v0 HEX`, then `mem ADDR HEX` for each input region.
use elitevm::{Host, Image, run};
use std::io::Read;

struct Mem {
    regions: Vec<(u64, Vec<u8>)>,
    funcs: Vec<u64>,
    trace: bool,
}

impl Mem {
    fn at(&mut self, a: u64, n: u32) -> &mut [u8] {
        for (base, v) in self.regions.iter_mut() {
            if a >= *base && a + n as u64 <= *base + v.len() as u64 {
                return &mut v[(a - *base) as usize..(a - *base) as usize + n as usize];
            }
        }
        panic!("access {a:#x}+{n} outside every region");
    }
}

impl Host for Mem {
    unsafe fn rd(&mut self, a: u64, n: u32) -> u64 {
        self.at(a, n).iter().fold(0, |v, &b| v << 8 | b as u64)
    }
    unsafe fn wr(&mut self, a: u64, n: u32, v: u64) {
        for (i, b) in self.at(a, n).iter_mut().enumerate() {
            *b = (v >> (8 * (n as usize - 1 - i))) as u8;
        }
    }
    fn trace(&mut self, pc: u64, mn: u8, r: &[u64; 32]) {
        if self.trace {
            println!("t {pc:x} mn{mn} {}", r.iter().map(|v| format!("{v:x}")).collect::<Vec<_>>().join(" "));
        }
    }
    unsafe fn call(&mut self, f: u64, a: [u64; 8], _sp: u64) -> u64 {
        assert!(self.funcs.contains(&f), "call to {f:#x}");
        a[0].wrapping_add(a[1])
    }
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn num(s: &str) -> u64 {
    u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()
}

fn main() {
    let mut inp = String::new();
    std::io::stdin().read_to_string(&mut inp).unwrap();
    let (mut code, mut shapes, mut calls, mut native, mut entry, mut args, mut sp) = (vec![], vec![], vec![], 0, 0, [0u64; 8], 0);
    let mut m = Mem { regions: vec![], funcs: vec![], trace: std::env::var_os("ELITE_TRACE").is_some() };
    for line in inp.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[0] {
            "code" => code = hex(w[1]),
            "shapes" => shapes = hex(w[1]),
            "calls" => calls = hex(w.get(1).unwrap_or(&"")).chunks(4).map(|c| u32::from_be_bytes(c.try_into().unwrap())).collect(),
            "native" => native = num(w[1]),
            "entry" => entry = num(w[1]) as u32,
            "args" => args.iter_mut().zip(&w[1..]).for_each(|(a, s)| *a = num(s)),
            "sp" => sp = num(w[1]),
            "mem" => m.regions.push((num(w[1]), hex(w[2]))),
            "fn" => m.funcs.push(num(w[1])),
            _ => panic!("unknown line {line}"),
        }
    }
    code.extend([0u8; 8]);
    let im = Image { code: code.as_ptr(), len: code.len() as u64 - 8, shapes: shapes.as_ptr(), calls: calls.as_ptr(), native };
    let v0 = unsafe { run(&mut m, &im, entry, args, sp) };
    println!("v0 {v0:x}");
    for (base, v) in &m.regions {
        println!("mem {base:x} {}", v.iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
}
