//! Phase-based motion magnification.
//!
//! The method is from Wadhwa et al., "Phase-Based Video Motion Processing", SIGGRAPH 2013.
//! A small motion changes the local phase of the image. The amplifier isolates that change in
//! time, multiplies it, and puts it back. Motions far below one pixel become visible.
//!
//! ```mermaid
//! flowchart LR
//!     frame[Frame] --> pyramid[Steerable pyramid]
//!     pyramid --> phase[Phase change per pixel]
//!     phase --> filter[Temporal band-pass]
//!     filter --> blur[Amplitude-weighted blur]
//!     blur --> rotate[Rotate phase by gain]
//!     rotate --> output[Reconstruction]
//! ```

mod bandpass;
mod pyramid;
mod trig;

use std::f32::consts::PI;

use rayon::prelude::*;
use rustfft::num_complex::Complex32;

use crate::frame::Frame;
use crate::num::sample;
use bandpass::{SECTIONS, Section};
use pyramid::{Band, Pyramid};

pub use pyramid::SIZE_MULTIPLE;

/// The vibration frequencies that the amplifier passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passband {
    /// Lower corner in Hz.
    pub low: f32,
    /// Upper corner in Hz.
    pub high: f32,
}

/// Number of coefficients in one [`Block`].
const BLOCK: usize = 32;

/// Temporal state of neighbor coefficients. The layout permits vector instructions.
#[derive(Clone)]
struct Block {
    /// Coefficients of the previous frame.
    previous: [Complex32; BLOCK],
    /// Phase change in radians since the last reset, without jumps.
    phase: [f32; BLOCK],
    /// Two delay elements for each section of the band-pass filter.
    delays: [[[f32; BLOCK]; 2]; SECTIONS],
}

impl Block {
    /// The state directly after a reset, without a previous frame.
    const EMPTY: Self = Self {
        previous: [Complex32::ZERO; BLOCK],
        phase: [0.0; BLOCK],
        delays: [[[0.0; BLOCK]; 2]; SECTIONS],
    };

    /// Clears the temporal state. The current coefficients become the reference.
    fn reset(&mut self, coefficients: &[Complex32]) {
        *self = Self::EMPTY;
        self.previous[..coefficients.len()].copy_from_slice(coefficients);
    }

    /// Updates the phase and returns it after the band-pass filter.
    #[inline]
    fn track(
        &mut self,
        coefficients: &[Complex32],
        sections: &[Section; SECTIONS],
    ) -> [f32; BLOCK] {
        for ((phase, previous), &value) in self
            .phase
            .iter_mut()
            .zip(&mut self.previous)
            .zip(coefficients)
        {
            *phase += trig::angle(value * previous.conj());
            *previous = value;
        }

        let mut filtered = self.phase;

        for (section, [first, second]) in sections.iter().zip(&mut self.delays) {
            for ((value, first), second) in filtered.iter_mut().zip(first).zip(second) {
                *value = section.process(*value, first, second);
            }
        }

        filtered
    }
}

/// Temporal state and work memory of one sub-band.
struct BandState {
    /// Temporal state of all coefficients.
    blocks: Vec<Block>,
    /// Coefficients of the current frame.
    coefficients: Vec<Complex32>,
    /// Scratch memory, and the output spectrum of this sub-band after each frame.
    spectrum: Vec<Complex32>,
    /// Filtered phase, multiplied by the weight of the coefficient.
    weighted: Vec<f32>,
    /// Weight of each coefficient: the squared magnitude.
    weights: Vec<f32>,
    /// Scratch memory for the blur.
    scratch: Vec<f32>,
}

impl BandState {
    /// Allocates the state for a sub-band with `len` coefficients.
    fn new(len: usize) -> Self {
        Self {
            blocks: vec![Block::EMPTY; len.div_ceil(BLOCK)],
            coefficients: vec![Complex32::ZERO; len],
            spectrum: vec![Complex32::ZERO; len],
            weighted: vec![0.0; len],
            weights: vec![0.0; len],
            scratch: vec![0.0; len],
        }
    }

    /// Makes the current frame the new reference and clears the temporal filter.
    fn reset(&mut self) {
        for (block, coefficients) in self.blocks.iter_mut().zip(self.coefficients.chunks(BLOCK)) {
            block.reset(coefficients);
        }
    }

    /// Updates the phase history and filters it in time.
    fn track_phase(&mut self, sections: &[Section; SECTIONS]) {
        self.blocks
            .par_iter_mut()
            .zip(self.coefficients.par_chunks(BLOCK))
            .zip(self.weighted.par_chunks_mut(BLOCK))
            .zip(self.weights.par_chunks_mut(BLOCK))
            .with_min_len(512)
            .for_each(|(((block, coefficients), weighted), weights)| {
                let filtered = block.track(coefficients, sections);

                for (((weighted, weight), value), filtered) in weighted
                    .iter_mut()
                    .zip(weights)
                    .zip(coefficients)
                    .zip(filtered)
                {
                    // The small constant prevents a division by zero in areas without texture.
                    *weight = value.norm_sqr() + 1e-6;
                    *weighted = *weight * filtered;
                }
            });
    }

    /// Rotates each coefficient by the filtered phase, multiplied by `gain` and [`limit`]ed.
    fn amplify(&mut self, width: usize, gain: f32) {
        blur(&mut self.weighted, &mut self.scratch, width);
        blur(&mut self.weights, &mut self.scratch, width);

        for ((value, &weighted), &weight) in self
            .coefficients
            .iter_mut()
            .zip(&self.weighted)
            .zip(&self.weights)
        {
            *value *= trig::unit(limit(gain * weighted / weight));
        }
    }
}

/// Limits a phase shift smoothly to values from -π to π.
///
/// A sub-band can move its content by half a wavelength at most. A larger shift tears fine
/// detail apart. Small shifts stay the same.
fn limit(shift: f32) -> f32 {
    let ratio = shift / PI;

    shift / (1.0 + ratio * ratio).sqrt()
}

/// Amplifies small motions in a stream of frames.
pub struct Amplifier {
    /// Filter bank for the frame size.
    pyramid: Pyramid,
    /// One state per sub-band of the pyramid.
    states: Vec<BandState>,
    /// Temporal band-pass filter.
    sections: [Section; SECTIONS],
    /// If true, the next frame becomes the reference.
    needs_reset: bool,
}

impl Amplifier {
    /// Makes an amplifier for frames of `width` by `height` pixels at `rate` frames per second.
    ///
    /// # Panics
    ///
    /// If `width` or `height` is zero or not a multiple of [`SIZE_MULTIPLE`], this panics.
    #[must_use]
    pub fn new(width: usize, height: usize, rate: f32, passband: Passband) -> Self {
        let pyramid = Pyramid::new(width, height);
        let states = pyramid
            .bands()
            .iter()
            .map(|band| BandState::new(band.len()))
            .collect();

        Self {
            pyramid,
            states,
            sections: bandpass::design(passband.low, passband.high, rate),
            needs_reset: true,
        }
    }

    /// Selects other vibration frequencies and starts again with the next frame.
    pub fn set_passband(&mut self, passband: Passband, rate: f32) {
        self.sections = bandpass::design(passband.low, passband.high, rate);
        self.reset();
    }

    /// Forgets all earlier frames. The next frame becomes the reference.
    pub const fn reset(&mut self) {
        self.needs_reset = true;
    }

    /// Returns `frame` with its motion multiplied by `1 + gain`.
    ///
    /// Fine detail moves less if the result is larger than half its wavelength.
    /// Only motion in the passband changes. A gain of 0 returns the frame without a change.
    ///
    /// # Panics
    ///
    /// If the size of `frame` does not match the amplifier, this panics.
    #[must_use]
    pub fn process(&mut self, frame: &Frame, gain: f32) -> Frame {
        let reset = std::mem::take(&mut self.needs_reset);
        let pyramid = &self.pyramid;
        let sections = &self.sections;
        let spectrum = pyramid.spectrum(&frame.pixels);

        self.states
            .par_iter_mut()
            .zip(pyramid.bands())
            .with_max_len(1)
            .for_each(|(state, band)| {
                process_band(pyramid, band, state, &spectrum, sections, gain, reset);
            });

        let contributions = self.states.iter().map(|state| state.spectrum.as_slice());
        let pixels = pyramid
            .reconstruct(&spectrum, contributions)
            .into_iter()
            .map(sample)
            .collect();

        Frame {
            width: frame.width,
            height: frame.height,
            pixels,
        }
    }
}

/// Amplifies the motion in one sub-band.
fn process_band(
    pyramid: &Pyramid,
    band: &Band,
    state: &mut BandState,
    spectrum: &[Complex32],
    sections: &[Section; SECTIONS],
    gain: f32,
    reset: bool,
) {
    pyramid.analyze(spectrum, band, &mut state.coefficients, &mut state.spectrum);

    if reset {
        state.reset();
    }

    state.track_phase(sections);
    state.amplify(band.width(), gain);
    Pyramid::synthesize(band, &mut state.coefficients, &mut state.spectrum);
}

/// Blurs a row-major image in place with a small binomial kernel.
///
/// The edge samples continue outside of the image.
fn blur(image: &mut [f32], scratch: &mut [f32], width: usize) {
    /// One half of the symmetric kernel, from the center to the outside.
    const KERNEL: [f32; 4] = [20.0 / 64.0, 15.0 / 64.0, 6.0 / 64.0, 1.0 / 64.0];
    const RADIUS: usize = KERNEL.len() - 1;

    for (row, target) in image
        .chunks_exact(width)
        .zip(scratch.chunks_exact_mut(width))
    {
        for (value, near) in target[RADIUS..].iter_mut().zip(row.windows(2 * RADIUS + 1)) {
            *value = KERNEL[0] * near[3]
                + KERNEL[1] * (near[2] + near[4])
                + KERNEL[2] * (near[1] + near[5])
                + KERNEL[3] * (near[0] + near[6]);
        }

        for x in (0..width).filter(|x| *x < RADIUS || x + RADIUS >= width) {
            target[x] = (1..=RADIUS).fold(KERNEL[0] * row[x], |sum, offset| {
                let left = row[x.saturating_sub(offset)];
                let right = row[(x + offset).min(width - 1)];

                sum + KERNEL[offset] * (left + right)
            });
        }
    }

    let last = image.len() / width - 1;
    let row = |y: usize| &scratch[y * width..(y + 1) * width];

    for (y, target) in image.chunks_exact_mut(width).enumerate() {
        for (value, &center) in target.iter_mut().zip(row(y)) {
            *value = KERNEL[0] * center;
        }

        for (offset, &gain) in KERNEL.iter().enumerate().skip(1) {
            let above = row(y.saturating_sub(offset));
            let below = row((y + offset).min(last));

            for ((value, &a), &b) in target.iter_mut().zip(above).zip(below) {
                *value += gain * (a + b);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;
    use crate::measure;
    use crate::num::real;

    /// Frame rate of the test clips in Hz.
    const RATE: f32 = 120.0;

    /// Draws a soft texture that is moved to the right by `shift` pixels.
    fn texture(shift: f32) -> Frame {
        let (width, height) = (256, 192);
        let pixels = (0..width * height)
            .map(|index| {
                let x = real(index % width) - shift;
                let y = real(index / width);
                let waves = (x * 0.31 + y * 0.12).sin()
                    + (x * 0.17 - y * 0.23).sin()
                    + (x * 0.52 + 0.7).sin() * (y * 0.41).cos();

                sample(128.0 + 35.0 * waves)
            })
            .collect();

        Frame {
            width,
            height,
            pixels,
        }
    }

    /// Plays a vibration of `size` pixels at `frequency` Hz through an 8 to 12 Hz amplifier.
    ///
    /// Returns the largest horizontal motion in the output of the last second.
    fn output_motion(size: f32, frequency: f32, gain: f32) -> f32 {
        let passband = Passband {
            low: 7.0,
            high: 14.0,
        };
        let still = texture(0.0);
        let mut amplifier = Amplifier::new(still.width, still.height, RATE, passband);

        (0..240)
            .map(|time| {
                let shift = size * (TAU * frequency * real(time) / RATE).sin();
                let output = amplifier.process(&texture(shift), gain);
                (time, measure::displacement(&still, &output, [128, 96])[0])
            })
            .filter(|&(time, _)| time >= 120)
            .fold(0.0, |peak, (_, motion)| peak.max(motion.abs()))
    }

    /// Without gain, the pyramid must reproduce the input.
    #[test]
    fn zero_gain_keeps_the_frame() {
        let input = texture(0.0);
        let passband = Passband {
            low: 1.0,
            high: 50.0,
        };
        let output = Amplifier::new(input.width, input.height, RATE, passband).process(&input, 0.0);
        let worst = input.pixels.iter().zip(&output.pixels);
        let worst = worst.map(|(&a, &b)| a.abs_diff(b)).max();

        assert!(worst <= Some(1), "The largest error is {worst:?} levels.");
    }

    /// A vibration of 0.05 pixels in the passband must grow by the factor `1 + gain`.
    #[test]
    fn amplifies_motion_in_the_passband() {
        let motion = output_motion(0.05, 10.0, 19.0);

        assert!((0.85..1.15).contains(&motion), "The motion is {motion} px.");
    }

    /// A vibration outside of the passband must keep its size.
    #[test]
    fn ignores_motion_outside_of_the_passband() {
        let motion = output_motion(0.05, 2.0, 19.0);

        assert!(motion < 0.1, "The motion is {motion} px.");
    }
}
