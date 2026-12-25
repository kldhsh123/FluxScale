# Upstream Engines & Models Tracking

This document records the upstream repositories, last merged versions, commit hashes, licenses, and sync procedures for the frame generation engines and models bundled in FluxScale (KineFrame), making future upstream syncs easy to track and audit.

## Summary

| Component | Upstream Repository | Last Merged Version | Last Merged Commit | Sync Date | License | Local Path |
| --- | --- | --- | --- | --- | --- | --- |
| **FlyHigh Engine** | [getflyhigh/flyhigh-engine](https://github.com/getflyhigh/flyhigh-engine) | `v0.26.0` (`main`) | [`3355f6728e8886ddd49ecb9ab4ff87df5fb06132`](https://github.com/getflyhigh/flyhigh-engine/commit/3355f6728e8886ddd49ecb9ab4ff87df5fb06132) | 2026-12-25 | Code: Apache 2.0; Weights: CC BY-NC 4.0 | `vendor/flyhigh/` |
| **Frayxel Frame Generation (FXFG)** | [shiquc/Frayxel-Frame-Generation](https://github.com/shiquc/Frayxel-Frame-Generation) | `v0.8.1` (`v2026.12.25`) | [`c521d94e5938d9e748e6fac88414f76c2985f93e`](https://github.com/shiquc/Frayxel-Frame-Generation/commit/c521d94e5938d9e748e6fac88414f76c2985f93e) | 2026-12-25 | MIT | `vendor/frayxel/` |
| **FluxScale Models (FSFG)** | [kldhsh123/FluxScale-Models](https://github.com/kldhsh123/FluxScale-Models) | `Lite R3` / `Base R3` / `Pro R3` | First-party weights (synced in-repo) | 2026-12-20 | CC BY-NC 4.0 | `models/fsfg-lite/`, `models/fsfg-base/`, `models/fsfg-pro/` |
| **Practical-RIFE** | [hzwer/Practical-RIFE](https://github.com/hzwer/Practical-RIFE) | `RIFE v4.22-lite` / `RIFE v4.26` | Official release weights (pure-wgpu runtime) | 2026-12-20 | MIT | `models/rife-v4.22-lite/`, `models/rife-v4.26/`, `engine/render/rife/` |

---

## Upstream Details & Sync Procedures

### 1. FlyHigh Engine (`vendor/flyhigh/`)

- **Base tag**: `v0.26.0` (`db3b3d5c4fb71a623daa8c94567190a899bcd3cb`)
- **Merged `main` commit**: `3355f6728e8886ddd49ecb9ab4ff87df5fb06132`
  - Includes `v0.26.0` (#134 DX12 skip redundant workgroup zero-init, #135 trusted shader loop-bound elision, #137 cheaper bitset static-protection & f16 global match + Pacer burst/fixed-factor/NaN fixes + HDR fixes, #138 cheaper fast render per generated frame, #139 clean device-loss timing exit, #125 strict 32-lane subgroup gating for `direct2`), plus post-`v0.26.0` `main` commits (#145 odd f16 tensor count fix, #147 carry-over at native network size, #148 `FH_Anchor` support for `FlyHighFG2s` with `linear_t`, #149 fast-render pair stage speedup, #150 isolated static-protection timing copies).
- **Local Rust patches**: **None** (`vendor/flyhigh/crates/`, `shaders/`, and `models/` are 100% unmodified upstream).
  - Frayxel Vulkan `shaderStorageImageWriteWithoutFormat` device creation lives in `engine/render/frayxel/vulkan.rs` via `Engine::with_device`.
  - Pacer refresh fallback and diagnostics live in `engine/pacing.rs` via `Pacer::report()` and `Pacer::options()`.
- **How to sync future updates**: Run `.\tools\sync-flyhigh.ps1` (or `.\tools\sync-flyhigh.ps1 -Ref <tag-or-commit>`). The script mirrors upstream crates/shaders/models, automatically trims `vendor/flyhigh/Cargo.toml` to the two vendored workspace members, updates `Cargo.lock`, and updates this file.

### 2. Frayxel Frame Generation (`vendor/frayxel/`)

- **SDK version**: `0.8.1` (D3D11 / D3D12 / Vulkan Win64 SDKs + AI `motion.json`)
- **Last synced commit**: `c521d94e5938d9e748e6fac88414f76c2985f93e` (tag `v2026.12.25`, 2026-12-25)
  - Adds `FXRT_BALANCED = 2` (full-resolution flow using lightweight UNORM8 fine search levels in SDR, ~1.17× faster near Standard quality; automatic fallback to Standard if unsupported).
  - Upgrades `FXRT_PERFORMANCE + FXRT_HALF_FLOW` in SDR to UNORM8 dual-layer half-resolution luma (~1.62× faster with full-size output and automatic FP16 fallback).
- **No local binary modifications**. When upgrading the SDK, update the DLL SHA-256 checksums in `build.ps1` and `vendor/frayxel/NOTICE-Frayxel.txt`.

### 3. FluxScale Models (`models/fsfg-*`) & Practical-RIFE (`models/rife-*`)

- **FluxScale (FSFG)**: `fsfg-lite` (Lite R3), `fsfg-base` (Base R3), and `fsfg-pro` (Pro R3) model bundles loaded by `engine/render/model.rs`.
- **Practical-RIFE**: Converted `rife-v4.22-lite` and `rife-v4.26` weights executed by the native wgpu pipeline in `engine/render/rife/`.
- When updating model weights, update the manifest checksums in `build.ps1`.
