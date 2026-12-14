//! Background thread that plays the input through the amplifier.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::amplify::{Amplifier, Passband};
use crate::frame::Frame;
use crate::measure;
use crate::num::real;
use crate::scene::{self, Scene};

/// Number of frames per second on the screen. A fast camera thus plays in slow motion.
pub const PLAYBACK_RATE: f32 = 24.0;

/// Number of frames that the measurement at the probe uses.
pub const HISTORY: usize = 240;

/// Number of frequencies in the measured spectrum.
const BINS: usize = 181;

/// The video that the player shows.
pub enum Input {
    /// The simulated pump room.
    Scene,
    /// A video file.
    Clip {
        /// All frames. They have the same size, and there is at least one.
        frames: Vec<Frame>,
        /// Frame rate of the camera in Hz. The file does not always have the correct value.
        rate: f32,
    },
}

impl Input {
    /// Frame rate of the camera in Hz.
    #[must_use]
    pub const fn rate(&self) -> f32 {
        match self {
            Self::Scene => scene::RATE,
            Self::Clip { rate, .. } => *rate,
        }
    }
}

/// Settings from the user interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Amplification. A value of 0 shows the source.
    pub gain: f32,
    /// Vibration frequencies to amplify.
    pub passband: Passband,
    /// Position of the measurement in image pixels.
    pub probe: [usize; 2],
    /// If false, the video stops.
    pub is_playing: bool,
}

/// Everything that the user interface shows for one frame.
pub struct View {
    /// The frame from the camera.
    pub source: Frame,
    /// The same frame with amplified motion.
    pub amplified: Frame,
    /// Measured source motion at the probe in pixels, from old to new.
    pub trace: Vec<f32>,
    /// Vibration amplitudes at the probe in pixels, from 0 Hz to [`highest_frequency`].
    pub spectrum: Vec<f32>,
}

/// Highest frequency in the measured spectrum, for a camera with `rate` frames per second.
#[must_use]
pub const fn highest_frequency(rate: f32) -> f32 {
    rate / 4.0
}

/// Connection between the user interface and the background thread.
pub struct Link {
    /// Settings for the next frame.
    controls: Mutex<Controls>,
    /// The newest result. The user interface takes it out.
    view: Mutex<Option<View>>,
}

impl Link {
    /// Changes the settings for the next frame.
    pub fn set_controls(&self, controls: Controls) {
        *lock(&self.controls) = controls;
    }

    /// Returns the newest result. If there is no new result, returns `None`.
    #[must_use]
    pub fn take_view(&self) -> Option<View> {
        lock(&self.view).take()
    }
}

/// Locks a mutex. The data stays valid after a panic, because each write replaces all of it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the background thread. It calls `notify` after each new [`View`].
///
/// The thread stops when the user interface drops its [`Link`].
pub fn start(input: Input, controls: Controls, notify: impl Fn() + Send + 'static) -> Arc<Link> {
    let link = Arc::new(Link {
        controls: Mutex::new(controls),
        view: Mutex::new(None),
    });
    let shared = Arc::downgrade(&link);

    thread::spawn(move || {
        let mut player = Player::new(input, controls);

        while let Some(link) = shared.upgrade() {
            let start = Instant::now();
            let controls = *lock(&link.controls);

            if let Some(view) = player.advance(controls) {
                *lock(&link.view) = Some(view);
                notify();
            }

            drop(link);
            let period = Duration::from_secs_f32(1.0 / PLAYBACK_RATE);
            thread::sleep(period.saturating_sub(start.elapsed()));
        }
    });

    link
}

/// A video source that can make any frame.
enum Source {
    /// The simulated pump room. It never ends.
    Scene(Box<Scene>),
    /// Frames of a video file. They repeat.
    Clip(Vec<Frame>),
}

/// State of the background thread.
struct Player {
    /// The video source.
    source: Source,
    /// Frame rate of the camera in Hz.
    rate: f32,
    /// Number of the next frame.
    time: usize,
    /// The motion amplifier.
    amplifier: Amplifier,
    /// Settings of the previous frame.
    controls: Controls,
    /// Source frames for the measurement, from old to new. At most [`HISTORY`] frames.
    history: VecDeque<Frame>,
    /// The newest output of the amplifier.
    amplified: Frame,
    /// All measurements are relative to this frame.
    reference: Frame,
    /// Motion at the probe for each frame in `history`.
    track: VecDeque<[f32; 2]>,
}

impl Player {
    /// Prepares the video source and the amplifier.
    fn new(input: Input, controls: Controls) -> Self {
        let rate = input.rate();
        let source = match input {
            Input::Scene => Source::Scene(Box::new(Scene::render())),
            Input::Clip { frames, .. } => Source::Clip(frames),
        };
        let reference = match &source {
            Source::Scene(scene) => scene.frame(0),
            Source::Clip(frames) => frames[0].clone(),
        };

        Self {
            source,
            rate,
            time: 0,
            amplifier: Amplifier::new(reference.width, reference.height, rate, controls.passband),
            controls,
            history: VecDeque::with_capacity(HISTORY),
            amplified: reference.clone(),
            reference,
            track: VecDeque::with_capacity(HISTORY),
        }
    }

    /// Shows the next frame.
    ///
    /// If the video is stopped, the frame stays the same. The result is then `None`, unless the
    /// probe moved.
    fn advance(&mut self, controls: Controls) -> Option<View> {
        let previous = std::mem::replace(&mut self.controls, controls);
        let is_probe_moved = controls.probe != previous.probe;

        if is_probe_moved {
            self.measure_again();
        }

        if controls.passband != previous.passband {
            self.amplifier.set_passband(controls.passband, self.rate);
        }

        if controls.is_playing {
            let source = self.next_frame();
            self.amplified = self.amplifier.process(&source, controls.gain);
            self.remember(source);
        }

        (controls.is_playing || is_probe_moved)
            .then(|| self.view())
            .flatten()
    }

    /// Returns the newest frame with its measurements. If there is no frame, returns `None`.
    fn view(&mut self) -> Option<View> {
        let source = self.history.back()?.clone();
        let trace = measure::main_axis(self.track.make_contiguous());

        Some(View {
            spectrum: measure::spectrum(&trace, self.rate, highest_frequency(self.rate), BINS),
            source,
            amplified: self.amplified.clone(),
            trace,
        })
    }

    /// Returns the next source frame. At the end of a clip, the clip and all history restart.
    fn next_frame(&mut self) -> Frame {
        let frame = match &self.source {
            Source::Scene(scene) => scene.frame(self.time),
            Source::Clip(frames) => {
                if self.time >= frames.len() {
                    self.time = 0;
                    self.amplifier.reset();
                    self.history.clear();
                    self.track.clear();
                }

                frames[self.time].clone()
            }
        };
        self.time += 1;

        frame
    }

    /// Adds a frame to the measurement and removes the oldest one if necessary.
    fn remember(&mut self, frame: Frame) {
        if self.history.len() == HISTORY {
            self.history.pop_front();
            self.track.pop_front();
        }

        self.track.push_back(measure::displacement(
            &self.reference,
            &frame,
            self.controls.probe,
        ));
        self.history.push_back(frame);
    }

    /// Measures all frames in the history at the new probe position.
    fn measure_again(&mut self) {
        self.track = self
            .history
            .iter()
            .map(|frame| measure::displacement(&self.reference, frame, self.controls.probe))
            .collect();
    }
}

/// Returns a passband for a camera with `rate` frames per second that includes most vibrations.
#[must_use]
pub fn wide_passband(rate: f32) -> Passband {
    Passband {
        low: rate / 80.0,
        high: real(4) * highest_frequency(rate) / 5.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::MODES;

    /// Each vibration must be strongest at its own probe, and must be smaller than one pixel.
    #[test]
    fn probes_measure_their_vibration() {
        let scene = Scene::render();
        let reference = scene.frame(0);
        let frames: Vec<_> = (0..HISTORY).map(|time| scene.frame(time)).collect();

        for mode in &MODES {
            let motion: Vec<_> = frames
                .iter()
                .map(|frame| measure::displacement(&reference, frame, mode.probe))
                .collect();
            let trace = measure::main_axis(&motion);
            let own = amplitude(&trace, mode.frequency);
            let highest = MODES
                .iter()
                .map(|other| amplitude(&trace, other.frequency))
                .fold(0.0, f32::max);

            assert!(
                own >= highest,
                "{}: {own} px is not the maximum.",
                mode.name
            );
            assert!((0.02..0.3).contains(&own), "{}: {own} px", mode.name);
        }
    }

    /// Returns the vibration amplitude of `trace` at one frequency in Hz.
    fn amplitude(trace: &[f32], frequency: f32) -> f32 {
        measure::spectrum(trace, scene::RATE, frequency, 2)[1]
    }
}
