//! What the console needs of a display board.

/// A colour, 8 bits a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// NT's text screen: white on blue.
pub const BLUE: Rgb = Rgb(0x00, 0x00, 0xaa);
pub const WHITE: Rgb = Rgb(0xff, 0xff, 0xff);

/// The board stopped answering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault;

/// One board's drawing, at the level boards differ. Coordinates are pixels from the top left. A
/// head holds no frame buffer pointer in its interface: it may draw through a command FIFO.
pub trait Head {
    /// Width and height in pixels.
    fn size(&self) -> (u32, u32);
    /// Takes the display: the drawing state, the two text colours, then a clear to `back`.
    fn reset(&mut self, back: Rgb, fore: Rgb) -> Result<(), Fault>;
    /// A rectangle of the background colour.
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32) -> Result<(), Fault>;
    /// One character cell `w` pixels wide with `rows.len()` scan lines at (`x`, `y`): the background, then
    /// the set bits of `rows` (a byte a scan line, bit 7 leftmost) in the foreground colour.
    fn glyph(&mut self, x: u32, y: u32, w: u32, rows: &[u8]) -> Result<(), Fault>;
    /// Moves the `w` x `h` block whose top left is (0, `y`) up by `by` scan lines. `Ok(false)` means this
    /// head cannot, and nothing moved.
    fn copy_up(&mut self, y: u32, w: u32, h: u32, by: u32) -> Result<bool, Fault>;
    /// The HAL calls this after a video driver's reset routine ran, for heads that must re-learn the board.
    fn driver_ran(&mut self) {}
}
