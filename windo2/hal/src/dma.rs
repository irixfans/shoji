//! Scatter/gather runs for a bus master that sees RAM through the DMA view (design 3.7).

pub const PAGE: u32 = 4096;

/// A stretch of physical memory a device can be given in one piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub phys: u32,
    pub len: u32,
}

/// The run that starts `offset` bytes into page `first` of an MDL's frame list and covers at most
/// `want` bytes: it extends across pages whose frames follow each other.
pub fn run(pages: &[u32], first: usize, offset: u32, want: u32) -> Run {
    let phys = (pages[first] << 12) + offset;
    let mut len = want.min(PAGE - offset);
    let mut k = first;
    while len < want && k + 1 < pages.len() && pages[k + 1] == pages[k] + 1 {
        k += 1;
        len += (want - len).min(PAGE);
    }
    Run { phys, len }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transfer_inside_one_page_is_one_run() {
        assert_eq!(run(&[0x100], 0, 0x10, 0x20), Run { phys: 0x10_0010, len: 0x20 });
    }

    #[test]
    fn a_run_stops_at_the_end_of_a_page_that_is_followed_by_a_gap() {
        let pages = [0x100, 0x205];
        assert_eq!(run(&pages, 0, 0xf00, 0x300), Run { phys: 0x10_0f00, len: 0x100 });
        assert_eq!(run(&pages, 1, 0, 0x200), Run { phys: 0x20_5000, len: 0x200 });
    }

    #[test]
    fn consecutive_frames_merge_into_one_run() {
        let pages = [0x100, 0x101, 0x102, 0x300];
        assert_eq!(run(&pages, 0, 0x800, 0x2000), Run { phys: 0x10_0800, len: 0x2000 });
        assert_eq!(run(&pages, 0, 0, 0x4000), Run { phys: 0x10_0000, len: 0x3000 });
    }
}
