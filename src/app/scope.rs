//! Plots of the measured motion: the trace and the spectrum.

use eframe::egui::{
    Align2, CursorIcon, Painter, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, remap, vec2,
};

use super::theme::{self, BONE, LINE, MUTED, PANEL, SIGNAL};
use crate::amplify::Passband;
use crate::num::real;
use crate::player::HISTORY;

/// Space below a plot for the scale text, in points.
const SCALE_HEIGHT: f32 = 20.0;

/// Smallest full scale of a plot in pixels of motion. The sensor noise stays small.
const MIN_RANGE: f32 = 0.02;

/// Draws the background of a plot. Returns the plot area and the response for `sense`.
fn canvas(ui: &mut Ui, size: Vec2, sense: Sense) -> (Rect, Response, Painter) {
    let (response, painter) = ui.allocate_painter(size, sense);
    let mut area = response.rect;
    area.max.y -= SCALE_HEIGHT;
    painter.rect_filled(area, 3.0, PANEL);

    (area, response, painter)
}

/// Returns a round full-scale value that is not less than `peak`.
fn full_scale(peak: f32) -> f32 {
    let peak = peak.max(MIN_RANGE);
    let decade = 10.0_f32.powf(peak.log10().floor());

    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|step| step * decade)
        .find(|value| *value >= peak)
        .unwrap_or(peak)
}

/// Shows the motion at the probe over time. `seconds` is the duration of a full trace.
pub fn trace(ui: &mut Ui, size: Vec2, trace: &[f32], seconds: f32) {
    let (area, _, painter) = canvas(ui, size, Sense::hover());
    let range = full_scale(trace.iter().fold(0.0, |peak, value| peak.max(value.abs())));
    let inner = area.shrink2(vec2(0.0, 12.0));

    for level in [-range, 0.0, range] {
        let y = remap(level, -range..=range, inner.bottom()..=inner.top());
        painter.hline(area.x_range(), y, Stroke::new(1.0, LINE));
    }

    let points: Vec<Pos2> = trace
        .iter()
        .enumerate()
        .map(|(time, value)| {
            pos2(
                remap(
                    real(time),
                    0.0..=real(HISTORY - 1),
                    area.left()..=area.right(),
                ),
                remap(*value, -range..=range, inner.bottom()..=inner.top()),
            )
        })
        .collect();
    painter.line(points, Stroke::new(1.8, BONE));

    let scale = |x: f32, align: Align2, text: String| {
        painter.text(
            pos2(x, area.bottom() + 4.0),
            align,
            text,
            theme::text(14.0),
            MUTED,
        );
    };
    scale(area.left(), Align2::LEFT_TOP, format!("±{range:.2} px"));
    scale(area.right(), Align2::RIGHT_TOP, format!("{seconds:.2} s"));
}

/// The part of the passband that the user drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grip {
    /// The lower corner.
    Low,
    /// The upper corner.
    High,
    /// Both corners together.
    Both,
}

/// Shows the vibration frequencies at the probe, from 0 Hz to `highest`.
///
/// The user can drag the passband or one of its corners.
pub fn spectrum(ui: &mut Ui, size: Vec2, spectrum: &[f32], highest: f32, passband: &mut Passband) {
    let (area, response, painter) = canvas(ui, size, Sense::drag());
    let x_of = |frequency: f32| remap(frequency, 0.0..=highest, area.left()..=area.right());

    drag_passband(ui, &response, area, highest, passband);

    let band = Rect::from_x_y_ranges(x_of(passband.low)..=x_of(passband.high), area.y_range());
    painter.rect_filled(band, 0.0, SIGNAL.gamma_multiply(0.16));

    let range = spectrum.iter().copied().fold(MIN_RANGE, f32::max) * 1.1;
    let step = area.width() / real(spectrum.len().max(2) - 1);

    for (bin, &value) in spectrum.iter().enumerate() {
        let x = area.left() + step * real(bin);
        let top = remap(value, 0.0..=range, area.bottom()..=area.top());
        let color = if band.x_range().contains(x) {
            SIGNAL
        } else {
            BONE
        };
        painter.vline(x, top..=area.bottom(), Stroke::new(step * 0.6, color));
    }

    for x in [band.left(), band.right()] {
        painter.vline(x, area.y_range(), Stroke::new(1.5, SIGNAL));
        let grip = Rect::from_center_size(pos2(x, area.center().y), vec2(7.0, 24.0));
        painter.rect_filled(grip, 2.0, SIGNAL);
    }

    for mark in 0..=6_u8 {
        let frequency = highest * f32::from(mark) / 6.0;
        let (align, unit) = match mark {
            0 => (Align2::LEFT_TOP, ""),
            6 => (Align2::RIGHT_TOP, " Hz"),
            _ => (Align2::CENTER_TOP, ""),
        };
        let text = format!("{frequency:.0}{unit}");
        let position = pos2(x_of(frequency), area.bottom() + 4.0);
        painter.text(position, align, text, theme::text(14.0), MUTED);
    }
}

/// Moves the passband with the pointer. The band always stays in the plot.
fn drag_passband(ui: &Ui, response: &Response, area: Rect, highest: f32, passband: &mut Passband) {
    let per_point = highest / area.width();
    let grip_at = |position: Pos2| {
        let frequency = (position.x - area.left()) * per_point;
        let [low, high] = [passband.low, passband.high].map(|edge| (frequency - edge).abs());
        let is_inside = (passband.low..passband.high).contains(&frequency);

        if is_inside && low.min(high) > 9.0 * per_point {
            Grip::Both
        } else if low < high {
            Grip::Low
        } else {
            Grip::High
        }
    };

    if let Some(position) = response.hover_pos() {
        ui.set_cursor_icon(match grip_at(position) {
            Grip::Both => CursorIcon::Grab,
            Grip::Low | Grip::High => CursorIcon::ResizeHorizontal,
        });
    }

    if response.drag_started()
        && let Some(origin) = ui.input(|input| input.pointer.press_origin())
    {
        ui.data_mut(|data| data.insert_temp(response.id, grip_at(origin)));
    }

    if !response.dragged() {
        return;
    }

    let gap = min_width(highest);
    let change = response.drag_delta().x * per_point;

    match ui.data(|data| data.get_temp(response.id)) {
        Some(Grip::Low) => {
            passband.low = (passband.low + change).clamp(gap, passband.high - gap);
        }
        Some(Grip::High) => {
            passband.high = (passband.high + change).clamp(passband.low + gap, highest);
        }
        Some(Grip::Both) => {
            let change = change.clamp(
                (gap - passband.low).min(0.0),
                (highest - passband.high).max(0.0),
            );
            passband.low += change;
            passband.high += change;
        }
        None => {}
    }
}

/// Smallest width of the passband, and its smallest lower corner, in Hz.
#[must_use]
pub const fn min_width(highest: f32) -> f32 {
    highest / 60.0
}
