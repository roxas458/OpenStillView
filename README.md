# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Performance design

- Image decoding runs on a dedicated background worker so the UI stays responsive.
- Thumbnails are generated only for visible gallery rows, in small batches.
- GIF decoding is bounded to 40 frames and 16 million aggregate frame pixels to avoid unbounded memory growth.
- No recursive folder indexing, background scanning, telemetry, or network activity.
- Settings are stored locally in the user's configuration directory.

## Features

- PNG, JPEG, BMP, GIF, TIFF, and WebP.
- Folder navigation and on-demand thumbnails.
- Zoom, rotation, full-screen mode, and drag and drop.
- Light and dark themes with persistent preferences.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open image |
| `Left / Right` | Previous / next image |
| `+` / `-` | Zoom |
| `0` | Reset zoom |
| `R` | Rotate clockwise |
| `F11` | Full screen |

## Manual Windows development

```powershell
cargo fmt --all
cargo check
cargo run
```

Release executable (manual only):

```powershell
cargo build --release
```

## License

MIT. See [LICENSE](LICENSE).
