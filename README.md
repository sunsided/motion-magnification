# Motion magnification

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

## Patents

**This project is for research purposes only.** It is not a product, and it is not for use in
production.

The method and parts of the user interface are the subject of active patents. These United States
patents are the most relevant ones that a short search found:

| Patent | Owner | Subject |
|---|---|---|
| [US 9,324,005](https://patents.google.com/patent/US9324005B2) | MIT | Magnification of motion in a transform domain |
| [US 10,217,218](https://patents.google.com/patent/US10217218B2) | MIT | Magnification of motion in a transform domain |
| [US 9,805,475](https://patents.google.com/patent/US9805475B2) | MIT | Magnification of small changes after a temporal band-pass filter |
| [US 9,811,901](https://patents.google.com/patent/US9811901B2) | MIT | Magnification of small changes after a temporal band-pass filter |
| [US 10,643,659](https://patents.google.com/patent/US10643659B1) | RDI Technologies | Display of a motion trace or a spectrum next to the magnified video |
| [US 10,853,930](https://patents.google.com/patent/US10853930B2) | RDI Technologies | Selection of frequencies in a spectrum to isolate the motion of a machine |

This list is from December 2026 and is not complete. The EUPL does not give you rights to patents
of other parties. Before you use this project for other purposes, make sure that you have the
necessary rights. This section is information, not legal advice. It does not change the license.
