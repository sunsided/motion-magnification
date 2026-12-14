//! Temporal Butterworth band-pass filter.

use std::f32::consts::PI;

/// Number of second-order sections: two high-pass and two low-pass sections.
pub const SECTIONS: usize = 4;

/// Highest usable corner frequency as a fraction of the sample rate.
const MAX_CORNER: f32 = 0.45;

/// Lowest usable corner frequency as a fraction of the sample rate.
const MIN_CORNER: f32 = 0.001;

/// Coefficients of one second-order section. The coefficient `a0` is 1.
#[derive(Clone, Copy, Debug)]
pub struct Section {
    /// Feed-forward coefficients.
    b: [f32; 3],
    /// Feedback coefficients `a1` and `a2`.
    a: [f32; 2],
}

impl Section {
    /// Makes a section with the quality factor `q` at `corner`, a fraction of the sample rate.
    fn new(corner: f32, q: f32, high_pass: bool) -> Self {
        let (sine, cosine) = (2.0 * PI * corner.clamp(MIN_CORNER, MAX_CORNER)).sin_cos();
        let alpha = sine / (2.0 * q);
        let a0 = 1.0 + alpha;

        let b = if high_pass {
            let edge = f32::midpoint(1.0, cosine);
            [edge, -2.0 * edge, edge]
        } else {
            let edge = (1.0 - cosine) / 2.0;
            [edge, 2.0 * edge, edge]
        };

        Self {
            b: b.map(|value| value / a0),
            a: [-2.0 * cosine / a0, (1.0 - alpha) / a0],
        }
    }

    /// Filters one sample. `first` and `second` are the delay elements of this section.
    #[must_use]
    #[inline]
    pub fn process(&self, input: f32, first: &mut f32, second: &mut f32) -> f32 {
        let output = self.b[0] * input + *first;
        *first = self.b[1] * input - self.a[0] * output + *second;
        *second = self.b[2] * input - self.a[1] * output;

        output
    }
}

/// Makes a fourth-order high-pass at `low` and a fourth-order low-pass at `high`.
///
/// Both frequencies are in Hz, and `rate` is the sample rate in Hz. The function limits the
/// corners to the range that the sample rate permits.
#[must_use]
pub fn design(low: f32, high: f32, rate: f32) -> [Section; SECTIONS] {
    /// Quality factors of the two sections in a fourth-order Butterworth filter.
    const Q: [f32; 2] = [0.541_196_1, 1.306_563];

    [
        Section::new(low / rate, Q[0], true),
        Section::new(low / rate, Q[1], true),
        Section::new(high / rate, Q[0], false),
        Section::new(high / rate, Q[1], false),
    ]
}
