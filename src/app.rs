//! The user interface.

mod scope;
mod stage;
mod theme;

use std::ops::RangeInclusive;
use std::sync::Arc;

use eframe::CreationContext;
use eframe::egui::{
    Align, CentralPanel, DragValue, Frame, Key, Layout, Margin, Panel, RichText, Slider, Ui, Vec2,
    vec2,
};

use crate::amplify::Passband;
use crate::num::real;
use crate::player::{self, Controls, HISTORY, Input, Link, PLAYBACK_RATE, View};
use crate::scene::{self, MODES};
use stage::Stage;
use theme::{BACKGROUND, BONE, MUTED, SIGNAL};

/// Largest amplification that the user can select.
const MAX_GAIN: f32 = 60.0;

/// Height of the plots in points.
const PLOT_HEIGHT: f32 = 124.0;

/// The application window.
pub struct App {
    /// Connection to the background thread.
    link: Arc<Link>,
    /// Settings that the user sees.
    controls: Controls,
    /// The passband that the player uses.
    sent_passband: Passband,
    /// Frame rate of the camera in Hz.
    rate: f32,
    /// If true, the input is the pump room with its known vibrations.
    is_scene: bool,
    /// The picture area. `None` until the first frame is ready.
    stage: Option<Stage>,
    /// Measurements of the newest frame.
    trace: Vec<f32>,
    /// Spectrum of the newest frame.
    spectrum: Vec<f32>,
}

impl App {
    /// Installs the style and starts the player.
    #[must_use]
    pub fn new(creation: &CreationContext<'_>, input: Input) -> Self {
        theme::install(&creation.egui_ctx);

        let rate = input.rate();
        let is_scene = matches!(input, Input::Scene);
        let probe = match &input {
            Input::Scene => MODES[0].probe,
            Input::Clip { frames, .. } => [frames[0].width / 2, frames[0].height / 2],
        };
        let controls = Controls {
            gain: 25.0,
            passband: player::wide_passband(rate),
            probe,
            is_playing: true,
        };
        let ctx = creation.egui_ctx.clone();

        Self {
            link: player::start(input, controls, move || ctx.request_repaint()),
            controls,
            sent_passband: controls.passband,
            rate,
            is_scene,
            stage: None,
            trace: Vec::new(),
            spectrum: Vec::new(),
        }
    }

    /// Shows a new frame from the player.
    fn receive(&mut self, ui: &Ui, view: View) {
        match &mut self.stage {
            Some(stage) => stage.update(&view),
            None => self.stage = Some(Stage::new(ui, &view)),
        }

        self.trace = view.trace;
        self.spectrum = view.spectrum;
    }

    /// Sends the settings to the player.
    ///
    /// A new passband restarts the filter. During a drag, the player keeps the old passband.
    fn send_controls(&mut self, ui: &Ui) {
        if !ui.ctx().egui_is_using_pointer() {
            self.sent_passband = self.controls.passband;
        }

        self.link.set_controls(Controls {
            passband: self.sent_passband,
            ..self.controls
        });
    }

    /// Title, playback information and the pause button.
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Motion magnification");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.controls.is_playing {
                    "Pause"
                } else {
                    "Play"
                };
                let is_space = ui.input(|input| input.key_pressed(Key::Space))
                    && ui.memory(|memory| memory.focused().is_none());

                if ui.button(label).clicked() || is_space {
                    self.controls.is_playing = !self.controls.is_playing;
                }

                let slowdown = self.rate / PLAYBACK_RATE;
                let text = format!("{:.0} fps camera, shown {slowdown:.0}× slower", self.rate);
                ui.label(RichText::new(text).color(MUTED));
            });
        });
    }

    /// Buttons that isolate one vibration of the pump room.
    fn mode_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Isolate").color(MUTED));
            let everything = player::wide_passband(self.rate);

            if mode_button(ui, "All motion", self.controls.passband == everything) {
                self.controls.passband = everything;
            }

            for mode in self.is_scene.then_some(&MODES).into_iter().flatten() {
                let text = format!("{}  {} Hz", mode.name, mode.frequency);

                if mode_button(ui, &text, self.controls.passband == mode.passband) {
                    self.controls.passband = mode.passband;
                    self.controls.probe = mode.probe;
                }
            }
        });
    }

    /// The three columns below the picture: gain, frequencies and measured motion.
    fn deck(&mut self, ui: &mut Ui) {
        let gap = 28.0;
        let gain_width = 210.0;
        let plot_width = (ui.available_width() - gain_width - 2.0 * gap) / 2.0;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            column(ui, gain_width, |ui| self.gain_column(ui));
            column(ui, plot_width, |ui| self.frequency_column(ui));
            column(ui, plot_width, |ui| self.motion_column(ui));
        });
    }

    /// The amplification as a large number with a slider.
    fn gain_column(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| ui.label("Amplification"));
        ui.label(
            RichText::new(format!("{:.0}×", self.controls.gain))
                .font(theme::heavy(76.0))
                .color(SIGNAL),
        );
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(Slider::new(&mut self.controls.gain, 0.0..=MAX_GAIN).show_value(false));
    }

    /// The spectrum at the probe with the passband.
    fn frequency_column(&mut self, ui: &mut Ui) {
        let highest = player::highest_frequency(self.rate);
        let gap = scope::min_width(highest);
        let Passband { low, high } = &mut self.controls.passband;

        ui.horizontal(|ui| {
            ui.label("Frequencies");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                frequency_field(ui, high, *low + gap..=highest);
                ui.label(RichText::new("to").color(MUTED));
                frequency_field(ui, low, gap..=*high - gap);
            });
        });

        let size = vec2(ui.available_width(), PLOT_HEIGHT);
        scope::spectrum(
            ui,
            size,
            &self.spectrum,
            highest,
            &mut self.controls.passband,
        );
    }

    /// The measured motion at the probe.
    fn motion_column(&self, ui: &mut Ui) {
        let peak = self
            .trace
            .iter()
            .fold(0.0_f32, |peak, value| peak.max(value.abs()));

        ui.horizontal(|ui| {
            ui.label("Real motion at the marker");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = format!("±{peak:.2} pixels");
                ui.label(RichText::new(text).font(theme::heavy(20.0)).color(BONE));
            });
        });

        let size = vec2(ui.available_width(), PLOT_HEIGHT);
        scope::trace(ui, size, &self.trace, real(HISTORY) / self.rate);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Some(view) = self.link.take_view() {
            self.receive(ui, view);
        }

        if self.stage.is_none() {
            loading(ui);
            return;
        }

        let frame = Frame::new()
            .fill(BACKGROUND)
            .inner_margin(Margin::symmetric(20, 12));

        Panel::top("header")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui));
        Panel::bottom("deck")
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                self.mode_buttons(ui);
                ui.add_space(6.0);
                self.deck(ui);
            });
        CentralPanel::no_frame().show(ui, |ui| {
            let space = ui.max_rect();

            if let Some(stage) = &mut self.stage {
                stage.show(ui, space, &mut self.controls.probe, self.controls.gain);
            }
        });

        self.send_controls(ui);
    }
}

/// Message until the first frame is ready.
fn loading(ui: &mut Ui) {
    CentralPanel::default().show(ui, |ui| {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("The camera takes a photo of the pump room…")
                    .font(theme::heavy(28.0)),
            );
        });
    });
    ui.ctx().request_repaint_after_secs(0.2);
}

/// A number field for one corner of the passband, in Hz.
fn frequency_field(ui: &mut Ui, value: &mut f32, range: RangeInclusive<f32>) {
    ui.add(
        DragValue::new(value)
            .speed((range.end() - range.start()) / 300.0)
            .range(range)
            .fixed_decimals(1)
            .suffix(" Hz"),
    );
}

/// A button that shows if its vibration is active. Returns true after a click.
fn mode_button(ui: &mut Ui, text: &str, is_active: bool) -> bool {
    let color = if is_active { BACKGROUND } else { BONE };

    ui.selectable_label(is_active, RichText::new(text).color(color))
        .clicked()
}

/// Adds a column with a fixed width.
fn column(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.x = 10.0;
        add_contents(ui);
    });
}

/// Returns the window size in points that shows the pump room without borders.
#[must_use]
pub fn window_size() -> Vec2 {
    let width = 1240.0;

    vec2(
        width,
        width * real(scene::HEIGHT) / real(scene::WIDTH) + 306.0,
    )
}
