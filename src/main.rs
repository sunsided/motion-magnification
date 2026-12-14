//! Makes invisible vibrations visible.
//!
//! Without arguments, the program shows a simulated pump room. With a video file and the frame
//! rate of its camera, the program amplifies the motion in that video.

mod amplify;
mod app;
mod clip;
mod frame;
mod measure;
mod num;
mod player;
mod scene;

use std::error::Error;
use std::path::Path;
use std::process::ExitCode;

use eframe::egui::ViewportBuilder;

use player::Input;

/// Help text for incorrect arguments.
const USAGE: &str = "Usage: motion-amplification [VIDEO CAMERA_FPS]";

/// Reads the command line and loads the video.
///
/// # Errors
///
/// If the arguments are incorrect or the video does not load, returns an error.
fn read_input() -> Result<Input, Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();

    match arguments.as_slice() {
        [] => Ok(Input::Scene),
        [path, rate] => {
            let rate = rate
                .to_str()
                .and_then(|text| text.parse::<f32>().ok())
                .filter(|rate| (1.0..=1.0e6).contains(rate))
                .ok_or(USAGE)?;
            let frames = clip::load(Path::new(path))?;

            Ok(Input::Clip { frames, rate })
        }
        _ => Err(USAGE.into()),
    }
}

/// Opens the window and returns after the user closes it.
///
/// # Errors
///
/// If the input is not usable or the window does not open, returns an error.
fn run() -> Result<(), Box<dyn Error>> {
    let input = read_input()?;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(app::window_size())
            .with_min_inner_size([860.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Motion amplification",
        options,
        Box::new(|creation| Ok(Box::new(app::App::new(creation, input)))),
    )?;

    Ok(())
}

/// Runs the program and prints an error in plain text.
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
