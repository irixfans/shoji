use crate::geom::Rect;

/// Rectangles waiting to be pushed. Two merge when their bounding box costs no more pixels than the two apart, so
/// the strips of one text call or the pieces of one clip become a few pushes.
pub struct Dirty<const N: usize> {
    rects: [Rect; N],
    n: usize,
}

impl<const N: usize> Dirty<N> {
    pub const fn new() -> Self {
        Dirty { rects: [Rect::new(0, 0, 0, 0); N], n: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// False when the list is full and `r` fits no entry: flush, then add again.
    pub fn add(&mut self, r: Rect) -> bool {
        if r.is_empty() {
            return true;
        }
        let mut r = r;
        let mut i = 0;
        while i < self.n {
            let u = self.rects[i].union(&r);
            if u.area() <= self.rects[i].area() + r.area() {
                // the merged rectangle may now reach others: take the entry out and place it again
                r = u;
                self.n -= 1;
                self.rects[i] = self.rects[self.n];
                i = 0;
            } else {
                i += 1;
            }
        }
        if self.n == N {
            return false;
        }
        self.rects[self.n] = r;
        self.n += 1;
        true
    }

    /// Hands over every rectangle and empties the list.
    pub fn drain(&mut self, mut f: impl FnMut(Rect)) {
        let n = self.n;
        self.n = 0;
        for r in &self.rects[..n] {
            f(*r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn all(d: &mut Dirty<4>) -> Vec<Rect> {
        let mut v = Vec::new();
        d.drain(|r| v.push(r));
        v
    }

    #[test]
    fn strips_that_touch_become_one_rectangle() {
        let mut d = Dirty::<4>::new();
        assert!(d.add(Rect::new(0, 0, 8, 16)));
        assert!(d.add(Rect::new(8, 0, 16, 16)));
        assert!(d.add(Rect::new(16, 0, 24, 16)));
        assert_eq!(all(&mut d), [Rect::new(0, 0, 24, 16)]);
    }

    #[test]
    fn rectangles_far_apart_stay_apart_and_the_list_can_fill() {
        let mut d = Dirty::<4>::new();
        for i in 0..4 {
            assert!(d.add(Rect::new(i * 100, i * 100, i * 100 + 10, i * 100 + 10)));
        }
        assert!(!d.add(Rect::new(500, 0, 510, 10)));
        assert_eq!(all(&mut d).len(), 4);
        assert!(d.is_empty());
    }

    #[test]
    fn a_rectangle_that_bridges_two_pulls_them_together() {
        let mut d = Dirty::<4>::new();
        d.add(Rect::new(0, 0, 10, 10));
        d.add(Rect::new(20, 0, 30, 10));
        d.add(Rect::new(8, 0, 22, 10));
        assert_eq!(all(&mut d), [Rect::new(0, 0, 30, 10)]);
    }
}
