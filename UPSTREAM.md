# Upstream Engines & Models Tracking

This document records the upstream repositories, last merged versions, commit hashes, licenses, and sync procedures for the frame generation engines and models bundled in FluxScale (KineFrame), making future upstream syncs easy to track and audit.

## Summary

| Component | Upstream Repository | Last Merged Version | Last Merged Commit | Sync Date | License | Local Path |
| --- | --- | --- | --- | --- | --- | --- |
| **FlyHigh Engine** | [getflyhigh/flyhigh-engine](https://github.com/getflyhigh/flyhigh-engine) | `v0.25.1` (`main`) | [`e4c2bf1c896359b71ed0cef32bc96d611cbd0138`](https://github.com/getflyhigh/flyhigh-engine/commit/e4c2bf1c896359b71ed0cef32bc96d611cbd0138) | 2026-12-21 | Code: Apache 2.0; Weights: CC BY-NC 4.0 | `vendor/flyhigh/` |
| **Frayxel Frame Generation (FXFG)** | [shiquc/Frayxel-Frame-Generation](https://github.com/shiquc/Frayxel-Frame-Generation) | `v0.7.5` | [`40be0bc8d3a07b5ec9baa494b97ce639125f2532`](https://github.com/shiquc/Frayxel-Frame-Generation/commit/40be0bc8d3a07b5ec9baa494b97ce639125f2532) | 2026-12-21 | MIT | `vendor/frayxel/` |
| **FluxScale Models (FSFG)** | [kldhsh123/FluxScale-Models](https://github.com/kldhsh123/FluxScale-Models) | `Lite R3` / `Base R3` / `Pro R3` | First-party weights (synced in-repo) | 2026-12-20 | CC BY-NC 4.0 | `models/fsfg-lite/`, `models/fsfg-base/`, `models/fsfg-pro/` |
| **Practical-RIFE** | [hzwer/Practical-RIFE](https://github.com/hzwer/Practical-RIFE) | `RIFE v4.22-lite` / `RIFE v4.26` | Official release weights (pure-wgpu runtime) | 2026-12-20 | MIT | `models/rife-v4.22-lite/`, `models/rife-v4.26/`, `engine/render/rife/` |

---

## Upstream Details & Sync Procedures

### 1. FlyHigh Engine (`vendor/flyhigh/`)

- **Base tag**: `v0.25.1` (`2b5e7f887396ef198fd8fd424361a573954e4a4d`)
- **Merged `main` commit**: `e4c2bf1c896359b71ed0cef32bc96d611cbd0138`
  - Includes `v0.25.1` (cheaper pair pass with static HUD protection, tune table fixes), `#121` (store Winograd `V` in f16 on the f16 path), `#124` (preserve both rounding steps in fused residual kernels), and `#122` (`conv_patch.wgsl` shared-memory tiled 3x3 conv autotune candidate).
- **Local Rust patches**: **None** (`vendor/flyhigh/crates/`, `shaders/`, and `models/` are 100% unmodified upstream).
  - Frayxel Vulkan `shaderStorageImageWriteWithoutFormat` device creation lives in `engine/render/frayxel/vulkan.rs` via `Engine::with_device`.
  - Pacer refresh fallback and diagnostics live in `engine/pacing.rs` via `Pacer::report()` and `Pacer::options()`.
- **How to sync future updates**: Run `.\tools\sync-flyhigh.ps1` (or `.\tools\sync-flyhigh.ps1 -Ref <tag-or-commit>`). The script mirrors upstream crates/shaders/models, automatically trims `vendor/flyhigh/Cargo.toml` to the two vendored workspace members, updates `Cargo.lock`, and updates this file.

### 2. Frayxel Frame Generation (`vendor/frayxel/`)

- **SDK version**: `0.7.5` (D3D11 / D3D12 / Vulkan Win64 SDKs + AI `motion.json`)
- **Last synced commit**: `40be0bc8d3a07b5ec9baa494b97ce639125f2532` (2026-12-21, relicensed from MPL 2.0 to MIT; the v0.7.5 DLL binaries were built at `f64ddcf2c3aea10bc0d9db290cdfe72a75bc5641` with identical SHA-256 checksums).
- **No local binary modifications**. When upgrading the SDK, update the DLL SHA-256 checksums in `build.ps1`, `build-stability.ps1`, `build46.ps1`, and `build4x.ps1`, as well as `vendor/frayxel/NOTICE-Frayxel.txt`.

### 3. FluxScale Models (`models/fsfg-*`) & Practical-RIFE (`models/rife-*`)

- **FluxScale (FSFG)**: `fsfg-lite` (Lite R3), `fsfg-base` (Base R3), and `fsfg-pro` (Pro R3) model bundles loaded by `engine/render/model.rs`.
- **Practical-RIFE**: Converted `rife-v4.22-lite` and `rife-v4.26` weights executed by the native wgpu pipeline in `engine/render/rife/`.
- When updating model weights, update the manifest checksums in the build scripts (`build*.ps1`).
