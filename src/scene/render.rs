//! Ray marcher that takes one photo of the pump room.

use glam::{Vec2, Vec3, vec2, vec3};

use super::geometry::{Material, Part, dial_print, surface};
use crate::num::{real, scramble};

/// Position of the camera in meters.
const CAMERA: Vec3 = vec3(-0.5, 1.95, -7.6);

/// The point at the center of the image.
const TARGET: Vec3 = vec3(0.12, 1.5, 0.0);

/// Focal length as a multiple of the image width.
const FOCAL: f32 = 1.42;

/// Direction from the scene to the main light. The length is not one.
const LIGHT: Vec3 = vec3(-0.55, 0.85, -0.75);

/// Rays stop at this distance in meters.
const FAR: f32 = 16.0;

/// The surface that one camera ray hits.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Position of the surface in meters.
    pub position: Vec3,
    /// Distance from the camera in meters.
    pub depth: f32,
    /// The part that owns the surface.
    pub part: Part,
    /// Brightness from 0 to 1.
    pub brightness: f32,
}

/// Directions of the camera axes.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    /// Direction from the left to the right of the image.
    right: Vec3,
    /// Direction from the bottom to the top of the image.
    up: Vec3,
    /// View direction.
    forward: Vec3,
}

impl Camera {
    /// Points the camera at the machine.
    #[must_use]
    pub fn new() -> Self {
        let forward = (TARGET - CAMERA).normalize();
        let right = Vec3::Y.cross(forward).normalize();

        Self {
            right,
            up: forward.cross(right),
            forward,
        }
    }

    /// Sends a ray through `point` and returns the visible surface.
    ///
    /// The origin of `point` is the image center. One unit is the image width, and the
    /// vertical axis points down.
    #[must_use]
    pub fn shoot(&self, point: Vec2) -> Hit {
        let direction =
            (self.forward * FOCAL + self.right * point.x - self.up * point.y).normalize();
        let depth = march(CAMERA, direction);
        let position = CAMERA + direction * depth;
        let found = surface(position);
        let vignette = 1.0 - 0.9 * point.length_squared();

        Hit {
            position,
            depth,
            part: found.part,
            brightness: shade(position, direction, found.material) * vignette,
        }
    }

    /// Converts a small movement in meters at `depth` to a movement in image widths.
    ///
    /// The vertical axis of the result points down.
    #[must_use]
    pub fn project(&self, movement: Vec3, depth: f32) -> Vec2 {
        vec2(movement.dot(self.right), -movement.dot(self.up)) * (FOCAL / depth)
    }
}

/// Returns the distance from `origin` to the first surface along `direction`.
fn march(origin: Vec3, direction: Vec3) -> f32 {
    let mut depth = 0.0;

    for _ in 0..220 {
        let distance = surface(origin + direction * depth).distance;
        depth += distance * 0.9;

        if distance < 0.000_5 || depth > FAR {
            break;
        }
    }

    depth.min(FAR)
}

/// Returns the light that the surface at `p` sends back along `direction`.
fn shade(p: Vec3, direction: Vec3, material: Material) -> f32 {
    let (albedo, gloss) = finish(p, material);
    let normal = normal(p, material);
    let light = LIGHT.normalize();

    let diffuse = normal.dot(light).max(0.0) * visibility(p + normal * 0.006, light);
    let sky = 0.5 + 0.5 * normal.y;
    let fill = normal.dot(vec3(0.75, 0.15, -0.6)).max(0.0);
    let half = (light - direction).normalize();
    let highlight = normal.dot(half).max(0.0).powi(48) * diffuse.sqrt() * gloss;
    let ambient = occlusion(p, normal) * (0.16 + 0.22 * sky + 0.22 * fill);
    let exposed = 2.1 * (albedo * (diffuse * 0.95 + ambient) + highlight);

    let toned = (exposed * (1.0 + exposed / 5.0) / (1.0 + exposed)).powf(0.66);

    // An S-curve gives the hard contrast of old film.
    toned + 0.9 * (toned * (1.0 - toned) * (toned - 0.36))
}

/// Returns the reflectance and the highlight strength of a surface.
fn finish(p: Vec3, material: Material) -> (f32, f32) {
    let grime = fractal_noise(p * 3.1);
    let detail = fractal_noise(p * 21.0);
    let is_chipped = fractal_noise(p * 13.0 + 7.3) > 0.675;

    match material {
        Material::Brick => brick(p, grime, detail),
        Material::Concrete => (0.16 + 0.26 * grime * (0.5 + detail), 0.02),
        Material::DarkPaint if is_chipped => (0.34 + 0.2 * detail, 0.25),
        Material::DarkPaint => (0.06 + 0.13 * grime + 0.07 * detail, 0.4),
        Material::LightPaint if is_chipped => (0.12 + 0.12 * detail, 0.1),
        Material::LightPaint => (0.26 + 0.34 * grime + 0.18 * detail, 0.3),
        Material::Steel => (0.28 + 0.3 * detail, 0.7),
        Material::Dial => (0.85 * (1.0 - dial_print(p)) + 0.02, 0.05),
    }
}

/// Reflectance of the brick wall. Each brick has its own tone.
fn brick(p: Vec3, grime: f32, detail: f32) -> (f32, f32) {
    /// Size of one brick with its joint in meters.
    const SIZE: Vec2 = vec2(0.36, 0.13);

    let row = (p.y / SIZE.y).floor();
    let column = p.x / SIZE.x + 0.5 * row.rem_euclid(2.0);
    let edge = vec2(
        (column.fract_gl() - 0.5).abs() * SIZE.x,
        ((p.y / SIZE.y).fract_gl() - 0.5).abs() * SIZE.y,
    );
    let is_joint = edge.x > SIZE.x / 2.0 - 0.009 || edge.y > SIZE.y / 2.0 - 0.009;
    let tone = hash(vec3(column.floor(), row, 3.0));

    if is_joint {
        (0.05 + 0.08 * grime, 0.0)
    } else {
        (0.07 + 0.1 * tone + 0.12 * grime * detail, 0.0)
    }
}

/// Returns the surface direction at `p` with small dents from the surface texture.
fn normal(p: Vec3, material: Material) -> Vec3 {
    /// Distance between the samples in meters.
    const STEP: f32 = 0.001;

    let slope =
        |f: &dyn Fn(Vec3) -> f32| Vec3::AXES.map(|axis| f(p + axis * STEP) - f(p - axis * STEP));
    let depth = match material {
        Material::Brick | Material::Concrete => 0.006,
        Material::Dial => 0.0,
        _ => 0.001_6,
    };
    let shape = Vec3::from_array(slope(&|q| surface(q).distance));
    let dents = Vec3::from_array(slope(&|q| fractal_noise(q * 17.0) * depth));

    (shape - dents).normalize_or(Vec3::Y)
}

/// Returns the visible part of the main light at `p`, from 0 to 1.
fn visibility(p: Vec3, light: Vec3) -> f32 {
    let mut depth = 0.01;
    let mut visible: f32 = 1.0;

    for _ in 0..70 {
        let distance = surface(p + light * depth).distance;
        visible = visible.min(14.0 * distance / depth);
        depth += distance.clamp(0.008, 0.4);

        if visible < 0.005 || depth > 7.0 {
            break;
        }
    }

    visible.max(0.0)
}

/// Returns the part of the ambient light that reaches `p`, from 0 to 1.
fn occlusion(p: Vec3, normal: Vec3) -> f32 {
    let blocked: f32 = [0.02, 0.06, 0.14, 0.3]
        .into_iter()
        .map(|height| (height - surface(p + normal * height).distance) * 0.22 / height)
        .sum();

    (1.0 - blocked).clamp(0.0, 1.0)
}

/// Sum of four octaves of noise. The result is from 0 to 1.
fn fractal_noise(p: Vec3) -> f32 {
    [(1.0, 0.5), (2.03, 0.27), (4.1, 0.15), (8.3, 0.08)]
        .into_iter()
        .map(|(scale, weight)| noise(p * scale) * weight)
        .sum()
}

/// Smooth random value from 0 to 1.
fn noise(p: Vec3) -> f32 {
    let cell = p.floor();
    let local = p - cell;
    let blend = local * local * (3.0 - 2.0 * local);

    (0..8)
        .map(|corner| {
            let offset = vec3(
                real(corner & 1),
                real((corner >> 1) & 1),
                real((corner >> 2) & 1),
            );
            let weight = (1.0 - offset) + (2.0 * offset - 1.0) * blend;

            hash(cell + offset) * weight.element_product()
        })
        .sum()
}

/// Random value from 0 to 1 for an integer cell.
fn hash(cell: Vec3) -> f32 {
    let bits = cell
        .as_ivec3()
        .to_array()
        .into_iter()
        .fold(1, |seed, axis| {
            scramble(seed ^ u64::from(axis.cast_unsigned()))
        });
    let [first, second, ..] = bits.to_le_bytes();

    f32::from(u16::from_le_bytes([first, second])) / f32::from(u16::MAX)
}

/// Adds the floored fraction to `f32`. [`f32::fract`] gives negative values below zero.
trait FractGl {
    /// Returns `self - self.floor()`.
    fn fract_gl(self) -> Self;
}

impl FractGl for f32 {
    fn fract_gl(self) -> Self {
        self - self.floor()
    }
}
