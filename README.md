# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Features

- Open PNG, JPEG, BMP, GIF, TIFF, and WebP images.
- Animated GIF playback.
- Folder navigation with a thumbnail sidebar.
- Zoom controls and image rotation.
- Full-screen viewing (F11).
- Drag-and-drop image opening.
- Light and dark themes.
- Persistent preferences stored in the user's configuration directory.
- Image dimensions and file path in the status bar.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open image |
| `Left / Right` | Previous / next image |
| `+` / `-` | Zoom in / out |
| `0` | Reset zoom |
| `R` | Rotate clockwise |
| `F11` | Toggle full screen |

## Build manually on Windows

Requirements: Rust stable toolchain and the platform build tools required by native dependencies.

```powershell
git clone https://github.com/roxas458/OpenStillView.git
cd OpenStillView
cargo fmt --all
cargo check
cargo run
```

Create an optimized executable manually:

```powershell
cargo build --release
```

The executable is created at `target/release/openstillview.exe`.

## License

MIT. See [LICENSE](LICENSE).
