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

## License

Copyright © 2026 Markus Mayer. The code is available under the [EUPL-1.2](LICENSE).

The font is Barlow Condensed. It has its own license, the SIL Open Font License 1.1, in
`assets/BarlowCondensed-OFL.txt`.

The EUPL does not give you rights to patents of other parties. Motion amplification is the subject
of patents, for example:

- [US 9,324,005](https://patents.google.com/patent/US9324005B2) of the Massachusetts Institute of
  Technology, for the method.
- [US 10,643,659](https://patents.google.com/patent/US10643659B1) and
  [US 10,853,930](https://patents.google.com/patent/US10853930B2) of RDI Technologies, for the
  display and the analysis of machine vibrations.

This list is not complete. Make sure that you have the necessary rights before commercial use.
RDI Technologies uses "Motion Amplification" as a trademark. This project has no connection to that
company.
