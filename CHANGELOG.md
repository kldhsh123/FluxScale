# Changelog

## 0.2.5

### Added

- Added a selectable **Vulkan** render backend alongside the default **DirectX 12** backend. On supported NVIDIA GPUs, Vulkan unlocks Tensor Core cooperative matrix acceleration for lower GPU load and faster frame generation. HDR output remains on DirectX 12 where scRGB surface support is available.
- Added an optional **Autotune GPU kernels** toggle under Advanced frame generation settings with a persistent `TuneCache`.

### Changed

- Registered captured SDR shared textures directly into the frame-generation stream to eliminate the per-frame BGRA-to-RGBA conversion pass.
- Optimized the Enhance, Lanczos and Bicubic scaling shaders, merged multi-pass scaling (including FSR and HDR) into a single GPU command submission, and skipped redundant full-screen clears.
- Standardized the default frame generation model and all four quick presets (Competitive, Balanced, Casual and Video) on **FlyHighFG2**, and refreshed the English and Chinese README screenshots and preset documentation.

### Fixed

- Fixed inflated WGC skipped-frame counts, callback FPS and input bandwidth readings immediately after pausing and resuming capture. Paused WGC frames are now drained directly in the `FrameArrived` callback without waking the copy worker, and intake/drop baselines are synchronized on resume and on the first active frame.

## 0.2.4

### Added

- Added capture-stage border cropping for both WGC and DXGI capture, including automatic cursor coordinate mapping for the cropped region and per-profile persistence.
- Added a dedicated **Border crop** card and a resizable interactive crop editor window with a one-shot WGC snapshot preview, draggable edges and corners, pixel trim inputs, recapture and restore controls.

### Changed

- Integrated the global motion matching optimization from FlyHigh Engine ([0ced994](https://github.com/getflyhigh/flyhigh-engine/commit/0ced994)), reusing key coordinates per tile and overlapping independent dot products per lane to reduce GPU work in FlyHighFG2 while preserving the original softmax update order.
- Switched the **Competitive** preset default to fixed 2× frame generation and marked **FlyHigh Pacer** as experimental.
- Placed the **Global hotkeys** and **Performance monitor** cards side-by-side with responsive control widths.

## 0.2.3

### Added

- Added Microsoft Store update checks via `StoreContext` in Store builds to check and install updates or open the Microsoft Store updates page, while keeping Store and standalone GitHub updaters isolated. Updated Store packaging, localizations and `PRIVACY.md`.
- Added a **Community & feedback** card in Settings with links to Discord, the QQ group (with one-click copy of the QQ group ID) and GitHub Issues.
- Added `packaging/version.py` to update version numbers consistently across project files.

### Fixed

- Fixed overlapping HUD settings controls and separated their hover tooltips.

## 0.2.2

### Changed

- Updated FlyHigh Engine to [0.24.0](https://github.com/getflyhigh/flyhigh-engine/commit/869aba76cc51321407afafccf507549854674eda). With fast rendering and static HUD protection enabled, FH_Anchor helps keep translucent minimaps, icons and hotbar slots intact during camera movement.
- Protected HUD regions now blend the two source frames according to each generated frame's position in time, improving transitions at 3x and 4x frame generation.

## 0.2.1

### Fixed

- Fixed black generated frames when fast rendering and precise motion estimation were used together at certain window sizes, including 1920 × 1032, 1680 × 1050, 1536 × 864 and 2560 × 1552.
- Updated FlyHigh Engine to [0.23.1](https://github.com/getflyhigh/flyhigh-engine/commit/f7c9dc143ab5818ec133cb71072299cc89d38599). The downscaling shader now uses consistent row bounds. Added a GPU regression test covering 26 padded frame heights.

## 0.2.0

### Frame generation and image quality

- Updated FlyHigh Engine from 0.22.0 to 0.23.0. Choose FlyHighFG, FlyHighFG2 or FlyHighFG2s per game. Existing profiles keep FlyHighFG.
- Set motion estimation resolution independently of output resolution. Choose automatic sizing, native resolution or a 360p, 480p, 600p or 800p target.
- Override the performance preset for fast rendering, linear time interpolation, motion estimation passes and repeating-pattern repair. Second-generation models also support trajectory correction.
- Added blend modes, static HUD protection and camera compensation for generated frames. Mark up to 16 protected regions on a reference screenshot. Profiles store the coordinates only.
- Added scene-change detection to skip interpolation across cuts and large changes in visible content.
- Added Catmull-Rom bicubic scaling with local clamping to limit ringing around high-contrast edges.

### Capture, scheduling and latency

- Moved Windows Graphics Capture texture copies to a worker thread. The renderer can select the latest completed copy after waiting for a display buffer.
- Responsive WGC output can acquire the next display buffer in the background and reuse it when an input is skipped. Responsive scheduling now respects a queue depth of one to three frames.
- Adaptive scheduling uses measured GPU costs to reduce extra generated frames under load. Adaptive and Pacer modes can follow the display refresh rate, with a 3 FPS margin in variable refresh mode.
- Added experimental automatic motion resolution adjustment. Sustained GPU or memory pressure can lower the resolution and reduce generation at the lowest setting. Sustained headroom allows gradual increases.
- Reduced the non-Pacer input texture count from three to two. Updated the benchmark to use the actual input count.
- Fixed repeated stalls extending the bypass period indefinitely. The engine now retries after a bounded interval and can recover sooner after two timely inputs.
- Fixed duplicate cooldowns and lost overload counts during recovery. Fresh captures are evaluated by their age after buffer acquisition.

### Diagnostics and experimental tools

- Moved runtime statistics into a separate debug window with copy-all and log folder controls. The last snapshot remains visible while paused, switching away or resuming.
- Added 60-second charts for processed and submitted FPS, frame intervals, capture-to-submit latency, GPU load and generation success. Freeze or export chart samples to CSV.
- Show adapter-wide GPU utilization and dedicated memory alongside engine usage and the process memory budget. High load and memory pressure trigger guidance.
- Added GPU copy samples, scene detection timing, generation success and bypass reasons to diagnostics and CSV logs. Pacer reports its scheduling limits separately.
- Separated theoretical refresh-rate limits from estimated game caps based on GPU timing. Output FPS measures submissions to the swap chain.
- Customize the content and order of up to four overlay rows. Compact mode shows the first row.
- Moved both performance tests to **Experimental**. The live test compares output without generation, the selected model configuration and two alternatives at 360p over approximately 30 seconds of sampled gameplay.
- Added a synthetic 1080p benchmark with optional game GPU load sampling. Both tests offer settings recommendations. Game frame caps must be set separately.

### Profiles and usability

- Updated the four quick presets, added hover help in English and Chinese, and grouped controls under Game settings, Experimental and Settings.
- Added a cancellable startup countdown of up to 15 seconds.
- Duplicating a profile keeps its game binding and disables automatic startup for the copy. When several profiles match, the selected profile takes priority.
- Single-profile exports omit local program bindings. Imports validate the format and settings ranges. Full backups retain local paths and restore as new profiles with shortcuts and auto-start disabled.
- Added backup recovery for damaged profiles and a rate-limited engine restart attempt when the original game window is still available.

### Distribution

- Standalone builds check GitHub Releases at startup by default. Users can disable checks, skip a release or download a SHA-256 verified installer for manual installation. Failed checks are silent.
- Microsoft Store builds omit the GitHub updater and its localized controls. Store updates are managed by Microsoft Store.
- Release packaging validates all three model sets. Added staged capture and rendering tests, model comparisons and GPU memory monitoring for longer runs.

## 0.1.1

- Added independent super-resolution controls and quality presets. Fullscreen became the default output mode.
- Added persistent engine logs, log management, stutter diagnostics and additional CSV measurements.
- Added Microsoft Store MSIX packaging.
- Updated the English and Chinese documentation with localized screenshots and a 12 FPS versus 48 FPS demonstration.

## 0.1.0

- Initial Windows x64 release with a WinUI 3 interface and a Rust engine for real-time frame generation and spatial scaling.
- Added game profiles, quick presets, fullscreen and preview output, and configurable keyboard shortcuts.
- Shipped an installer with a selectable installation directory, optional desktop shortcut and a choice to keep or remove profiles during uninstall.
