# Upstream Engines & Models Tracking

This document records the upstream repositories, last merged versions, commit hashes, licenses, and sync procedures for the frame generation engines and models bundled in FluxScale (KineFrame), making future upstream syncs easy to track and audit.

## Summary

| Component | Upstream Repository | Last Merged Version | Last Merged Commit | Sync Date | License | Local Path |
| --- | --- | --- | --- | --- | --- | --- |
| **FlyHigh Engine** | [getflyhigh/flyhigh-engine](https://github.com/getflyhigh/flyhigh-engine) | `v0.26.0` (`main`) | [`e29a575b0e57f1b4c397630a8685c35e46644406`](https://github.com/getflyhigh/flyhigh-engine/commit/e29a575b0e57f1b4c397630a8685c35e46644406) | 2026-12-31 | Code: Apache 2.0; Weights: CC BY-NC 4.0 | `vendor/flyhigh/` |
| **Frayxel Frame Generation (FXFG)** | [shiquc/Frayxel-Frame-Generation](https://github.com/shiquc/Frayxel-Frame-Generation) | `v0.9.1` | [`4d9188e0d233ed9ee0e8f0377b769452bc139d2c`](https://github.com/shiquc/Frayxel-Frame-Generation/commit/4d9188e0d233ed9ee0e8f0377b769452bc139d2c) | 2026-12-31 | MIT | `vendor/frayxel/` |
| **FluxScale Models (FSFG)** | [kldhsh123/FluxScale-Models](https://github.com/kldhsh123/FluxScale-Models) | `Lite R3` / `Base R3` / `Pro R3` | [`b50d347`](https://github.com/kldhsh123/FluxScale-Models/commit/b50d347) (first-party weights synced in-repo) | 2026-12-20 | CC BY-NC 4.0 | `models/fsfg-lite/`, `models/fsfg-base/`, `models/fsfg-pro/` |
| **Practical-RIFE** | [hzwer/Practical-RIFE](https://github.com/hzwer/Practical-RIFE) | `RIFE v4.22-lite` / `RIFE v4.26` | Official release weights (pure-wgpu runtime) | 2026-12-20 | MIT | `models/rife-v4.22-lite/`, `models/rife-v4.26/`, `engine/render/rife/` |

---

## Upstream Details & Sync Procedures

### 1. FlyHigh Engine (`vendor/flyhigh/`)

- **Base tag**: `v0.26.0` (`db3b3d5c4fb71a623daa8c94567190a899bcd3cb`)
- **Merged `main` commit**: `e29a575b0e57f1b4c397630a8685c35e46644406`
  - Includes `v0.26.0` (#134, #135, #137, #138, #139, #125), earlier post-`v0.26.0` commits (#145, #147, #148, #149, #150), and the latest `main` improvements:
    - `#151`: Even pacing bounded delay, no startup stall, faster rate recovery, and display-tick capture cadence fix.
    - `#152`: Precise motion keeps still repeating patterns (grilles, stripes, checkers) stationary.
    - `#153`: `FH_Contrail` accounts for inter-frame time steps on uneven input frame spacing.
    - `#154`: `Contrail::Auto` default (turns contrail off by default for `FlyHighFG2s`, `models/flyhighfg2s/flyhighfg.json`).
    - `#155`: HDR luminance clamping so generated frames are never brighter than their source pixels, plus SDR-in-HDR static protection parity.
- **Local Rust patches**: **None** (`vendor/flyhigh/crates/`, `shaders/`, and `models/` are 100% unmodified upstream).
  - Frayxel Vulkan `shaderStorageImageWriteWithoutFormat` device creation lives in `engine/render/frayxel/vulkan.rs` via `Engine::with_device`.
  - Pacer refresh fallback and diagnostics live in `engine/pacing.rs` via `Pacer::report()` and `Pacer::options()`.
- **How to sync future updates**: Run `.\tools\sync-flyhigh.ps1` (or `.\tools\sync-flyhigh.ps1 -Ref <tag-or-commit>`). The script mirrors upstream crates/shaders/models, automatically trims `vendor/flyhigh/Cargo.toml` to the two vendored workspace members, updates FlyHigh model hashes in `packaging/models.ps1`, updates `Cargo.lock`, and updates this file.

### 2. Frayxel Frame Generation (`vendor/frayxel/`)

- **SDK version**: `0.9.1` (D3D11 / D3D12 / Vulkan Win64 SDKs + AI `motion.json`; ARM64 built from matching source via `tools/build-frayxel-arm64.ps1`)
- **Last synced commit**: `4d9188e0d233ed9ee0e8f0377b769452bc139d2c` (2026-12-31, official Windows x64 v0.9.1 three-backend SDK release)
  - `v0.8.4`: Stronger static HUD contour protection in Standard and Balanced SDR modes, plus optional Vulkan BGRA8 direct output (`FXRT_BGRA_OUTPUT` / `FXRT_CAP_BGRA_OUTPUT`).
  - `v0.9.0`: Optical-flow caching and on-demand synthesis (`FXRT_CAP_CACHED_FLOW`) across D3D11, D3D12, and Vulkan while preserving the V2 batch ABI.
  - `v0.9.1`: Edge V4 edge brightness correction in Standard and Balanced SDR synthesis.
- **No local binary modifications**. When upgrading the SDK, update the DLL SHA-256 checksums in `build.ps1`, the default commit ref in `tools/build-frayxel-arm64.ps1`, and `vendor/frayxel/NOTICE-Frayxel.txt`.

### 3. FluxScale Models (`models/fsfg-*`) & Practical-RIFE (`models/rife-*`)

- **FluxScale (FSFG)**: `fsfg-lite` (Lite R3), `fsfg-base` (Base R3), and `fsfg-pro` (Pro R3) model bundles loaded by `engine/render/model.rs`.
- **Practical-RIFE**: Converted `rife-v4.22-lite` and `rife-v4.26` weights executed by the native wgpu pipeline in `engine/render/rife/`.
- When updating model weights, update the manifest checksums in `packaging/models.ps1`.
