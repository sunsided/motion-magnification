//! A simulated camera that looks at an old pump room.
//!
//! The machine vibrates in four modes. The largest motion is a fraction of one pixel, so the
//! video looks like a still image. The ray marcher takes one photo, and [`Scene::frame`] then
//! moves each part of it by its exact sub-pixel motion. Sensor noise and 8-bit rounding follow,
//! as in a real camera.

mod geometry;
mod render;

use std::f32::consts::TAU;

use glam::{Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;

use crate::amplify::Passband;
use crate::frame::Frame;
use crate::num::{index, real, sample};
use geometry::{GAUGE_CENTER, MOTOR_CENTER, Part, RISER_X, WHEEL_CENTER};
use render::{Camera, Hit};

/// Frame width in pixels.
pub const WIDTH: usize = 640;

/// Frame height in pixels.
pub const HEIGHT: usize = 384;

/// Frame rate of the simulated camera in Hz.
pub const RATE: f32 = 120.0;

/// Rays per pixel in each direction.
const OVERSAMPLING: usize = 3;

/// Standard deviation of the sensor noise in brightness levels.
const NOISE: f32 = 0.6;

/// A vibration of the machine.
pub struct Mode {
    /// Name for the user interface.
    pub name: &'static str,
    /// Frequency in Hz.
    pub frequency: f32,
    /// Corners for a filter that isolates this mode.
    pub passband: Passband,
    /// An image position, in pixels, that moves strongly in this mode.
    pub probe: [usize; 2],
}

/// All vibrations of the machine, from slow to fast.
pub const MODES: [Mode; 4] = [
    Mode {
        name: "Pipe sway",
        frequency: 2.5,
        passband: Passband {
            low: 1.7,
            high: 3.6,
        },
        probe: [441, 40],
    },
    Mode {
        name: "Motor rock",
        frequency: 7.0,
        passband: Passband {
            low: 5.2,
            high: 9.4,
        },
        probe: [170, 170],
    },
    Mode {
        name: "Pump bounce",
        frequency: 14.0,
        passband: Passband {
            low: 11.0,
            high: 17.5,
        },
        probe: [350, 240],
    },
    Mode {
        name: "Gauge flutter",
        frequency: 23.0,
        passband: Passband {
            low: 19.5,
            high: 27.0,
        },
        probe: [505, 165],
    },
];

/// Returns the largest movement of a surface point in each of the [`MODES`], in meters.
fn mode_shapes(part: Part, p: Vec3) -> [Vec3; MODES.len()] {
    // The pump holds the pipes near the floor. The free length above can bend.
    let height = ((p.y - 1.2) / 1.6).clamp(0.0, 1.1);
    let sway = vec3(1.0, 0.0, 0.0) * height * height
        + vec3(0.0, 0.35, 0.0) * height * ((p.x - RISER_X) / 2.4).clamp(0.0, 1.0);

    let arm = p - vec3(MOTOR_CENTER.x, 0.4, 0.0);
    let rock = vec3(-arm.y, 0.7 * arm.x, 0.0);

    let bounce = vec3(0.25, 1.0, 0.0) * (1.0 - (p.x - RISER_X).abs() / 2.6).max(0.0);
    let spin = |center: Vec3| vec3(center.y - p.y, p.x - center.x, 0.0);
    let gauge_bend = vec3(1.0, 0.0, 0.0) * ((p.y - 1.2) / 0.6).max(0.0);

    let (sway, rock, bounce, flutter) = match part {
        Part::Room => (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO),
        Part::Motor => (Vec3::ZERO, rock, Vec3::ZERO, Vec3::ZERO),
        Part::Pump => (Vec3::ZERO, Vec3::ZERO, bounce, Vec3::ZERO),
        Part::Pipe => (
            sway,
            Vec3::ZERO,
            bounce * (1.0 - height).max(0.0),
            Vec3::ZERO,
        ),
        Part::Wheel => (sway, Vec3::ZERO, Vec3::ZERO, spin(WHEEL_CENTER) * 3.0),
        Part::Gauge => (
            Vec3::ZERO,
            Vec3::ZERO,
            bounce,
            gauge_bend + spin(GAUGE_CENTER) * 0.5,
        ),
    };

    [
        sway * 0.001_4,
        rock * 0.000_9,
        bounce * 0.000_9,
        flutter * 0.000_7,
    ]
}

/// The photo of the pump room together with the motion of each pixel.
pub struct Scene {
    /// Brightness of the machine at rest, from 0 to 255, in row-major order.
    photo: Vec<f32>,
    /// Largest motion of each pixel in each mode, in pixels.
    motion: Vec<[Vec2; MODES.len()]>,
}

impl Scene {
    /// Takes the photo. This uses all processor cores for some seconds.
    #[must_use]
    pub fn render() -> Self {
        let camera = Camera::new();
        let columns = WIDTH * OVERSAMPLING;
        let size = vec2(real(columns), real(HEIGHT * OVERSAMPLING));
        let hits: Vec<Hit> = (0..columns * HEIGHT * OVERSAMPLING)
            .into_par_iter()
            .map(|ray| {
                let point = vec2(real(ray % columns), real(ray / columns)) + 0.5;
                camera.shoot((point - size / 2.0) / size.x)
            })
            .collect();

        Self {
            photo: develop(&hits),
            motion: pixels(|x, y| {
                let hit = nearest_hit(&hits, x, y);

                mode_shapes(hit.part, hit.position)
                    .map(|movement| camera.project(movement, hit.depth) * real(WIDTH))
            }),
        }
    }

    /// Returns the camera frame with the number `time`.
    #[must_use]
    pub fn frame(&self, time: usize) -> Frame {
        let swing = MODES.map(|mode| (TAU * mode.frequency * seconds(time)).sin());
        let pixels = self
            .motion
            .par_iter()
            .enumerate()
            .map(|(pixel, motion)| {
                let shift: Vec2 = motion.iter().zip(swing).map(|(&m, s)| m * s).sum();
                let position = vec2(real(pixel % WIDTH), real(pixel / WIDTH)) - shift;

                sample(interpolate(&self.photo, position) + NOISE * gaussian(time, pixel))
            })
            .collect();

        Frame {
            width: WIDTH,
            height: HEIGHT,
            pixels,
        }
    }
}

/// Time of a frame in seconds. The time starts again after two minutes to keep its precision.
///
/// All mode frequencies have complete cycles in that time, so there is no jump.
fn seconds(time: usize) -> f32 {
    real(time % 14_400) / RATE
}

/// Evaluates `value` at each pixel in parallel, in row-major order.
fn pixels<T: Send>(value: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    (0..WIDTH * HEIGHT)
        .into_par_iter()
        .map(|pixel| value(pixel % WIDTH, pixel / WIDTH))
        .collect()
}

/// Averages the rays of each pixel with a soft lens blur.
///
/// The blur removes detail near the sampling limit. Sub-pixel motion is then exact.
fn develop(hits: &[Hit]) -> Vec<f32> {
    let columns = WIDTH * OVERSAMPLING;
    let rows = HEIGHT * OVERSAMPLING;

    pixels(|x, y| {
        let (mut sum, mut total) = (0.0, 0.0);

        for row in (y * OVERSAMPLING).saturating_sub(1)..((y + 1) * OVERSAMPLING + 1).min(rows) {
            for column in
                (x * OVERSAMPLING).saturating_sub(1)..((x + 1) * OVERSAMPLING + 1).min(columns)
            {
                let center = vec2(real(x), real(y)) * real(OVERSAMPLING) + 1.0;
                let offset = vec2(real(column), real(row)) - center;
                let weight = (3.0 - offset.abs()).element_product();
                sum += weight * hits[row * columns + column].brightness;
                total += weight;
            }
        }

        255.0 * sum / total
    })
}

/// Returns the hit nearest to the camera in the area around a pixel.
///
/// The motion of a part thus covers its outline and two pixels around it. Without this margin,
/// the outline of a part would stay at rest.
fn nearest_hit(hits: &[Hit], x: usize, y: usize) -> Hit {
    /// Size of the margin in rays.
    const MARGIN: usize = 2 * OVERSAMPLING;

    let columns = WIDTH * OVERSAMPLING;
    let center = [x, y].map(|axis| axis * OVERSAMPLING + OVERSAMPLING / 2);
    let rows =
        center[1].saturating_sub(MARGIN)..(center[1] + MARGIN + 1).min(HEIGHT * OVERSAMPLING);

    rows.flat_map(|row| {
        let columns_near = center[0].saturating_sub(MARGIN)..(center[0] + MARGIN + 1).min(columns);
        columns_near.map(move |column| row * columns + column)
    })
    .map(|ray| hits[ray])
    .fold(hits[center[1] * columns + center[0]], |best, hit| {
        if hit.depth < best.depth { hit } else { best }
    })
}

/// Reads the photo at a sub-pixel position with Catmull-Rom interpolation.
fn interpolate(photo: &[f32], position: Vec2) -> f32 {
    let position = position.clamp(Vec2::ONE, vec2(real(WIDTH), real(HEIGHT)) - 3.001);
    let corner = position.floor();
    let [along_x, along_y] = (position - corner).to_array().map(catmull_rom);
    let first = (index(corner.y) - 1) * WIDTH + index(corner.x) - 1;

    along_y
        .iter()
        .enumerate()
        .map(|(row, weight)| {
            let start = first + row * WIDTH;
            let line: f32 = photo[start..start + 4]
                .iter()
                .zip(along_x)
                .map(|(value, weight)| value * weight)
                .sum();

            line * weight
        })
        .sum()
}

/// Weights of four neighbor samples for a position `t` between the two middle samples.
fn catmull_rom(t: f32) -> [f32; 4] {
    [
        0.5 * t * (t * (2.0 - t) - 1.0),
        f32::midpoint(t * t * (3.0 * t - 5.0), 2.0),
        0.5 * t * (t * (4.0 - 3.0 * t) + 1.0),
        0.5 * t * t * (t - 1.0),
    ]
}

/// Returns a random value with a mean of 0 and a standard deviation of 1.
///
/// The value depends only on the frame number and the pixel. Each frame is thus repeatable.
fn gaussian(time: usize, pixel: usize) -> f32 {
    /// Standard deviation of the number of set bits in 64 random bits.
    const DEVIATION: f32 = 4.0;

    // Steps of the `SplitMix64` generator.
    let mut bits = ((time as u64) << 32 | pixel as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    bits ^= bits >> 31;

    (real(bits.count_ones() as usize) - 32.0) / DEVIATION
}
