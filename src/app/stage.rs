//! The large picture: source and amplified video with a wipe between them.

use eframe::egui::{
    Align2, Color32, ColorImage, CursorIcon, Id, Painter, Rect, Sense, Stroke, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};

use super::theme::{self, BACKGROUND, BONE, SIGNAL};
use crate::frame::Frame;
use crate::measure;
use crate::num::{index, real};
use crate::player::View;

/// Distance from the wipe line, in points, in which the pointer gets the line.
const WIPE_REACH: f32 = 16.0;

/// The part of the image area that a texture covers.
const FULL: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

/// The picture area with its textures.
pub struct Stage {
    /// Source video.
    source: TextureHandle,
    /// Amplified video.
    amplified: TextureHandle,
    /// Horizontal position of the wipe from 0 to 1. The source is on the left side.
    wipe: f32,
}

impl Stage {
    /// Makes the textures for the first frame.
    pub fn new(ui: &Ui, view: &View) -> Self {
        let load = |name: &str, frame| {
            ui.ctx()
                .load_texture(name, image(frame), TextureOptions::LINEAR)
        };

        Self {
            source: load("source", &view.source),
            amplified: load("amplified", &view.amplified),
            wipe: 0.22,
        }
    }

    /// Shows the next frame.
    pub fn update(&mut self, view: &View) {
        self.source.set(image(&view.source), TextureOptions::LINEAR);
        self.amplified
            .set(image(&view.amplified), TextureOptions::LINEAR);
    }

    /// Draws the picture in `space`. A click moves `probe`, and a drag moves the wipe.
    pub fn show(&mut self, ui: &mut Ui, space: Rect, probe: &mut [usize; 2], gain: f32) {
        let size = self.source.resolution_vec2();
        let scale = (space.width() / size.x).min(space.height() / size.y);
        let area = Rect::from_center_size(space.center(), size * scale);

        // The wipe handle is above the picture, so it must come second.
        self.place_probe(ui, area, scale, probe);
        self.move_wipe(ui, area);

        let painter = ui.painter_at(area);
        let line = area.left() + self.wipe * area.width();

        painter.image(self.source.id(), area, FULL, Color32::WHITE);
        painter
            .with_clip_rect(Rect::from_x_y_ranges(line..=area.right(), area.y_range()))
            .image(self.amplified.id(), area, FULL, Color32::WHITE);

        draw_probe(&painter, area, scale, *probe);
        draw_wipe(&painter, area, line);
        draw_label(
            &painter.with_clip_rect(Rect::from_x_y_ranges(area.left()..=line, area.y_range())),
            Align2::LEFT_TOP,
            area,
            "Camera",
            BONE,
        );
        draw_label(
            &painter.with_clip_rect(Rect::from_x_y_ranges(line..=area.right(), area.y_range())),
            Align2::RIGHT_TOP,
            area,
            &format!("Amplified {gain:.0}×"),
            SIGNAL,
        );
    }

    /// Lets the user click the picture to move the probe.
    fn place_probe(&self, ui: &Ui, area: Rect, scale: f32, probe: &mut [usize; 2]) {
        let response = ui.interact(area, Id::unique("probe"), Sense::click());
        let line = area.left() + self.wipe * area.width();

        if let Some(position) = response.interact_pointer_pos()
            && response.clicked()
            && (position.x - line).abs() > WIPE_REACH
        {
            let point = (position - area.min) / scale;
            let [width, height] = self.source.resolution();
            *probe = [
                index(point.x).min(width - 1),
                index(point.y).min(height - 1),
            ];
        }
    }

    /// Lets the user drag the wipe line.
    fn move_wipe(&mut self, ui: &Ui, area: Rect) {
        let line = area.left() + self.wipe * area.width();
        let handle = Rect::from_x_y_ranges(line - WIPE_REACH..=line + WIPE_REACH, area.y_range());
        let response = ui
            .interact(handle, Id::unique("wipe"), Sense::drag())
            .on_hover_cursor(CursorIcon::ResizeHorizontal);

        if let Some(position) = response.interact_pointer_pos()
            && response.dragged()
        {
            self.wipe = ((position.x - area.left()) / area.width()).clamp(0.0, 1.0);
        }
    }
}

/// Converts a frame to a texture image.
fn image(frame: &Frame) -> ColorImage {
    ColorImage::from_gray([frame.width, frame.height], &frame.pixels)
}

/// Draws the wipe line and its handle.
fn draw_wipe(painter: &Painter, area: Rect, x: f32) {
    painter.vline(x, area.y_range(), Stroke::new(2.0, SIGNAL));

    let center = pos2(x, area.bottom() - 40.0);
    painter.circle_filled(center, 15.0, SIGNAL);

    for side in [-1.0, 1.0] {
        let tip = center + vec2(8.0 * side, 0.0);
        let back = -5.0 * side;
        painter.line(
            vec![tip + vec2(back, -5.0), tip, tip + vec2(back, 5.0)],
            Stroke::new(2.0, BACKGROUND),
        );
    }
}

/// Draws the corners of the measurement window.
fn draw_probe(painter: &Painter, area: Rect, scale: f32, probe: [usize; 2]) {
    let center = area.min + vec2(real(probe[0]), real(probe[1])) * scale;
    let radius = real(measure::RADIUS) * scale;

    // A dark line below the bright line keeps the marker visible on all backgrounds.
    for (width, color) in [(4.0, Color32::from_black_alpha(150)), (1.8, BONE)] {
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let corner = center + vec2(x, y) * radius;
            let arm = radius * 0.45;
            painter.line(
                vec![
                    corner - vec2(x * arm, 0.0),
                    corner,
                    corner - vec2(0.0, y * arm),
                ],
                Stroke::new(width, color),
            );
        }

        painter.circle_filled(center, width, color);
    }
}

/// Draws the name of one video in the top corner `align` of `area`.
fn draw_label(painter: &Painter, align: Align2, area: Rect, text: &str, color: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), theme::heavy(20.0), color);
    let frame = align.align_size_within_rect(galley.size() + vec2(20.0, 10.0), area.shrink(12.0));

    painter.rect_filled(frame, 3.0, BACKGROUND.gamma_multiply(0.85));
    painter.galley(frame.min + vec2(10.0, 5.0), galley, color);
}
