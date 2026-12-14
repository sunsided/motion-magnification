//! Fast trigonometry without branches, so that the compiler can vectorize the loops.

use std::f32::consts::{FRAC_1_PI, FRAC_PI_2, PI, TAU};

use rustfft::num_complex::Complex32;

/// Returns the angle of `value` in radians. The error is less than 0.0005 radians.
#[must_use]
#[inline]
pub fn angle(value: Complex32) -> f32 {
    let (x, y) = (value.re.abs(), value.im.abs());

    // The small constant gives an angle of zero for a value of zero.
    let ratio = x.min(y) / (x.max(y) + 1e-30);
    let square = ratio * ratio;
    let octant =
        ((-0.046_496_475 * square + 0.159_314_22) * square - 0.327_622_76) * square * ratio + ratio;

    let quadrant = if y > x { FRAC_PI_2 - octant } else { octant };
    let half = if value.re < 0.0 {
        PI - quadrant
    } else {
        quadrant
    };

    if value.im < 0.0 { -half } else { half }
}

/// Returns the unit vector with the direction `angle` in radians. The error is less than 0.001.
///
/// The magnitude of `angle` must be less than one million.
#[must_use]
#[inline]
pub fn unit(angle: f32) -> Complex32 {
    /// The addition of this value rounds a small number to an integer.
    const ROUND: f32 = 12_582_912.0;

    let turns = (angle * FRAC_1_PI * 0.5 + ROUND) - ROUND;
    let x = angle - turns * TAU;
    let s = x * x;

    // Taylor series, up to the powers 12 and 11.
    let cosine = 1.0
        + s * (-1.0 / 2.0
            + s * (1.0 / 24.0
                + s * (-1.0 / 720.0
                    + s * (1.0 / 40_320.0 + s * (-1.0 / 3_628_800.0 + s / 479_001_600.0)))));
    let sine = x
        * (1.0
            + s * (-1.0 / 6.0
                + s * (1.0 / 120.0
                    + s * (-1.0 / 5_040.0 + s * (1.0 / 362_880.0 - s / 39_916_800.0)))));

    Complex32::new(cosine, sine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::num::real;

    /// Both functions must agree with the standard library in all directions.
    ///
    /// Step 0 is not in the test, because -π and π are the same direction.
    #[test]
    fn agrees_with_the_standard_library() {
        for step in 1..1000 {
            let expected = (real(step) / 1000.0 - 0.5) * 2.0 * PI;
            let exact = Complex32::cis(expected);

            assert!((angle(exact * 7.0) - expected).abs() < 5e-4, "{expected}");
            assert!(
                (unit(expected + 3.0 * TAU) - exact).norm() < 1e-3,
                "{expected}"
            );
        }

        assert!(
            angle(Complex32::ZERO).abs() < 1e-6,
            "The angle of zero is zero."
        );
    }
}
