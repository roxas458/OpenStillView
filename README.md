# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Decoder optimization and stability

- JPEG decoding uses `jpeg-decoder` native scaled output where supported.
- Non-interlaced PNG files use row iteration and write directly into the final downscaled RGBA buffer.
- PNG palette transparency and grayscale/RGB transparency are expanded by the decoder; 16-bit samples are reduced to 8-bit for display.
- Adam7 PNGs use the decoder's complete deinterlaced-frame path to preserve correct pixel placement. This fallback is not row-streamed; source plus display buffers share a 192 MiB budget.
- Non-interlaced PNG decoding validates the remaining stream after producing the display rows, including trailing chunks and checksums.
- No intermediate `DynamicImage` resize copy is created for the non-interlaced PNG path.

- JPEG files use the dedicated `jpeg-decoder` backend with native 1/2, 1/4, or 1/8 scaled decoding when the requested display size allows it. A final resize is applied only when needed. This avoids decoding full-resolution JPEG pixels for common large-photo viewing cases.
- The JPEG backend has a 192 MiB decoded-buffer cap. Uncommon 16-bit grayscale JPEGs fall back to the general image decoder.
- Other non-JPEG formats still use the general full-frame decoder. Tiled viewing is not implemented.

- Decoder allocation limits are applied before decoding static images and GIF frames.
- Adam7 PNG uses a bounded full-frame fallback; BMP, TIFF, WebP, and other non-JPEG formats use the general bounded full-frame decoder.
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

The command writes `openstillview-benchmark.csv` into the selected folder. For each PNG it records a full-frame `image`-crate baseline and the streamed/downsampled path, including decode time and sampled process RAM/CPU. Other formats are measured through the viewer pipeline. RAM values are process-level samples taken while the decoded result is alive, not guaranteed peak RSS and not GPU-memory measurements. Compare the two PNG rows for the same file. Run on the target Windows laptop; results vary with storage cache, file format, and hardware.

## Performance tests

Unit tests include decoder allocation-limit checks, image pixel-budget checks, large-image downscaling checks, a generated PNG streaming/downsampling fixture, and a 10,000-file folder-enumeration stress fixture. Tests are added to the source but have not yet been executed. Palette transparency, grayscale-alpha, 16-bit grayscale, and 8,000 × 4,000 pixel-budget tests are included. A dedicated Adam7 fixture-level regression test and Windows runtime measurements remain outstanding. Images above 40 million pixels (including 8,000 × 8,000) are intentionally rejected; 8,000 × 4,000 is within the configured pixel budget.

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
