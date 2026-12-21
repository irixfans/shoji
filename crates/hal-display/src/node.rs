//! Which board a display controller node is for. Every display miniport is installed on a family's
//! CD and each one is offered every display node, so a miniport must refuse a node that names
//! another board before it reads the node's data, whose versions overlap between boards.

/// The identifier as the video port hands it over is the node's registry string, UTF-16LE with its
/// NUL and a length in bytes; ASCII is read too. An identifier that is absent or unreadable names no
/// board, so it is not a refusal.
pub fn names_another_board(id: &[u8], own: &str) -> bool {
    let wide = id.len() >= 2 && id[1] == 0;
    let mut name = [0u8; 32];
    let mut n = 0;
    let mut at = 0;
    while at < id.len() {
        let c = if wide {
            match id.get(at..at + 2) {
                Some(&[lo, 0]) => lo,
                _ => return false,
            }
        } else {
            id[at]
        };
        at += if wide { 2 } else { 1 };
        if c == 0 {
            break;
        }
        if n == name.len() {
            return true;
        }
        name[n] = c;
        n += 1;
    }
    n != 0 && !name[..n].eq_ignore_ascii_case(own.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::names_another_board as other;

    fn wide(s: &str) -> std::vec::Vec<u8> {
        s.bytes().chain([0]).flat_map(|c| [c, 0]).collect()
    }

    #[test]
    fn a_node_that_names_the_board_is_not_refused() {
        assert!(!other(&wide("SGI-MGRAS"), "SGI-MGRAS"));
        assert!(!other(b"SGI-MGRAS\0", "SGI-MGRAS"));
        assert!(!other(b"sgi-mgras", "SGI-MGRAS"));
    }

    #[test]
    fn a_node_that_names_another_board_is_refused() {
        for id in ["SGI-KONA", "SGI-ODSY", "SGI-RAD4", "SGI-NEWPORT", "SGI-GR2", "SGI-CRIME", "SGI-MGRAS2"] {
            assert!(other(&wide(id), "SGI-MGRAS"), "{id}");
            assert!(other(id.as_bytes(), "SGI-MGRAS"), "{id}");
        }
        assert!(other(&wide("SGI-MGRA"), "SGI-MGRAS"));
        assert!(other(&[b'x'; 40], "SGI-MGRAS"));
    }

    #[test]
    fn an_identifier_that_is_missing_or_unreadable_is_not_a_refusal() {
        assert!(!other(&[], "SGI-MGRAS"));
        assert!(!other(&[0, 0], "SGI-MGRAS"));
        assert!(!other(b"\0", "SGI-MGRAS"));
        assert!(!other(&[b'S', 0, b'G'], "SGI-MGRAS"));
    }
}
