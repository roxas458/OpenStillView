# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Performance and memory safeguards

- Image decoding and folder enumeration run on a single background worker, keeping UI work separate and limiting concurrent decode pressure.
- Newer open requests invalidate queued older open requests. An already-running codec call cannot be interrupted safely; its result is discarded if it becomes stale.
- The next static image is decoded in advance after the folder listing is available.
- Static images larger than 4096 pixels on their longest edge are downsampled for display.
- Source images above 40 million pixels are rejected before full decode to avoid excessive decoder allocations.
- Recently opened static image textures use a 96 MiB estimated allocation budget.
- The next static image in the current folder is prefetched into the same bounded cache; stale prefetch results are discarded.
- Thumbnail textures use an LRU cache capped at 128 entries and are decoded on demand.
- GIF playback uses each frame's recorded delay and is bounded to 40 frames / 16 million aggregate frame pixels.
- EXIF orientation is applied to supported metadata-bearing image formats.
- The status bar reports decode time and estimated image texture-cache use. It is not a measurement of total process RAM, live CPU utilization, or actual GPU-driver memory.
- No telemetry, network activity, recursive folder indexing, or background folder watcher.

These limits are safeguards, not guarantees of fixed total process memory. Decoder working memory, UI allocations, GPU driver allocations, and the operating system are additional.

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
