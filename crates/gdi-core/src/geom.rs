/// A pixel rectangle, right and bottom excluded, as GDI's `RECTL`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    pub const fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    pub const fn width(&self) -> u32 {
        (self.right - self.left) as u32
    }

    pub const fn height(&self) -> u32 {
        (self.bottom - self.top) as u32
    }

    pub const fn area(&self) -> u64 {
        if self.is_empty() {
            0
        } else {
            self.width() as u64 * self.height() as u64
        }
    }

    /// The common part, if any.
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let r = Rect::new(self.left.max(o.left), self.top.max(o.top), self.right.min(o.right), self.bottom.min(o.bottom));
        (!r.is_empty()).then_some(r)
    }

    /// The smallest rectangle holding both; an empty one counts for nothing.
    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            *o
        } else if o.is_empty() {
            *self
        } else {
            Rect::new(self.left.min(o.left), self.top.min(o.top), self.right.max(o.right), self.bottom.max(o.bottom))
        }
    }

    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.left + dx, self.top + dy, self.right + dx, self.bottom + dy)
    }
}
