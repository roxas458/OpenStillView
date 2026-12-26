# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Decoder optimization and stability

- JPEG files use the dedicated `jpeg-decoder` backend with native 1/2, 1/4, or 1/8 scaled decoding when the requested display size allows it. A final resize is applied only when needed. This avoids decoding full-resolution JPEG pixels for common large-photo viewing cases.
- The JPEG backend has a 192 MiB decoded-buffer cap. Uncommon 16-bit grayscale JPEGs fall back to the general image decoder.
- The general `image` crate pipeline still decodes PNG and other non-JPEG formats as full frames. Row-streamed PNG decoding and tiled viewing are not yet implemented; no claim of universal streaming decode is made.

- Decoder allocation limits are applied before decoding static images and GIF frames.
- JPEG and PNG decoding uses the shared bounded `ImageReader` path; the current `image` crate backend still decodes full-resolution source pixels before display downsampling, so this is not yet hardware- or codec-level scaled decoding.
- Thumbnails remain lazy and are requested only for a small visible batch.

## Performance and memory safeguards

- Image decoding and folder enumeration run on a single background worker, keeping UI work separate and limiting concurrent decode pressure.
- Newer open requests invalidate queued older open requests. An already-running codec call cannot be interrupted safely; its result is discarded if it becomes stale.
- The next static image is decoded in advance after the folder listing is available.
- Static images larger than 4096 pixels on their longest edge are downsampled for display.
- Source images above 40 million pixels are rejected before full decode.
- Static image and GIF decoders receive explicit dimension and 192 MiB allocation limits to reduce decompression-bomb and runaway-allocation risk.
- Recently opened static image textures use a 96 MiB estimated allocation budget.
- The next static image in the current folder is prefetched into the same bounded cache; stale prefetch results are discarded.
- Thumbnail textures use an LRU cache capped at 128 entries and are decoded on demand.
- GIF playback uses each frame's recorded delay and is bounded to 40 frames / 16 million aggregate frame pixels.
- EXIF orientation is applied to supported metadata-bearing image formats.
- The status bar reports decode time, process RAM, process CPU usage, and estimated image texture-cache use (refreshed once per second). GPU-driver memory is not currently exposed.
- The background work queue is bounded to 24 pending tasks; UI submissions use non-blocking enqueue operations.
- Animated GIF playback pauses while the application window is not focused.
- No telemetry, network activity, recursive folder indexing, or background folder watcher.

The process RAM and CPU figures are live process metrics; texture-cache accounting is an estimate, not a reading of actual GPU allocation. These limits are safeguards, not guarantees of fixed total process memory. Decoder working memory, UI allocations, GPU driver allocations, and the operating system are additional.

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

## Windows benchmark mode

Run a manual release benchmark against a folder of images:

```powershell
cargo run --release -- --benchmark "D:\\Photos"
```

The command writes `openstillview-benchmark.csv` into the selected folder and reports per-file decode time, sampled process RAM, sampled CPU usage, failures, and peak sampled process RAM. Measurements are process-level samples, not GPU-memory measurements. Run it on the target Windows laptop; results vary with storage, cache state, image formats, and hardware.

## Performance tests

Unit tests include decoder allocation-limit checks, image pixel-budget checks, large-image downscaling checks, and a 10,000-file folder-enumeration stress fixture. They are added to the source but have not yet been executed.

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
