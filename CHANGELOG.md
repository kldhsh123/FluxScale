# Changelog

## 0.2.11

### Added

- Added full **Windows ARM64** build, NSIS/MSIX packaging, Frayxel ARM64 cross-compilation (`tools/build-frayxel-arm64.ps1`), and GitHub Actions (`windows-11-arm`) release automation with manual `workflow_dispatch` support.
- Added an **in-app update dialog** showing scrollable GitHub release notes with one-click SHA-256 verified installer download into `<installDir>\cache\`, automatic launch, and post-update cache cleanup (Microsoft Store builds continue directing users to Store updates).
- Added **Close window to system tray** and **Start minimized to tray on sign-in** app behavior settings persisted in `behavior.json` (#15).
- Added **FluxScale Models (CC BY-NC 4.0)** license and attribution notice to the in-app license viewer (#16).
- Added automatic target window screenshot capture when opening the **HUD protection** region editor (#17).
- Added **application icons** beside window titles in the target window selector dropdown (with off-UI-thread extraction and legacy masked-icon transparency support).
- Added a GitHub Actions workflow (`.github/workflows/release-notes.yml`) that automatically appends a bilingual download guide to GitHub Releases.

### Changed

- Updated **FlyHigh Engine** to [0.26.0 `main` `e29a575`](https://github.com/getflyhigh/flyhigh-engine/commit/e29a575b0e57f1b4c397630a8685c35e46644406) (#151–#155: bounded even-pacing delay, static repeating-pattern stability, time-aware `FH_Contrail`, `Contrail::Auto` for `FlyHighFG2s`, and HDR brightness clamping) and raised FlyHigh Pacer `even_source` `delay_max_ms` to 120 ms to match #151.
- Updated **Frayxel** to SDK **0.9.1** ([`4d9188e`](https://github.com/shiquc/Frayxel-Frame-Generation/commit/4d9188e0d233ed9ee0e8f0377b769452bc139d2c)), bringing enhanced SDR static HUD contour protection (`v0.8.4`) and Edge V4 edge brightness refinement (`v0.9.1`).
- Optimized host-side frame pacing and GPU pipeline without modifying upstream engines:
  - Replaced `std::thread::sleep` on intermediate frame pacing across FlyHigh, Frayxel, and RIFE with a high-resolution Windows waitable timer + short spin finish (`precise_sleep`) for tighter frame-time consistency.
  - Replaced per-frame shader conversions with zero-shader hardware `copy_texture_to_texture` (using `BGRA8` input with automatic `RGBA8` fallback) and fused command submissions for Frayxel, RIFE, and native HDR capture, plus batched DX12 resource barriers and active-slot-only transitions.
  - Skipped redundant HDR `pack_hdr`/`unpack_hdr` passes and two full-resolution FP16 intermediate textures when using linear or nearest scaling on linear FP16 sources.
- Updated the NSIS installer to perform a clean replacement of existing `app/` directories (checking for running instances) and added bilingual English/Chinese installer license terms.
- Removed the redundant `FrayxelHint` banner from the frame generation panel and removed the unused "See the difference" preview section from the READMEs.

### Fixed

- Fixed engine-unsupported controls reappearing after app restart until the frame generation engine was re-selected, and updated `ui/packages.lock.json` for `win-arm64`.
- Fixed output FPS accounting and adaptive phase budgeting in the render loop.
- Fixed `flyhighfg2s` checksum drift in `packaging/models.ps1` and made `tools/sync-flyhigh.ps1` automatically keep model checksums in sync.

## 0.2.10

### Added

- Upgraded **FlyHigh Engine** to [0.26.0](https://github.com/getflyhigh/flyhigh-engine/commit/3355f6728e8886ddd49ecb9ab4ff87df5fb06132) (`main` `3355f67`, zero local patches), bringing faster DX12/Vulkan shaders, bitset static-HUD protection with lower VRAM usage, faster pair and intermediate frame rendering, `FH_Anchor` support for `FlyHighFG2s` with linear time, and Pacer/HDR/device-loss stability fixes.
- Upgraded **Frayxel** to SDK **0.8.1** ([`c521d94`](https://github.com/shiquc/Frayxel-Frame-Generation/commit/c521d94e5938d9e748e6fac88414f76c2985f93e)), adding the new **Balanced** mode (`FXRT_BALANCED`) across DirectX 12, DirectX 11, and Vulkan (~1.17× faster near Standard quality, with automatic fallback to Standard if unsupported) and UNORM8-accelerated SDR Performance mode (~1.62× faster).
- Added a configurable **Auto-grab start / stop** global hotkey (`F11` by default, disabled by default) that immediately grabs and starts the foreground game window externally, runs a 5-second countdown from inside FluxScale, or stops an active session (#12).
- Added a seasonal Christmas Santa-hat logo easter egg displayed from December 24 through January 2.
- Added **GPU priority level** (`High (4)` / `Realtime (5)`) persistence to profiles (auto-saved when changed, while keeping the elevation toggle off by default on startup).

### Changed

- Switched the **Competitive** quick preset from Frayxel Standard to **Frayxel Balanced · 2×**.
- Changed the default **Boost GPU priority** target level to **Realtime (5)** (toggle remains off by default).
- Hidden engine-unsupported controls instead of greying them out across **FlyHigh**, **Frayxel**, **FluxScale**, and **RIFE** for a cleaner settings layout.
- Removed obsolete root test build scripts (`build4x.ps1`, `build46.ps1`, `build-stability.ps1`).
- Updated [UPSTREAM.md](UPSTREAM.md), READMEs, localizations, and smoke test suites to cover Frayxel Balanced and UI visibility rules.

### Fixed

- Fixed the default profile (`default.json`) retaining stale game process/window bindings across restarts and showing residual "No window found for *.exe" notices.
- Fixed border crop settings not persisting across restarts by automatically saving crop changes on **Apply crop** and **Restore**.
- Fixed `Scheduler::factor()` reporting `2×` instead of `1×` when FlyHigh Pacer passes through a source already running at or above the target FPS limit.

## 0.2.9

### Added

- Added **FluxScale Pro R3** (`fsfg-pro`) to the FluxScale self-developed model selector.
- Upgraded **Frayxel** to SDK **0.7.5** (ABI V2) with 5× and 6× multipliers, scRGB HDR support, cross-backend wide motion search, and arbitrary-timestamp adaptive frame generation up to 6× across DirectX 12, DirectX 11, and Vulkan.
- Upgraded **FlyHigh Engine** to [0.25.1](https://github.com/getflyhigh/flyhigh-engine/commit/e4c2bf1c896359b71ed0cef32bc96d611cbd0138) (`main` `e4c2bf1`), bringing cheaper static-HUD pair passes, FP16 Winograd intermediate storage, fused residual rounding fixes, and the `conv_patch.wgsl` shared-memory 3×3 convolution autotune candidate.
- Added a **High (4) / Realtime (5)** target level selector beside **Boost GPU priority**, with bilingual pros/cons tooltips and live switching.
- Added [UPSTREAM.md](UPSTREAM.md) to track bundled upstream engine/model versions and commits, [tools/sync-flyhigh.ps1](tools/sync-flyhigh.ps1) for zero-patch FlyHigh upstream syncs, and [tests/full-smoke.ps1](tests/full-smoke.ps1) for one-command end-to-end smoke testing across all engines and models.

### Changed

- Synced **Frayxel Frame Generation** license from MPL 2.0 to **MIT** (upstream `40be0bc`) across notices, in-app license viewer, READMEs, and UI smoke tests.
- Removed all local Rust patches from `vendor/flyhigh/` by moving Frayxel Vulkan compute device creation (`Engine::with_device`) and Pacer diagnostics (`Pacer::report`) into `engine/`.
- Updated the debug window to retain the last session's metrics, live telemetry, and history chart after stopping until a new session starts.
- Updated **Competitive** and **Video** quick preset descriptions in `README.md` and `readme/README.zh-CN.md` to match the current Frayxel Standard and RIFE defaults.

### Fixed

- Fixed **FlyHigh Pacer** reverse frame-generation throttling (e.g. 64 FPS input dropping to 47 FPS output when the target FPS was lower than the monitor refresh rate) by using `fps_limit` instead of `min_present_interval_ms`.
- Enabled **PerMonitorV2** DPI awareness and DPI-scaled window sizing so WinUI fonts stay sharp under Windows display scaling.
- Disambiguated identical GPU models in the GPU selector and telemetry using LUID-based selectors and numbered labels.
- Fixed `tests/ui-smoke.ps1` compatibility under PowerShell 7 (`pwsh`) and UIAutomation timing around profile rename/switching, and synced RIFE models across all build scripts.

## 0.2.8

### Added

- Integrated pure-wgpu **Practical-RIFE** (`RIFE v4.22-lite` and `RIFE v4.26`, MIT License) as a dedicated video frame interpolation engine with duplicate-frame skipping, scene-cut protection, and adaptive 60 FPS targeting.
- Added **Lite R3** (`fsfg-lite`) to the FluxScale model selector while preserving **Base R3** on existing profiles.
- Added an **Auto-grab & start** button with a five-second countdown to automatically select the foreground window and start capture.
- Added FluxScale-Models and Practical-RIFE credits, badges, and license entries.

### Changed

- Switched the **Video** quick preset to **RIFE v4.22-lite** with adaptive 60 FPS targeting and Lanczos scaling.
- Removed the experimental label from the **FluxScale** engine and clarified self-developed model names.

### Fixed

- Excluded invalid negative QPC–PTS timestamp samples from capture/delay averages and measured `work_ms` directly.

## 0.2.7

### Added

- Added **FluxScale (Experimental)** as a third frame generation engine. Its initial model was **FSFG Base R3**.
- Released the **FluxScale (FSFG) model weights** under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/). Commercial use requires separate permission.
- Added **Boost GPU priority** to help the renderer compete for GPU time when a game is using most of the GPU. The switch is off by default, requires administrator approval and may reduce the game's native frame rate.
- Added 192p, 240p and 288p motion estimation options. Lower settings reduce GPU workload while preserving output resolution, but may increase ghosting around moving objects.

### Changed

- Switched the **Competitive** preset to **Frayxel Standard** with 2× frame generation and low latency.
- Fused residual operations in FSFG Base R3. Fast mode now reuses motion estimates across intermediate frames at 3× and 4×.
- Adjusted cooldowns in FlyHigh and FluxScale to reduce consecutive skips after minor timing overruns.
- Updated FluxScale's automatic motion resolution scaling and added gradual recovery to higher multipliers after a stall.
- Updated English and Chinese tooltips.

### Fixed

- Fixed mouse wheel scrolling in the app and dark mode styling in the border crop editor.
- Corrected GPU cost estimates and suggested frame rate limits for 3× and 4× generation when intermediate frames share motion estimates.

### Known issues

- **FluxScale (Experimental)** can still stutter or fall short of the selected multiplier under heavy GPU load, particularly at 4×.

## 0.2.6

### Added

- Added **Frayxel** frame generation with Standard and Performance modes on DirectX 11, DirectX 12 and Vulkan. AI fusion supports 2× on DirectX 11.

### Fixed

- Fixed cursor alignment when scaling content to fullscreen.

## 0.2.5

### Added

- Updated FlyHigh Engine to [0.25.0](https://github.com/getflyhigh/flyhigh-engine/commit/f1c4db41bcc291429d3142b73ff17f2dc55eb02a). Added optional Crosswind, Vernier, HUD locking modes, FP16 interpolation, stepped warm-up, automatic FG2 / FG2s selection and Pacer scheduling controls.
- Added active model, motion correction, stream memory and sliced-pair diagnostics.
- Added a selectable **Vulkan** render backend alongside the default **DirectX 12** backend.
- Added an optional **Autotune GPU kernels** toggle with a persistent `TuneCache`.

### Changed

- Routed device-loss errors through GPU recovery and limited refinement passes to each selected model's supported range.
- Restored profile controls after changing a program binding.
- Registered captured SDR shared textures directly into the frame-generation stream.
- Optimized scaling shaders and merged multi-pass scaling into a single GPU command submission.
- Standardized the default frame generation model and quick presets on **FlyHighFG2**.

### Fixed

- Fixed inflated WGC skipped-frame counts, callback FPS and input bandwidth readings after pausing and resuming capture.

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
