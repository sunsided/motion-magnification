//! A grayscale video frame.

/// An 8-bit grayscale image in row-major order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Brightness samples. The length is `width * height`.
    pub pixels: Vec<u8>,
}
