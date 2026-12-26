# OpenStillView

A lightweight, fast, and open-source image viewer for Windows, written in Rust.

## Features

- Open PNG, JPEG, BMP, GIF, TIFF, and WebP images.
- Navigate images in the current folder.
- Zoom in and out, or reset zoom.
- Drag and drop an image into the window.
- Display image dimensions and the current file path.
- Keyboard shortcuts.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open image |
| `Left / Right` | Previous / next image |
| `+` / `-` | Zoom in / out |
| `0` | Reset zoom |

## Build from source

Requirements: Rust stable toolchain and the platform build tools required by the native dependencies.

```powershell
git clone https://github.com/roxas458/OpenStillView.git
cd OpenStillView
cargo run --release
```

To create a release executable:

```powershell
cargo build --release
```

The executable is created at `target/release/openstillview.exe`.

## License

OpenStillView is licensed under the MIT License. See [LICENSE](LICENSE).
