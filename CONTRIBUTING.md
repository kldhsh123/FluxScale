# Contributing to FluxScale

[English overview](README.md) · [简体中文贡献指南](readme/CONTRIBUTING.zh-CN.md)

## Build locally on Windows

Use an x64 Windows 10 (2004 or later) or Windows 11 machine with a DX12 GPU for interactive tests. Install Git, Visual Studio Build Tools with **Desktop development with C++**, MSVC x64 tools, the Windows 11 SDK (10.0.26100), the .NET 10 SDK and Rust stable via rustup. Use a Developer PowerShell window at the repository root.

```powershell
git clone https://github.com/kldhsh123/FluxScale.git
Set-Location FluxScale
rustup default stable-x86_64-pc-windows-msvc
.\build.ps1 -Test
.\FluxScale.cmd
```

The initial build requires network access to crates.io, NuGet and Microsoft's GitHub releases. The script verifies the pinned DXC archive and DLLs. The [FlyHigh snapshot](vendor/flyhigh/README.md), shaders and weights are included in Git. No submodule, Git LFS or separate model download is required.

The self-contained build is in `artifacts/FluxScale-win-x64`. Close that copy before rebuilding. Use `./build.ps1 -EngineOnly` for Rust changes or `./build.ps1 -UIOnly` for WinUI changes after a full build. The UI launches the engine from its own directory.

## Where to work

- `engine/main.rs` handles line-delimited JSON commands and session lifetime. Capture, rendering, pacing, pointer handling and monitoring live in separate modules under `engine/`.
- `ui/` contains the WinUI 3 application, profiles and localizations. Keep keys and format placeholders in sync in both files under `ui/Languages/`. Preserve saved option indices and provide defaults for new settings.
- `vendor/flyhigh/` contains the two Rust crates used here and their assets. Document upstream changes and refresh the model hashes in `packaging/models.ps1` when changing weights. Retain [attribution and noncommercial terms](vendor/flyhigh/models/WEIGHTS_LICENSE.md).
- Commit both lockfiles when dependencies change. Exclude local tools, build products, personal profiles and logs.

## Test changes

```powershell
.\build.ps1 -Test
.\tests\smoke.ps1 -HD
.\tests\ui-smoke.ps1
```

The first command runs Rust tests and builds both processes. The other scripts open temporary windows on an unlocked Windows desktop. Keep the test window visible and avoid moving focus. The UI test uses isolated profiles. For targeted checks, run `./tests/smoke.ps1 -Pacer -HD`, `./tests/smoke.ps1 -Filter 4` (FSR), `./tests/smoke.ps1 -Filter 5` (NIS), or `./tests/smoke.ps1 -Resize`. Hardware-dependent checks include `-Hdr` and `-Dxgi`. Run `./tests/smoke.ps1 -HD -Model FlyHighFG2s -Internal 480` and repeat with FlyHighFG2 and FlyHighFG. Compare HUD stability and camera turns in a real game before release. Hosted CI builds and runs Rust tests. Desktop and GPU tests run locally.

For a staged WGC comparison, use the same desktop workload for both runs.

```powershell
.\tests\smoke.ps1 -PipelineTest -Adaptive -Model FlyHighFG2s -Internal 360 -PipelineDepth 1
.\tests\smoke.ps1 -PipelineTest -Adaptive -Model FlyHighFG2s -Internal 360 -PipelineDepth 2
```

The script measures capture and copy alone, display without generation, generation without scene detection, then generation with scene detection. The first stage deliberately presents zero frames. Compare capture FPS, output FPS, display wait and GPU load together. Repeat the runs under similar GPU load before drawing conclusions about queue depth.


## Reproduce the comparison

Install Python 3 and Pillow on the same GPU-equipped machine. From the repository root run the following after a full build.

```powershell
python -m pip install Pillow
python readme/demo.py source
.\build.ps1 -Demo
python readme/demo.py compose "$env:WINDIR\Fonts\arialbd.ttf"
```

The first script writes 49 original RGBA frames under `target/demo`, including the closing frame of the loop. The Rust example uploads them at 12 FPS timestamps, requests phases 0.25, 0.5 and 0.75 from FlyHigh on DX12 and reads back 144 generated frames. The last command writes `readme/comparison.gif`. It holds each input for four frames on the left and inserts three generated frames per interval on the right. Eleven 20 ms frames and one 30 ms frame per group average 48 FPS over four seconds. The checked-in image uses DejaVu Sans Bold. Pass its font path instead of Arial to match the typography.

## Submit a change

Open a focused pull request explaining what changed, why, and which checks you ran. Include screenshots for UI changes. For performance claims, record the GPU, driver, input size, source FPS, capture API, frame generation settings and capture-to-submit time. Redact personal window titles and file paths from logs.

## Package and release

Install NSIS 3 with the Modern UI 2 files. Start from a fresh checkout for distribution.

For a new release, run `py packaging/version.py` with Python 3.9+ to increment the patch version. Pass `minor`, `major` or a specific version such as `0.3.0`. Append `--dry-run` to preview the Rust, WinUI and Store manifest changes. Update `CHANGELOG.md` separately.

```powershell
.\build.ps1 -Test
.\packaging\release.ps1
```

Use `-PortableOnly` to skip NSIS. The installer is a single executable that installs both processes and their runtime files in a user-selected writable folder, defaulting to `%LOCALAPPDATA%\Programs\FluxScale`. The release script runs `packaging/manifest.ps1` to generate the uninstall file list before compiling the installer. The portable archive contains one FluxScale folder. The packages are unsigned.

Publish a GitHub Release from the matching tag, for example `v0.3.0`. The [workflow](.github/workflows/release.yml) builds on Windows and attaches the installer, portable ZIP and SHA-256 checksums to that release. Publishing a prerelease works too. A tag push alone does not trigger publication. Pull requests and manual runs only produce Actions artifacts. The release job needs repository contents write access and a release that accepts asset uploads.

### Runtime verification

Run `./tests/smoke.ps1 -SoakSeconds 1800` to sample process-local GPU memory after warm-up. Compare the early and late windows and inspect the trend before attributing growth to a leak. Record the GPU, driver, Windows build, resolution and profile for each run.

For release qualification repeat WGC, resizing and focus recovery on NVIDIA, AMD and Intel systems. Test lock/unlock, sleep and hibernation separately while a disposable window is selected. Check that no unrelated window is captured, the cursor is released on pause and the original source resumes or a recoverable error appears. Confirm that closing the source stops output. Compare HUD edges and abrupt camera turns with and without protection on the same scene.
