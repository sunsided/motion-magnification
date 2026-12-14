# Motion amplification

![The program shows a pump room. Left of the orange line, the camera video seems to stand still. On the right side, the amplified pipes, pump and motor shake.](assets/demo.webp)

Makes invisible vibrations visible. The example shows an old pump room in black and white. The
machine seems to stand still, but it vibrates by about a tenth of a pixel. The program isolates
that motion and amplifies it up to 60 times.

```sh
cargo run --release
```

- Drag the orange line to compare the camera video with the amplified video.
- Click the picture to measure the real motion at that point.
- Drag the orange band in the spectrum, or use the buttons, to isolate one vibration.
- Press Space to pause.

## Your own video

```sh
cargo run --release -- VIDEO CAMERA_FPS
```

`CAMERA_FPS` is the frame rate of the recording. High-speed videos often contain a different
value. The camera must not move. The program needs `ffmpeg` and reads the first 600 frames.

## Method

The program uses a complex steerable pyramid and amplifies its local phase, as in Wadhwa et al.,
[Phase-Based Video Motion Processing](https://people.csail.mit.edu/nwadhwa/phase-video/)
(SIGGRAPH 2013). The pump room is a simulation, with sensor noise and 8-bit rounding.

The font is Barlow Condensed, with the license in `assets/BarlowCondensed-OFL.txt`.
