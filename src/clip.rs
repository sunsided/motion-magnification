//! Video files as an input. The `ffmpeg` program decodes them.

use std::fmt;
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::amplify::SIZE_MULTIPLE;
use crate::frame::Frame;
use crate::measure;

/// Longest clip in frames. This limits the memory to about 150 MB.
const MAX_FRAMES: usize = 600;

/// Largest frame width in pixels. Wider videos become smaller.
const MAX_WIDTH: usize = 640;

/// Smallest frame width and height in pixels. The measurement window must fit.
const MIN_SIZE: usize = 2 * measure::RADIUS + 4;

/// A reason why a video is not usable.
#[derive(Debug)]
pub enum Error {
    /// The `ffmpeg` program did not start.
    Start(io::Error),
    /// The `ffmpeg` program stopped with this message.
    Decode(String),
    /// The output of `ffmpeg` was not a sequence of grayscale images.
    Format,
    /// The video has no frames, or the frames are too small.
    TooSmall,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(error) => write!(formatter, "Cannot start ffmpeg: {error}"),
            Self::Decode(message) => write!(formatter, "ffmpeg cannot decode the video: {message}"),
            Self::Format => formatter.write_str("ffmpeg sent an unknown image format."),
            Self::TooSmall => write!(
                formatter,
                "The video has no frames of at least {MIN_SIZE} by {MIN_SIZE} pixels."
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Decodes the first frames of a video to grayscale.
///
/// All returned frames have the same size. The list is never empty.
///
/// # Errors
///
/// - If `ffmpeg` does not start, returns [`Error::Start`].
/// - If `ffmpeg` cannot decode the file, returns [`Error::Decode`].
/// - If the output of `ffmpeg` is damaged, returns [`Error::Format`].
/// - If there is no frame of sufficient size, returns [`Error::TooSmall`].
pub fn load(path: &Path) -> Result<Vec<Frame>, Error> {
    let scale = format!(
        "scale=trunc(min(iw\\,{MAX_WIDTH})/{SIZE_MULTIPLE})*{SIZE_MULTIPLE}\
         :trunc(ih*min(1\\,{MAX_WIDTH}/iw)/{SIZE_MULTIPLE})*{SIZE_MULTIPLE}:flags=area"
    );
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-vf", &scale, "-frames:v", &MAX_FRAMES.to_string()])
        .args(["-pix_fmt", "gray", "-c:v", "pgm", "-f", "image2pipe", "-"])
        .stderr(Stdio::piped())
        .output()
        .map_err(Error::Start)?;

    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(Error::Decode(message));
    }

    let frames = parse_images(&output.stdout)?;
    let is_usable = frames.first().is_some_and(|first| {
        first.width >= MIN_SIZE
            && first.height >= MIN_SIZE
            && first.width.is_multiple_of(SIZE_MULTIPLE)
            && first.height.is_multiple_of(SIZE_MULTIPLE)
            && frames
                .iter()
                .all(|frame| (frame.width, frame.height) == (first.width, first.height))
    });

    if is_usable {
        Ok(frames)
    } else {
        Err(Error::TooSmall)
    }
}

/// Splits a sequence of binary PGM images into frames.
fn parse_images(mut bytes: &[u8]) -> Result<Vec<Frame>, Error> {
    let mut frames = Vec::new();

    while !bytes.is_empty() {
        let (frame, rest) = parse_image(bytes).ok_or(Error::Format)?;
        frames.push(frame);
        bytes = rest;
    }

    Ok(frames)
}

/// Reads one binary PGM image and returns it with the remaining bytes.
fn parse_image(bytes: &[u8]) -> Option<(Frame, &[u8])> {
    let mut rest = bytes;
    let mut fields = [""; 4];

    for field in &mut fields {
        let end = rest.iter().position(u8::is_ascii_whitespace)?;
        *field = str::from_utf8(&rest[..end]).ok()?;
        rest = &rest[end + 1..];
    }

    let ["P5", width, height, "255"] = fields else {
        return None;
    };
    let (width, height): (usize, usize) = (width.parse().ok()?, height.parse().ok()?);
    let (pixels, rest) = rest.split_at_checked(width.checked_mul(height)?)?;

    Some((
        Frame {
            width,
            height,
            pixels: pixels.to_vec(),
        },
        rest,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parser must split images and refuse an image that is too short.
    #[test]
    fn parses_a_sequence_of_images() {
        let frames =
            parse_images(b"P5\n2 1\n255\nabP5\n2 1\n255\n\n ").expect("The data is valid.");

        assert_eq!(frames.len(), 2, "The data has two images.");
        assert_eq!(frames[0].pixels, b"ab");
        assert_eq!(frames[1].pixels, b"\n ");
        assert!(
            parse_images(b"P5\n2 2\n255\nabc").is_err(),
            "One pixel is missing."
        );
    }
}
