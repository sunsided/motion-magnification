//! Explicit conversions between integers and floats.

/// Converts a pixel count, an index or a frame count to `f32`.
///
/// The result is exact up to 2^24. Image sizes and frame rates stay far below that.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "All callers pass image dimensions, indices or frame counts below 2^24."
)]
pub const fn real(n: usize) -> f32 {
    n as f32
}

/// Rounds `x` down to an index. Negative values and NaN become 0.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The cast saturates, and `max` removes negative values and NaN."
)]
pub const fn index(x: f32) -> usize {
    x.max(0.0) as usize
}

/// Converts a brightness from 0 to 255 to an 8-bit sample. Rounds to the nearest level.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The clamp keeps the value in the range of `u8`."
)]
pub const fn sample(x: f32) -> u8 {
    (x.clamp(0.0, 255.0) + 0.5) as u8
}

/// Mixes all bits of `seed`. Similar seeds give unrelated results.
///
/// This is the output function of the `SplitMix64` generator.
#[must_use]
pub const fn scramble(seed: u64) -> u64 {
    let mut bits = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);

    bits ^ (bits >> 31)
}
