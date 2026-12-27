# OpenStillView

**A lightweight, open-source image viewer for Windows, written in Rust.**

[![Windows build](https://github.com/roxas458/OpenStillView/actions/workflows/windows.yml/badge.svg)](https://github.com/roxas458/OpenStillView/actions/workflows/windows.yml)
[![MIT license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Download

Current version: **0.1.1**.

[GitHub Releases](https://github.com/roxas458/OpenStillView/releases) · [Windows builds](https://github.com/roxas458/OpenStillView/actions)

- **Setup x64:** installs the viewer and registers supported file types.
- **Portable x64:** extract the ZIP and run the executable.

## Features

- JPEG, PNG, BMP, GIF, TIFF and WebP.
- Lazy thumbnail gallery, folder navigation, zoom, rotation and fullscreen.
- English and Russian interface, light and dark themes.
- Drag and drop, EXIF orientation, animated GIF playback.
- Background decoding, scaled JPEG decoding and streamed non-interlaced PNG decoding.
- No telemetry or network activity.

## Set as default viewer

Install OpenStillView, then select it in Windows Settings → Apps → Default apps, or right-click an image and choose Open with. Windows retains control of default app selection.

## Keyboard shortcuts

| Key | Action |
|---|---|
| Ctrl+O | Open |
| Left / Right | Previous / next |
| + / - | Zoom |
| 0 | Fit |
| R | Rotate |
| F11 | Fullscreen |

## Build

```powershell
cargo test
cargo build --release --target x86_64-pc-windows-msvc
```

The Windows workflow also builds the Inno Setup installer and portable ZIP.

## Performance

Static display images are limited to 4096 pixels on the longest edge; source images above 40 million pixels are rejected. GIF playback is capped at 40 frames and 16 million aggregate pixels. The status bar reports sampled process RAM and CPU, decode time and estimated texture-cache size. These are not peak or GPU memory measurements.

Use `cargo run --release -- --benchmark "D:\Photos"` to generate a CSV benchmark in the selected folder.

## License

[MIT](LICENSE).
