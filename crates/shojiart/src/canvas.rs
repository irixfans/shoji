//! The drawing surface: size, a palette and filled rectangles, nothing else.

/// 8-bit indexed canvas with y pointing up, like the PROM's pen. The O2 GBE console has 55 free
/// palette entries: 11-13, 15-19, 33, 34, 40-47 and 59-95; the badge uses 11-13.
pub trait Canvas {
    /// Width and height in pixels.
    fn size(&self) -> (i32, i32);
    /// Select the palette index later fills use.
    fn colour(&mut self, idx: u8);
    /// Fill the `w` by `h` rectangle whose lower-left pixel is `(x, y)`. Callers keep it on the canvas.
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn set_palette(&mut self, idx: u8, r: u8, g: u8, b: u8);
}
