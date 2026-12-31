//! SGI's data in a little-endian CPU's order: the items the facts type are reversed, and anything untyped is an error.

use crate::facts::Facts;
use std::error::Error;
use std::fmt::Write;

const UNSURE: &str = "a pointer the facts are unsure of";
const ARRAY: &str = "declared an array of bytes";
const DISAGREE: &str = "rows disagree";
/// The field widths of a 32-bit ARC `COMPONENT`, whose layout the facts name but do not give.
const COMPONENT: [u64; 10] = [4, 4, 4, 2, 2, 4, 4, 4, 4, 4];

#[derive(Clone, Copy, PartialEq)]
enum Claim {
    Unnamed,
    String,
    Byte,
    /// An item of this many bytes starting at this address.
    Item(u64, u64),
    Ambiguous(&'static str),
}

/// What a row of C type `ty` says of its bytes; a number is the width of each of its items.
fn row(ty: &str, at: u64, size: u64, pointer: u64, accessed: bool) -> Result<u64, Claim> {
    let (base, array) = ty.split_once('[').map_or((ty, false), |(base, _)| (base, true));
    let width = match base {
        "char" if array => return Err(Claim::String),
        // an array of bytes is also what an untraced table is called, unless the code reads it that way
        "unsigned char" if array && accessed => return Err(Claim::Byte),
        "unsigned char" | "signed char" if array => return Err(Claim::Ambiguous(ARRAY)),
        "char" | "unsigned char" | "signed char" => return Err(Claim::Byte),
        "short" | "unsigned short" => 2,
        // the O2's tune voices are eight 32-bit words
        "int" | "unsigned int" | "long" | "unsigned long" | "struct tune_voice" => 4,
        "long long" | "unsigned long long" => 8,
        _ if base.ends_with('*') => pointer,
        _ => return Err(Claim::Ambiguous("a type this tool does not know")),
    };
    if !at.is_multiple_of(width) || !size.is_multiple_of(width) {
        return Err(Claim::Ambiguous("does not fit its type"));
    }
    Ok(width)
}

pub struct Report {
    pub swapped: usize,
    pub bytes: usize,
    pub string: usize,
}

/// Reverses every typed item and sure pointer of `facts.data` in place. Fails, listing `address size why`, on any run
/// whose type does not prove its element size; all-zero runs read the same either way.
pub fn swap(facts: &mut Facts) -> Result<Report, Box<dyn Error>> {
    let low = facts.data.first().ok_or("no data")?.0;
    let high = facts.data.iter().map(|(a, b)| a + b.len() as u64).max().unwrap_or(low);
    let mut claims = vec![Claim::Unnamed; (high - low) as usize];
    let span = |at: u64, len: u64| (at.max(low) - low) as usize..(at.saturating_add(len).clamp(low, high) - low) as usize;
    let claim = |claims: &mut [Claim], at, len, new| {
        for c in &mut claims[span(at, len)] {
            *c = if *c == Claim::Unnamed || *c == new { new } else { Claim::Ambiguous(DISAGREE) };
        }
    };
    for r in &facts.rows {
        if r.ty == "COMPONENT" && facts.width == 4 && r.size == COMPONENT.iter().sum::<u64>() {
            let mut at = r.at;
            for width in COMPONENT {
                claim(&mut claims, at, width, Claim::Item(at, width));
                at += width;
            }
            continue;
        }
        match row(&r.ty, r.at, r.size, facts.width, r.accessed) {
            Ok(width) => {
                for at in (r.at..r.at + r.size).step_by(width as usize) {
                    claim(&mut claims, at, width, Claim::Item(at, width));
                }
            }
            Err(c) => claim(&mut claims, r.at, r.size, c),
        }
    }
    for &(at, sure) in &facts.words {
        let word = &mut claims[span(at, facts.width)];
        if sure {
            // neither a row of bytes nor one of narrower words says anything against a pointer
            let new = Claim::Item(at, facts.width);
            let weaker = |c: Claim| match c {
                Claim::Item(_, width) => width < facts.width,
                c => [Claim::Unnamed, Claim::Ambiguous(ARRAY)].contains(&c),
            };
            if word.iter().any(|&c| c != new && !weaker(c)) {
                return Err(format!("facts: the pointer at {at:#010x} is inside another kind of row").into());
            }
            word.fill(new);
        } else {
            word.iter_mut().filter(|c| **c == Claim::Unnamed).for_each(|c| *c = Claim::Ambiguous(UNSURE));
        }
    }

    let mut report = Report { swapped: 0, bytes: 0, string: 0 };
    let (mut untyped, mut runs) = (String::new(), 0);
    for (start, data) in &mut facts.data {
        let claims = &mut claims[span(*start, data.len() as u64)];
        let mut i = 0;
        while i < claims.len() {
            let at = *start + i as u64;
            if let Claim::Item(from, width) = claims[i] {
                let whole = from == at && claims.get(i..i + width as usize).is_some_and(|c| c.iter().all(|&c| c == claims[i]));
                if whole {
                    data[i..i + width as usize].reverse();
                    report.swapped += width as usize;
                    i += width as usize;
                    continue;
                }
                claims[i] = Claim::Ambiguous(DISAGREE);
            }
            i += 1;
        }
        let mut i = 0;
        while i < claims.len() {
            let len = claims[i..].iter().take_while(|&&c| c == claims[i]).count();
            let why = match claims[i] {
                Claim::Unnamed => Some("no data row"),
                Claim::Ambiguous(why) => Some(why),
                Claim::String => {
                    report.string += len;
                    None
                }
                Claim::Byte => {
                    report.bytes += len;
                    None
                }
                Claim::Item(..) => None,
            };
            if let Some(why) = why.filter(|_| data[i..i + len].iter().any(|&b| b != 0)) {
                writeln!(untyped, "{:#010x}\t{len:#x}\t{why}", *start + i as u64)?;
                runs += 1;
            }
            i += len;
        }
    }
    if runs != 0 {
        return Err(format!("little-endian data: {runs} objects have no type that gives their byte order; each needs a fact:\n{untyped}").into());
    }
    Ok(report)
}
