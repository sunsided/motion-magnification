//! Sub-pixel motion measurement at one point of the image.

use std::f32::consts::{PI, TAU};

use crate::frame::Frame;
use crate::num::real;

/// Distance from the center of the measurement window to its edge, in pixels.
pub const RADIUS: usize = 14;

/// Measures how far the image content around `center` moved from `reference` to `current`.
///
/// The result is the horizontal and vertical motion in pixels. The method is one step of the
/// Lucas-Kanade method. It is accurate for motions below about one pixel. If the window has no
/// texture, the result is zero.
///
/// The function moves the window into the image if it is too near to the edge.
///
/// # Panics
///
/// If the frames have different sizes or are smaller than the window, this panics.
#[must_use]
pub fn displacement(reference: &Frame, current: &Frame, center: [usize; 2]) -> [f32; 2] {
    let (width, height) = (reference.width, reference.height);
    let margin = RADIUS + 1;
    let x = center[0].clamp(margin, width - margin - 1);
    let y = center[1].clamp(margin, height - margin - 1);

    // Sums for the normal equations: xx, xy, yy, xt, yt.
    let mut sums = [0.0_f32; 5];

    for row in y - RADIUS..=y + RADIUS {
        for index in row * width + x - RADIUS..=row * width + x + RADIUS {
            let at = |index: usize| {
                f32::midpoint(
                    f32::from(reference.pixels[index]),
                    f32::from(current.pixels[index]),
                )
            };
            let dx = (at(index + 1) - at(index - 1)) / 2.0;
            let dy = (at(index + width) - at(index - width)) / 2.0;
            let dt = f32::from(current.pixels[index]) - f32::from(reference.pixels[index]);

            for (sum, value) in sums
                .iter_mut()
                .zip([dx * dx, dx * dy, dy * dy, dx * dt, dy * dt])
            {
                *sum += value;
            }
        }
    }

    solve(sums)
}

/// Solves the normal equations. A small damping term suppresses motion without texture.
fn solve([xx, xy, yy, xt, yt]: [f32; 5]) -> [f32; 2] {
    let damping = 1.0 + 0.001 * (xx + yy);
    let (xx, yy) = (xx + damping, yy + damping);
    let determinant = xx * yy - xy * xy;

    [
        (xy * yt - yy * xt) / determinant,
        (xy * xt - xx * yt) / determinant,
    ]
}

/// Reduces a two-dimensional motion to the signed motion along its main direction.
///
/// The mean of the result is zero.
#[must_use]
pub fn main_axis(track: &[[f32; 2]]) -> Vec<f32> {
    let count = real(track.len().max(1));
    let mean = [0, 1].map(|axis| track.iter().map(|point| point[axis]).sum::<f32>() / count);
    let [mut xx, mut xy, mut yy] = [0.0; 3];

    for point in track {
        let [dx, dy] = [point[0] - mean[0], point[1] - mean[1]];
        xx += dx * dx;
        xy += dx * dy;
        yy += dy * dy;
    }

    let (sine, cosine) = ((2.0 * xy).atan2(xx - yy) / 2.0).sin_cos();

    track
        .iter()
        .map(|point| (point[0] - mean[0]) * cosine + (point[1] - mean[1]) * sine)
        .collect()
}

/// Calculates the vibration amplitude at `bins` frequencies from 0 Hz to `highest` Hz.
///
/// `rate` is the sample rate of `signal` in Hz. The amplitudes have the unit of `signal`.
#[must_use]
pub fn spectrum(signal: &[f32], rate: f32, highest: f32, bins: usize) -> Vec<f32> {
    let count = real(signal.len().max(1));
    let window = |index: usize| 0.5 - 0.5 * (TAU * (real(index) + 0.5) / count).cos();

    (0..bins)
        .map(|bin| {
            let frequency = highest * real(bin) / real(bins.saturating_sub(1).max(1));
            let step = 2.0 * PI * frequency / rate;
            let (re, im) =
                signal
                    .iter()
                    .enumerate()
                    .fold((0.0, 0.0), |(re, im), (index, value)| {
                        let (sine, cosine) = (step * real(index)).sin_cos();
                        let value = value * window(index);
                        (re + value * cosine, im + value * sine)
                    });

            // The window halves the mean level, and a real sine splits into two halves.
            4.0 * f32::hypot(re, im) / count
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The spectrum must show a sine at its frequency with its amplitude.
    #[test]
    fn spectrum_finds_the_amplitude_of_a_sine() {
        let signal: Vec<_> = (0..240)
            .map(|time| 0.1 * (TAU * 8.0 * real(time) / 120.0).sin())
            .collect();
        let result = spectrum(&signal, 120.0, 60.0, 121);

        assert!((result[16] - 0.1).abs() < 0.005, "8 Hz: {}", result[16]);
        assert!(result[40] < 0.005, "20 Hz: {}", result[40]);
    }
}
