# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [0.3.3] - 2026-12-12

### Added

- Added JPEG XL input and Convert Only output, with exact JPEG recovery for supported files.

### Changed

- Simplified settings controls and added per-file size and conversion time to the queue.

## [0.3.2] - 2026-12-08

### Fixed

- Fixed the macOS CLI failing to start without a separate dav1d installation.

## [0.3.1] - 2026-12-06

### Changed

- Updated GPUI Kit for the Windows GUI.
- Replaced UnRAR with `rars` for RAR/CBR input.

## [0.3.0] - 2026-10-24

### Changed

- Redesigned the Windows GUI using GPUI Kit.
- Updated the Windows application icon.

## [0.2.1] - 2026-10-15

### Changed

- Improved GUI file list usability with multi-selection and keyboard navigation.
- Improved support for long Windows file paths and file names.

## [0.2.0] - 2026-09-26

### Added

- EPUB image books can now be opened and optimized from the CLI and GUI, with output saved as CBZ.

## [0.1.12] - 2026-09-09

### Fixed

- JPEG, WebP, and TIFF images now apply supported orientation metadata before resizing and re-encoding, including animated WebP frames.

### Changed

- Windows releases no longer publish a separate SHA-256 sidecar file; GitHub provides a built-in digest for each release asset.

## [0.1.11] - 2026-08-27

### Changed

- Runtime directories older than the current version are cleaned on a best-effort basis during launcher startup.

## [0.1.10] - 2026-08-26

### Changed

- Concurrent archive processing is limited to the configured thread count, keeping CLI and GUI processing status aligned with active archives.

## [0.1.9] - 2026-08-25

### Added

- GIF input support: static GIFs use the static image pipeline, while animated GIFs are converted to animated WebP while preserving animation timing and loop behavior.
- Original ZIP/CBZ entry modification timestamps are preserved when rebuilding archives.

### Changed

- Large ZIP/CBZ and RAR/CBR archives now use less memory during optimization through a bounded, ordered pipeline.

## [0.1.8] - 2026-08-22

### Changed

- Windows CLI and GUI releases are now distributed as self-contained executables without external runtime DLLs in the release package.
- Removed the external UnRAR DLL dependency; RAR/CBR support now uses statically linked UnRAR code.

## [0.1.7] - 2026-08-19

### Added

- Static resize filters (`bilinear`, `catmull-rom`, and `lanczos3`) with CLI and persisted GUI settings.
- Accelerated static resizing through fast_image_resize, TurboJPEG/libjpeg-turbo JPEG processing, and libwebp static WebP processing.
- Alpha-aware raster resizing and preservation of 16-bit PNG image types where the selected output supports them.

## [0.1.6] - 2026-08-02

### Added

- RAR/CBR input support using the companion viewer's UnRAR handling, with optimized output written as CBZ.
- Windows release packages now include the UnRAR runtime DLL and its license text.

---

## [0.1.5] - 2026-08-01

### Added
- Animated WebP entries in ZIP/CBZ archives can now be resized and re-encoded while preserving frame timing, loop count, and ANIM background color.
- Animated WebP resize filters, keyframe policy, keyframe interval, and output-size policy can be configured from the CLI and GUI.

---

## [0.1.4] - 2026-07-28

### Fixed
- Windows GUI builds now copy `dav1d.dll` beside `cbz-opt-gui.exe`, so the direct build output can start with the bundled AVIF decoding runtime.

---

## [0.1.3] - 2026-07-24

### Changed
- Updated the Windows GUI application icon and added a script to generate its multi-size ICO asset from the source PNG.

---

## [0.1.2] - 2026-07-20

### Added
- AVIF input support: AVIF pages inside ZIP/CBZ archives can now be resized and re-encoded. Windows builds use the bundled dav1d runtime for decoding.

### Changed
- AVIF output now uses SVT-AV1 for color encoding.
- SVT-AV1 and the outer Rayon page-level scheduler both use their automatic parallelism settings by default.
- Release packages now include third-party license notices and source licenses for the distributed native components.

---

## [0.1.1] - 2026-04-18

### Added
- AVIF output support (`--output-format avif`) via pure-Rust ravif encoder
- `--convert-only` flag: format conversion without resizing; same-format files are passed through without re-encoding (zero degradation)

### Changed
- GUI: quality slider now enabled only when output is JPEG (or Original without `--convert-only`)
- GUI: preset/size options disabled in settings when convert-only is active
- GUI: settings summary bar shows "Convert only" instead of preset when `--convert-only` is set
- GUI: settings window centered on the main window
- GUI: window position is remembered across restarts; previous monitor is restored on next launch
- GUI: "Reset to defaults" button added to settings window
- Removed GitHub Sponsors references from all sources

### Fixed
- GUI: `last_window_pos` now correctly initialized from saved config on startup (window position was not restored on the first exit after launch)

---

## [0.1.0] - 2026-04-16

### Added

#### CLI (`cbz-opt`)
- Parallel image resizing for ZIP/CBZ archives (ZIP-level and image-level parallelism via rayon)
- Size presets: `ipad` (2048×1536, default), `ipad-air` (2360×1640), `ipad-pro` (2732×2048), `kindle` (1264×1680), `hd` (1280×720), `full-hd` (1920×1080), `four-k` (3840×2160), `custom`
- Output format selection: `jpeg` (default), `png`, `webp`, `original`
- Supported input formats: JPEG, PNG, WebP (static), BMP, TIFF
- Initial animated WebP and GIF detection — animation entries were not yet processed by the optimizer
- `--preset` — size preset selection
- `--max-width` / `--max-height` — custom dimensions (used when `--preset custom`)
- `--quality` — JPEG quality (default: 85)
- `--suffix` — output filename suffix (default: `_new`)
- `--output-dir` — output directory (default: same as input)
- `--threads` — thread count (default: `0` = half of logical CPUs)
- `--output-format` — output image format
- `--log-mode` — log output: `cli` (default), `silent`, `both`, `file`
- `--overwrite-mode` — conflict resolution: `skip` (default), `overwrite`, `rename`
- `--json` — machine-readable JSON progress output (used by GUI)
- Overwrite confirmation prompt when suffix is empty (skipped in `--json` mode)
- Per-run log file: `cbz-opt_YYYYMMDD_HHMMSS.log` (when `--log-mode both` or `file`)
- Images already within size limits are passed through without re-encoding
- CatmullRom filter for high-quality downscaling
- `catch_unwind` safety: one ZIP failure does not abort the rest

#### GUI (`cbz-opt-gui`, Windows)
- Drag-and-drop ZIP/CBZ files or folders onto the window
- **Add Files…** button (file dialog via rfd) and **Add Folder…** button
- Bulk Add window for pasting multiple paths at once
- Two-column file list with color-coded status (Pending / Processing / Skipped / Error / Done)
- Settings panel (⚙): preset, format, quality, suffix, output dir, threads, overwrite mode, log mode
- Settings saved automatically to `cbz-opt-gui.toml` alongside the executable
- Multilingual UI: English / 中文 / 日本語
- Completion summary: `✔ Done | Saved: X MB → Y MB (-Z%) | ⏱ Ns`
- Image processing built in — `cbz-opt.exe` is not required alongside the GUI

#### CI
- GitHub Actions release workflow: automated cross-platform builds on tag push
  - Windows: CLI + GUI → `cbz-tools-optimizer-vX.Y.Z-windows-x64.zip`
  - Linux: CLI only → `cbz-tools-optimizer-vX.Y.Z-linux-x64.tar.gz`
  - macOS: CLI only → `cbz-tools-optimizer-vX.Y.Z-macos-x64.tar.gz`
