//! Geometry of the pump room as signed distance functions.
//!
//! One unit is one meter. The x axis points to the right, the y axis points up, and the z axis
//! points away from the camera. The floor is at `y = 0`.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3, vec2, vec3};

use crate::num::real;

/// Axis of the motor and the pump: height above the floor.
const SHAFT_HEIGHT: f32 = 1.05;

/// Horizontal position of the pump and of the discharge riser.
pub const RISER_X: f32 = 0.62;

/// Height of the overhead pipe.
const OVERHEAD_HEIGHT: f32 = 2.82;

/// Center of the valve handwheel.
pub const WHEEL_CENTER: Vec3 = vec3(RISER_X, 2.16, -0.52);

/// Center of the pressure gauge dial.
pub const GAUGE_CENTER: Vec3 = vec3(1.78, 1.78, -0.12);

/// Outer radius of the pressure gauge.
const GAUGE_RADIUS: f32 = 0.23;

/// Center of the motor.
pub const MOTOR_CENTER: Vec3 = vec3(-1.45, SHAFT_HEIGHT, 0.0);

/// A rigid or flexible part of the machine. Each part vibrates in its own way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Walls, floor and everything that does not move.
    Room,
    /// Electric motor with its feet.
    Motor,
    /// Centrifugal pump with its bearing housing.
    Pump,
    /// Suction and discharge pipes, and the valve body.
    Pipe,
    /// Handwheel of the valve.
    Wheel,
    /// Pressure gauge on the suction pipe.
    Gauge,
}

/// Surface type. It controls the brightness and the texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Brick wall with mortar joints.
    Brick,
    /// Stained concrete.
    Concrete,
    /// Dark machine paint with chips.
    DarkPaint,
    /// Bright pipe paint with chips.
    LightPaint,
    /// Bare, worn steel.
    Steel,
    /// Printed face of the pressure gauge.
    Dial,
}

/// The nearest surface to a point.
#[derive(Clone, Copy, Debug)]
pub struct Surface {
    /// Distance to the surface in meters. Negative values are inside.
    pub distance: f32,
    /// The part that owns the surface.
    pub part: Part,
    /// The surface type.
    pub material: Material,
}

impl Surface {
    /// Makes a surface.
    const fn new(distance: f32, part: Part, material: Material) -> Self {
        Self {
            distance,
            part,
            material,
        }
    }

    /// Returns the nearer one of two surfaces.
    const fn or(self, other: Self) -> Self {
        if other.distance < self.distance {
            other
        } else {
            self
        }
    }
}

/// Returns the nearest surface to `p`.
#[must_use]
pub fn surface(p: Vec3) -> Surface {
    room(p)
        .or(tank(p))
        .or(skid(p))
        .or(motor(p))
        .or(pump(p))
        .or(suction(p))
        .or(discharge(p))
        .or(wheel(p))
        .or(gauge(p))
}

/// Distance to a round-edged cylinder at the origin.
///
/// `axial` is the position along the axis and `radial` is the distance from the axis.
fn cylinder(axial: f32, radial: f32, radius: f32, half_length: f32, round: f32) -> f32 {
    let corner = vec2(radial - radius, axial.abs() - half_length) + round;

    corner.max_element().min(0.0) + corner.max(Vec2::ZERO).length() - round
}

/// Distance to a round-edged box at the origin.
fn cuboid(p: Vec3, half_size: Vec3, round: f32) -> f32 {
    let corner = p.abs() - half_size + round;

    corner.max_element().min(0.0) + corner.max(Vec3::ZERO).length() - round
}

/// Turns `radial` into the first one of `count` equal sectors around the axis.
fn sector(radial: Vec2, count: usize) -> Vec2 {
    let step = TAU / real(count);
    let angle = radial.to_angle();

    Vec2::from_angle(angle - step * (angle / step).round()) * radial.length()
}

/// Distance to a pipe flange with a ring of bolts.
fn flange(axial: f32, radial: Vec2, radius: f32) -> f32 {
    let disc = cylinder(axial, radial.length(), radius, 0.045, 0.008);
    let bolt = sector(radial, 8) - vec2(radius * 0.82, 0.0);
    let bolts = cylinder(axial, bolt.length(), 0.026, 0.085, 0.006);

    disc.min(bolts)
}

/// Returns the distance to a bounding box if `p` is far from it.
///
/// The bounding box distance is never larger than the distance to the part. A ray can thus
/// skip the exact geometry.
fn far_from(p: Vec3, center: Vec3, half_size: Vec3) -> Option<f32> {
    let distance = cuboid(p - center, half_size, 0.0);

    (distance > 0.25).then_some(distance)
}

/// Back wall, floor, concrete plinth and a conduit on the wall.
fn room(p: Vec3) -> Surface {
    let wall = Surface::new(1.9 - p.z, Part::Room, Material::Brick);
    let floor = p.y;
    let plinth = cuboid(p - vec3(-0.45, 0.08, 0.0), vec3(1.95, 0.12, 0.72), 0.02);
    let concrete = Surface::new(floor.min(plinth), Part::Room, Material::Concrete);

    let conduit = cylinder(p.x, vec2(p.y - 2.45, p.z - 1.78).length(), 0.045, 8.0, 0.0);
    let drop = cylinder(
        p.y - 1.2,
        vec2(p.x - 2.75, p.z - 1.78).length(),
        0.045,
        1.25,
        0.0,
    );
    let cabinet = cuboid(p - vec3(2.75, 1.35, 1.75), vec3(0.3, 0.42, 0.16), 0.02);
    let fixtures = Surface::new(
        conduit.min(drop).min(cabinet),
        Part::Room,
        Material::LightPaint,
    );

    wall.or(concrete).or(fixtures)
}

/// Riveted storage tank in the background.
fn tank(p: Vec3) -> Surface {
    let center = vec3(-2.35, 1.3, 1.05);

    if let Some(distance) = far_from(p, center, vec3(0.8, 1.4, 0.8)) {
        return Surface::new(distance, Part::Room, Material::DarkPaint);
    }

    let q = p - center;
    let radial = vec2(q.x, q.z);
    let shell = cylinder(q.y, radial.length(), 0.7, 1.3, 0.12);

    // Two riveted straps repeat along the height.
    let strap_y = q.y - 0.62 * (q.y / 0.62).round().clamp(-1.0, 1.0);
    let strap = cylinder(strap_y, radial.length(), 0.715, 0.07, 0.004);
    let rivet = sector(radial, 36) - vec2(0.715, 0.0);
    let rivets = vec3(rivet.x, rivet.y, strap_y.abs() - 0.045).length() - 0.02;

    Surface::new(
        shell.min(strap).min(rivets),
        Part::Room,
        Material::DarkPaint,
    )
}

/// Steel base frame of the motor and the pump.
fn skid(p: Vec3) -> Surface {
    let q = p - vec3(-0.45, 0.29, 0.0);
    let top = cuboid(q - vec3(0.0, 0.08, 0.0), vec3(1.8, 0.025, 0.56), 0.006);
    let web = cuboid(q, vec3(1.78, 0.09, 0.46), 0.006);
    let foot = cuboid(q + vec3(0.0, 0.075, 0.0), vec3(1.8, 0.02, 0.56), 0.006);

    Surface::new(top.min(web).min(foot), Part::Room, Material::DarkPaint)
}

/// Electric motor with cooling fins, end bells, terminal box and feet.
fn motor(p: Vec3) -> Surface {
    if let Some(distance) = far_from(p, MOTOR_CENTER, vec3(1.25, 0.8, 0.6)) {
        return Surface::new(distance, Part::Motor, Material::DarkPaint);
    }

    let q = p - MOTOR_CENTER;
    let radial = vec2(q.y, q.z);
    let radius = radial.length();

    let body = cylinder(q.x, radius, 0.46, 0.62, 0.02);
    let fin = sector(radial, 40);
    let fins = cuboid(
        vec3(q.x, fin.x - 0.49, fin.y),
        vec3(0.56, 0.055, 0.011),
        0.004,
    );
    let bells = cylinder(q.x.abs() - 0.66, radius, 0.54, 0.07, 0.03);
    let cowl = cylinder(q.x + 0.86, radius, 0.47, 0.16, 0.08);
    let terminal_box = cuboid(q - vec3(0.12, 0.6, -0.08), vec3(0.24, 0.12, 0.2), 0.02);
    let eye = vec2(vec2(q.x + 0.4, q.y - 0.62).length() - 0.07, q.z).length() - 0.02;
    let feet = cuboid(
        vec3(q.x.abs() - 0.45, q.y + 0.52, q.z),
        vec3(0.13, 0.14, 0.44),
        0.015,
    );
    let painted = [fins, bells, cowl, terminal_box, eye, feet]
        .into_iter()
        .fold(body, f32::min);

    let shaft = cylinder(q.x - 0.92, radius, 0.075, 0.3, 0.005);

    // The fins are thin. A shorter step prevents that a ray jumps over them.
    Surface::new(painted * 0.9, Part::Motor, Material::DarkPaint).or(Surface::new(
        shaft,
        Part::Motor,
        Material::Steel,
    ))
}

/// Centrifugal pump: coupling guard, bearing housing, volute and bolted cover.
fn pump(p: Vec3) -> Surface {
    let center = vec3(RISER_X, SHAFT_HEIGHT, 0.0);

    if let Some(distance) = far_from(p, center - vec3(0.45, 0.1, 0.0), vec3(0.95, 0.72, 0.62)) {
        return Surface::new(distance, Part::Pump, Material::LightPaint);
    }

    let q = p - center;
    let radial = vec2(q.y, q.z);
    let radius = radial.length();

    let guard = cylinder(q.x + 1.02, radius, 0.23, 0.17, 0.02);
    let housing = cylinder(q.x + 0.6, radius, 0.21, 0.24, 0.04);
    let ribs = cuboid(q + vec3(0.6, 0.36, 0.0), vec3(0.13, 0.3, 0.05), 0.01);
    let frame = cylinder(q.x + 0.3, radius, 0.34, 0.07, 0.02);
    let pedestal = cuboid(q + vec3(0.05, 0.5, 0.0), vec3(0.26, 0.17, 0.36), 0.03);
    let spiral = vec2((radius - 0.3).max(0.0), q.x).length() - 0.23;
    let cover = flange(q.x - 0.02, radial, 0.6);
    let neck = cylinder(q.y - 0.55, vec2(q.x, q.z).length(), 0.17, 0.2, 0.02);
    let painted = [housing, ribs, frame, pedestal, cover, neck]
        .into_iter()
        .fold(spiral, f32::min);

    Surface::new(painted, Part::Pump, Material::LightPaint).or(Surface::new(
        guard,
        Part::Pump,
        Material::Steel,
    ))
}

/// Suction pipe from the pump to the right side of the image.
fn suction(p: Vec3) -> Surface {
    let q = p - vec3(RISER_X, SHAFT_HEIGHT, 0.0);

    if let Some(distance) = far_from(p, vec3(3.6, SHAFT_HEIGHT, 0.0), vec3(2.8, 0.35, 0.35)) {
        return Surface::new(distance, Part::Pipe, Material::LightPaint);
    }

    let radial = vec2(q.y, q.z);
    let pipe = cylinder(q.x - 3.2, radial.length(), 0.17, 3.0, 0.0);
    let joints = [0.36, 0.47, 1.75, 1.86]
        .into_iter()
        .map(|x| flange(q.x - x, radial, 0.29))
        .fold(pipe, f32::min);

    Surface::new(joints, Part::Pipe, Material::LightPaint)
}

/// Discharge riser with the valve body, the elbow and the overhead pipe.
fn discharge(p: Vec3) -> Surface {
    /// Radius of the elbow center line.
    const BEND: f32 = 0.34;
    /// Outer radius of the pipe.
    const RADIUS: f32 = 0.145;

    if let Some(distance) = far_from(p, vec3(3.1, 2.3, 0.0), vec3(2.8, 0.82, 0.4)) {
        return Surface::new(distance, Part::Pipe, Material::LightPaint);
    }

    let q = p - vec3(RISER_X, 0.0, 0.0);
    let radial = vec2(q.x, q.z);
    let top = OVERHEAD_HEIGHT - BEND;

    let riser = cylinder(
        q.y - f32::midpoint(1.6, top),
        radial.length(),
        RADIUS,
        (top - 1.6) / 2.0,
        0.0,
    );
    let overhead = vec2(q.y - OVERHEAD_HEIGHT, q.z);
    let run = cylinder(q.x - BEND - 3.0, overhead.length(), RADIUS, 3.0, 0.0);
    let corner = vec2(q.x - BEND, q.y - top);
    let elbow = if corner.x < 0.0 && corner.y > 0.0 {
        vec2(corner.length() - BEND, q.z).length() - RADIUS
    } else {
        f32::INFINITY
    };
    let pipes = riser.min(run).min(elbow);

    let joints = [1.78, 1.88, 2.42]
        .into_iter()
        .map(|y| flange(q.y - y, radial, 0.25))
        .chain([0.5, 1.62, 1.72].map(|x| flange(q.x - x, overhead, 0.25)))
        .fold(pipes, f32::min);

    let valve = q - vec3(0.0, WHEEL_CENTER.y, 0.0);
    let body = (valve * vec3(1.0, 0.8, 1.0)).length() - 0.215;
    let bonnet = cylinder(
        valve.z + 0.2,
        vec2(valve.x, valve.y).length(),
        0.13,
        0.13,
        0.015,
    );
    let painted = Surface::new(
        joints.min(body).min(bonnet),
        Part::Pipe,
        Material::LightPaint,
    );

    let stem = cylinder(
        valve.z + 0.4,
        vec2(valve.x, valve.y).length(),
        0.03,
        0.18,
        0.004,
    );

    painted.or(Surface::new(stem, Part::Pipe, Material::Steel))
}

/// Valve handwheel with five spokes. It faces the camera.
fn wheel(p: Vec3) -> Surface {
    let q = p - WHEEL_CENTER;
    let radial = vec2(q.x, q.y);
    let rim = vec2(radial.length() - 0.27, q.z).length() - 0.028;
    let spoke = sector(radial, 5);
    let spokes = cuboid(
        vec3(spoke.x - 0.14, spoke.y, q.z),
        vec3(0.13, 0.016, 0.014),
        0.008,
    );
    let hub = cylinder(q.z, radial.length(), 0.06, 0.04, 0.01);

    Surface::new(rim.min(spokes).min(hub), Part::Wheel, Material::DarkPaint)
}

/// Pressure gauge on a thin stem above the suction pipe. It faces the camera.
fn gauge(p: Vec3) -> Surface {
    let q = p - GAUGE_CENTER;
    let radial = vec2(q.x, q.y).length();

    let stem = cylinder(q.y + 0.36, vec2(q.x, q.z - 0.08).length(), 0.028, 0.25, 0.0);
    let nut = cylinder(
        q.y + 0.5,
        vec2(q.x, q.z - 0.08).length(),
        0.055,
        0.04,
        0.008,
    );
    let case = cylinder(q.z - 0.05, radial, GAUGE_RADIUS, 0.07, 0.015);
    let bezel = vec2(radial - GAUGE_RADIUS + 0.01, q.z + 0.02).length() - 0.022;
    let dial = cylinder(q.z - 0.04, radial, GAUGE_RADIUS - 0.02, 0.065, 0.0);

    Surface::new(
        stem.min(nut).min(case).min(bezel),
        Part::Gauge,
        Material::Steel,
    )
    .or(Surface::new(dial, Part::Gauge, Material::Dial))
}

/// Ink coverage of the gauge print at `p`, from 0 to 1: scale marks and the needle.
#[must_use]
pub fn dial_print(p: Vec3) -> f32 {
    /// Angle of the needle in radians.
    const NEEDLE_ANGLE: f32 = 2.2;

    let q = vec2(p.x - GAUGE_CENTER.x, p.y - GAUGE_CENTER.y) / GAUGE_RADIUS;
    let mark = sector(q, 24);
    let is_bottom = q.y < -0.5 && q.x.abs() < 0.45;
    let marks = !is_bottom && mark.y.abs() < 0.022 && (0.62..0.82).contains(&mark.x);

    let needle = Vec2::from_angle(-NEEDLE_ANGLE).rotate(q);
    let pointer = (-0.2..0.7).contains(&needle.x) && needle.y.abs() < 0.05 - 0.05 * needle.x;
    let hub = q.length() < 0.1;

    if marks || pointer || hub { 0.95 } else { 0.0 }
}
