//! Complex steerable pyramid in the Fourier domain.
//!
//! Each sub-band keeps one orientation and half an octave of scale. The filters are one-sided,
//! so a sub-band is complex: the magnitude shows how strong an edge is, and the phase shows
//! where the edge is. A shift of the image changes only the phase.
//!
//! The squares of all filters add up to one. Analysis followed by synthesis with the same
//! filters gives the input image again.

use std::f32::consts::{FRAC_PI_2, PI, SQRT_2};
use std::sync::Arc;

use rayon::prelude::*;
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

use crate::num::real;

/// Number of scales. Two scales make one octave.
const SCALES: usize = 10;

/// Number of edge orientations per scale.
const ORIENTATIONS: usize = 4;

/// The image width and height must be multiples of this value.
///
/// Each octave halves the sub-band size. The coarsest size must still be an integer.
pub const SIZE_MULTIPLE: usize = 1 << (SCALES / 2);

/// A two-dimensional Fourier transform of a fixed size.
///
/// Spectra are in column-major order. This removes one transposition from each transform.
struct Transform {
    /// Width in pixels.
    width: usize,
    /// Height in pixels.
    height: usize,
    /// Forward plans for rows and columns.
    forward: [Arc<dyn Fft<f32>>; 2],
    /// Inverse plans for rows and columns.
    inverse: [Arc<dyn Fft<f32>>; 2],
}

impl Transform {
    /// Makes the plans for an image of `width` by `height` pixels.
    fn new(planner: &mut FftPlanner<f32>, width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            forward: [
                planner.plan_fft_forward(width),
                planner.plan_fft_forward(height),
            ],
            inverse: [
                planner.plan_fft_inverse(width),
                planner.plan_fft_inverse(height),
            ],
        }
    }

    /// Transforms a row-major image to a column-major spectrum. Overwrites `image`.
    fn forward(&self, image: &mut [Complex32], spectrum: &mut [Complex32]) {
        process_lines(&self.forward[0], image);
        transpose(image, spectrum, self.width);
        process_lines(&self.forward[1], spectrum);
    }

    /// Transforms a column-major spectrum to a row-major image. Overwrites `spectrum`.
    ///
    /// The result is not normalized.
    fn inverse(&self, spectrum: &mut [Complex32], image: &mut [Complex32]) {
        process_lines(&self.inverse[1], spectrum);
        transpose(spectrum, image, self.height);
        process_lines(&self.inverse[0], image);
    }
}

/// Transforms each contiguous line of `data` in parallel.
fn process_lines(plan: &Arc<dyn Fft<f32>>, data: &mut [Complex32]) {
    /// Number of lines in one task.
    const LINES: usize = 48;

    data.par_chunks_mut(plan.len() * LINES)
        .for_each(|lines| plan.process(lines));
}

/// Writes the transposition of `source` to `target`. A row of `source` has `stride` elements.
fn transpose(source: &[Complex32], target: &mut [Complex32], stride: usize) {
    /// Edge length of a tile that fits into the first-level cache.
    const TILE: usize = 16;

    let rows = source.len() / stride;

    target
        .par_chunks_mut(rows * TILE)
        .enumerate()
        .for_each(|(tile, columns)| {
            for top in (0..rows).step_by(TILE) {
                let bottom = (top + TILE).min(rows);

                for (offset, column) in columns.chunks_exact_mut(rows).enumerate() {
                    let x = tile * TILE + offset;

                    for (y, value) in (top..bottom).zip(&mut column[top..bottom]) {
                        *value = source[y * stride + x];
                    }
                }
            }
        });
}

/// One oriented band-pass filter together with the size of its sub-band.
pub struct Band {
    /// Transform at the size of the sub-band.
    transform: Arc<Transform>,
    /// Filter gains at the sub-band size, in column-major order.
    gains: Vec<f32>,
}

impl Band {
    /// Number of complex coefficients in the sub-band.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.gains.len()
    }

    /// Width of the sub-band in coefficients.
    #[must_use]
    pub fn width(&self) -> usize {
        self.transform.width
    }
}

/// The filter bank for one image size.
pub struct Pyramid {
    /// Transform at the size of the image.
    transform: Arc<Transform>,
    /// Gains of the low-pass residual, in column-major order. The gains are already squared.
    residual: Vec<f32>,
    /// All oriented filters, from fine to coarse.
    bands: Vec<Band>,
}

impl Pyramid {
    /// Makes the filter bank for an image of `width` by `height` pixels.
    ///
    /// # Panics
    ///
    /// If `width` or `height` is zero or not a multiple of [`SIZE_MULTIPLE`], this panics.
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        assert!(
            width > 0
                && height > 0
                && width.is_multiple_of(SIZE_MULTIPLE)
                && height.is_multiple_of(SIZE_MULTIPLE),
            "The image size must be a multiple of {SIZE_MULTIPLE}."
        );

        let mut planner = FftPlanner::new();
        let transforms: Vec<_> = (0..SCALES.div_ceil(2))
            .map(|octave| {
                Arc::new(Transform::new(
                    &mut planner,
                    width >> octave,
                    height >> octave,
                ))
            })
            .collect();

        let bands = (0..SCALES)
            .flat_map(|scale| (0..ORIENTATIONS).map(move |orientation| (scale, orientation)))
            .map(|(scale, orientation)| {
                let transform = Arc::clone(&transforms[scale / 2]);
                let gains = sample_filter(&transform, width, height, |u, v| {
                    scale_gain(scale, u.hypot(v)) * orientation_gain(orientation, v.atan2(u))
                });

                Band { transform, gains }
            })
            .collect();

        let transform = Arc::clone(&transforms[0]);
        let residual = sample_filter(&transform, width, height, |u, v| {
            scale_gain(SCALES, u.hypot(v)).powi(2)
        });

        Self {
            transform,
            residual,
            bands,
        }
    }

    /// All oriented filters, from fine to coarse.
    #[must_use]
    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    /// Transforms a row-major grayscale image to its spectrum.
    ///
    /// # Panics
    ///
    /// If the length of `image` does not match the pyramid size, this panics.
    #[must_use]
    pub fn spectrum(&self, image: &[u8]) -> Vec<Complex32> {
        let mut samples: Vec<_> = image
            .iter()
            .map(|&value| Complex32::from(f32::from(value)))
            .collect();
        let mut spectrum = vec![Complex32::ZERO; self.residual.len()];
        self.transform.forward(&mut samples, &mut spectrum);

        spectrum
    }

    /// Writes the coefficients of one sub-band to `coefficients`.
    ///
    /// `scratch` must have the same length as `coefficients`. Its content is lost.
    pub fn analyze(
        &self,
        spectrum: &[Complex32],
        band: &Band,
        coefficients: &mut [Complex32],
        scratch: &mut [Complex32],
    ) {
        let scale = 1.0 / real(spectrum.len());

        self.for_each_run(band, |inner, outer| {
            for ((value, &input), &gain) in scratch[inner.clone()]
                .iter_mut()
                .zip(&spectrum[outer])
                .zip(&band.gains[inner])
            {
                *value = input * (gain * scale);
            }
        });

        band.transform.inverse(scratch, coefficients);
    }

    /// Transforms changed coefficients back to the spectrum of the sub-band.
    ///
    /// The result goes to `contribution`. [`Pyramid::reconstruct`] adds all contributions.
    /// The content of `coefficients` is lost.
    pub fn synthesize(band: &Band, coefficients: &mut [Complex32], contribution: &mut [Complex32]) {
        band.transform.forward(coefficients, contribution);

        // The factor 2 replaces the half of the spectrum that the one-sided filter removed.
        let scale = 2.0 / real(band.len());

        for (value, &gain) in contribution.iter_mut().zip(&band.gains) {
            *value *= gain * scale;
        }
    }

    /// Combines the low-pass residual of `spectrum` with the contributions of all sub-bands.
    ///
    /// `contributions` must have the order of [`Pyramid::bands`]. The result is a row-major
    /// image with brightness values from about 0 to 255.
    pub fn reconstruct<'a>(
        &self,
        spectrum: &[Complex32],
        contributions: impl Iterator<Item = &'a [Complex32]>,
    ) -> Vec<f32> {
        let scale = 1.0 / real(spectrum.len());
        let mut sum: Vec<_> = spectrum
            .iter()
            .zip(&self.residual)
            .map(|(&value, &gain)| value * (gain * scale))
            .collect();

        for (band, contribution) in self.bands.iter().zip(contributions) {
            self.for_each_run(band, |inner, outer| {
                for (total, &value) in sum[outer].iter_mut().zip(&contribution[inner]) {
                    *total += value;
                }
            });
        }

        let mut image = vec![Complex32::ZERO; sum.len()];
        self.transform.inverse(&mut sum, &mut image);

        image.into_iter().map(|value| value.re).collect()
    }

    /// Calls `visit` with each pair of matching ranges in the sub-band and image spectra.
    ///
    /// A sub-band spectrum is the low-frequency part of the image spectrum. Each of its columns
    /// has two contiguous runs: the positive and the negative vertical frequencies.
    fn for_each_run(
        &self,
        band: &Band,
        mut visit: impl FnMut(std::ops::Range<usize>, std::ops::Range<usize>),
    ) {
        let (width, height) = (band.transform.width, band.transform.height);
        let half = height / 2;

        for x in 0..width {
            let outer_x = if x < width / 2 {
                x
            } else {
                x + self.transform.width - width
            };
            let inner = x * height;
            let outer = outer_x * self.transform.height;
            let outer_end = outer + self.transform.height;

            visit(inner..inner + half, outer..outer + half);
            visit(inner + half..inner + height, outer_end - half..outer_end);
        }
    }
}

/// Samples a filter at each frequency of `transform`, in column-major order.
///
/// `width` and `height` give the size of the full image. `gain` gets the horizontal and the
/// vertical frequency in radians per image pixel.
fn sample_filter(
    transform: &Transform,
    width: usize,
    height: usize,
    gain: impl Fn(f32, f32) -> f32,
) -> Vec<f32> {
    let mut gains = Vec::with_capacity(transform.width * transform.height);

    for x in 0..transform.width {
        let u = signed_frequency(x, transform.width) * 2.0 * PI / real(width);

        for y in 0..transform.height {
            let v = signed_frequency(y, transform.height) * 2.0 * PI / real(height);
            gains.push(gain(u, v));
        }
    }

    gains
}

/// Converts a transform index to a frequency in cycles per image.
const fn signed_frequency(index: usize, size: usize) -> f32 {
    if index < size / 2 {
        real(index)
    } else {
        -real(size - index)
    }
}

/// Gain of a scale at the radial frequency `radius` in radians per pixel.
///
/// Scale 0 also passes all higher frequencies. Scale [`SCALES`] is the low-pass residual.
fn scale_gain(scale: usize, radius: f32) -> f32 {
    /// Center frequency of scale 0 in radians per pixel.
    const FINEST: f32 = PI / SQRT_2;

    // Distance from the finest center in half octaves. Positive values are coarser.
    let position = if radius > 0.0 {
        2.0 * (FINEST / radius).log2()
    } else {
        f32::INFINITY
    };
    let offset = position - real(scale);

    if (scale == 0 && offset < 0.0) || (scale == SCALES && offset > 0.0) {
        1.0
    } else if offset.abs() < 1.0 {
        (FRAC_PI_2 * offset).cos()
    } else {
        0.0
    }
}

/// Gain of an orientation at the frequency direction `angle` in radians.
///
/// The gain is zero on the opposite side. This makes the sub-band complex.
fn orientation_gain(orientation: usize, angle: f32) -> f32 {
    /// Makes the sum of `cos^6` over the four orientations equal to one: 1 / (4 * 5 / 16).
    const NORMALIZATION: f32 = 0.8;
    const {
        assert!(
            ORIENTATIONS == 4,
            "The normalization is for four orientations."
        );
    };

    let center = PI * real(orientation) / real(ORIENTATIONS);
    let cosine = (angle - center).cos().max(0.0);

    cosine.powi(3) * NORMALIZATION.sqrt()
}
