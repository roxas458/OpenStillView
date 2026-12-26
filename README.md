# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Performance architecture

- Image decoding and folder enumeration run on a dedicated worker thread.
- The UI thread only uploads ready image data to egui textures and draws the interface.
- Recently opened static images are retained in a bounded texture cache (up to 96 MiB).
- Thumbnail textures use an LRU cache capped at 128 entries.
- Thumbnails are decoded on demand for visible gallery rows, in small batches.
- Animated GIF decoding is bounded to 40 frames and 16 million aggregate frame pixels.
- No recursive indexing, telemetry, network activity, or background folder watcher.

Cache limits are safeguards, not guarantees of a fixed total process memory footprint. GPU driver allocations and decoder working memory are additional.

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
