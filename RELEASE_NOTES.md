## OpenStillView 0.1.0 — First Stable Release

A lightweight, open-source image viewer for Windows, written in Rust.

### Downloads

| File | Description |
|---|---|
| **OpenStillView-0.1.0-Setup-x64.exe** | Windows installer with Start Menu shortcuts and Windows “Open with” registration. |
| **OpenStillView-0.1.0-Portable-x64.zip** | Portable build. Extract and run `openstillview.exe`; no installation required. |

### Features

- **Image formats:** JPEG, PNG, BMP, GIF, TIFF and WebP.
- **Fast browsing:** folder navigation, thumbnail gallery and background image decoding.
- **Viewing controls:** zoom, fit-to-window, rotation and fullscreen mode.
- **Animated images:** GIF playback.
- **Modern interface:** English and Russian languages, light and dark themes.
- **Windows integration:** open image files directly with OpenStillView; choose it as the default viewer in Windows Settings.
- **Memory-conscious pipeline:** scaled JPEG decoding, row-based decoding for non-interlaced PNG, bounded caches and decoder limits.

### Installation

1. Download and run **OpenStillView-0.1.0-Setup-x64.exe**.
2. Follow the installer.
3. To make OpenStillView the default viewer, open **Windows Settings → Apps → Default apps**, select OpenStillView, and assign the image formats you want.

Windows controls default-app selection; the installer does not silently replace existing defaults.

### Portable use

Download the ZIP, extract it to a folder, and launch `openstillview.exe`.

### System requirements

- Windows 10 or Windows 11
- 64-bit x86 processor (x64)

### Notes

This is the first stable release. Performance depends on image dimensions, file format, storage and hardware. Very large images may be rejected by configured safety limits to prevent excessive memory use.

### Project

- Source code: https://github.com/roxas458/OpenStillView
- Issues and feedback: https://github.com/roxas458/OpenStillView/issues
- License: see [LICENSE](https://github.com/roxas458/OpenStillView/blob/main/LICENSE)

Thank you for trying OpenStillView!
