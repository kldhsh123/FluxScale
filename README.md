<p align="center"><img src="ui/Assets/FluxScale.png" width="88" alt="FluxScale logo"></p>
<h1 align="center">FluxScale</h1>
<p align="center">Real-time frame generation and spatial upscaling for Windows</p>

<p align="center">
  <a href="https://github.com/kldhsh123/FluxScale/releases"><img src="https://img.shields.io/github/v/release/kldhsh123/FluxScale?style=flat-square&labelColor=57606a&color=0d9488&label=release" alt="Release"></a>
  <a href="https://github.com/kldhsh123/FluxScale/releases"><img src="https://img.shields.io/github/downloads/kldhsh123/FluxScale/total?style=flat-square&labelColor=57606a&color=0d9488&label=downloads" alt="Downloads"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078d4?style=flat-square&labelColor=57606a" alt="Platform: Windows 10/11 x64">
  <br>
  <a href="https://github.com/kldhsh123/FluxScale-Models"><img src="https://img.shields.io/badge/uses-FluxScale-1c1c1f?style=flat-square&labelColor=57606a" alt="Uses FluxScale"></a>
  <a href="https://github.com/shiquc/Frayxel-Frame-Generation"><img src="https://img.shields.io/badge/uses-Frayxel-1c1c1f?style=flat-square&labelColor=57606a" alt="Frayxel"></a>
  <a href="https://github.com/getflyhigh/flyhigh-engine"><img src="https://img.shields.io/badge/uses-FlyHigh-1c1c1f?style=flat-square&labelColor=57606a&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxMDAgMTAwIj48ZyB0cmFuc2Zvcm09InRyYW5zbGF0ZSgtMi40MiAtNC41Nikgc2NhbGUoMS4wNjk4KSIgZmlsbD0iI0ZGRkZGRiI%2BPHBhdGggZD0iTTkxLjM2IDcuNTFMNi4wMCA4NC4wMEw0OC4wMSA2MS40OFoiLz48cGF0aCBmaWxsLW9wYWNpdHk9Ii40NSIgZD0iTTkyLjY0IDguNDlMNTEuOTkgNjQuNTJMNzAuMDAgOTQuMDBaIi8%2BPC9nPjwvc3ZnPg%3D%3D" alt="Uses FlyHigh"></a>
  <a href="https://github.com/hzwer/Practical-RIFE"><img src="https://img.shields.io/badge/uses-RIFE-1c1c1f?style=flat-square&labelColor=57606a" alt="Uses RIFE"></a>
  <img src="https://img.shields.io/badge/GPU-DX12%20%2F%20Vulkan-1c1c1f?style=flat-square&labelColor=57606a" alt="GPU: DX12 / Vulkan">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL%20v3-1c1c1f?style=flat-square&labelColor=57606a" alt="License: GPL v3"></a>
</p>

<p align="center"><a href="https://github.com/kldhsh123/FluxScale/releases">Download</a> · <a href="readme/README.zh-CN.md">简体中文</a> · <a href="CONTRIBUTING.md">Build from source</a> · <a href="https://discord.gg/CKrvgCyK4y">Discord</a> · <a href="https://qm.qq.com/cgi-bin/qm/qr?k=7rvmrvR100Is9aAp0ZsjmfiG7e0Cv6ZB&amp;jump_from=webapi&amp;authKey=mEN/epjvPHcT+Sb61/XO0Mi5egs2xJBhZm9Wm5MmgEWrpNa0ZOY3fzUf+pvqfijD">QQ Group: 330316577</a></p>

FluxScale brings real-time GPU frame generation and spatial upscaling to any windowed game, video, or app on Windows—with low-latency pacing, independent scaling, and a clean fullscreen overlay.

<p align="center"><a href="readme/FluxScale-en-US.png"><img src="readme/FluxScale-en-US.png" width="680" alt="FluxScale with game profiles, quick presets, frame generation, super resolution and output settings"></a></p>

<h2 align="center">See the difference</h2>

<h3 align="center">12 FPS vs 48 FPS</h3>

<p align="center"><a href="readme/FluxScale-12vs48.gif"><img src="readme/FluxScale-preview.gif" width="624" alt="Original 12 FPS on the left, FluxScale 4× on the right"></a></p>

<p align="center">This clip is from Rick Astley’s <em>Never Gonna Give You Up</em>.</p>

## Get started

Use Windows 10 version 2004 or later on x64 with an up-to-date graphics driver. FluxScale renders with DirectX 12 (default) or Vulkan. Frayxel’s DirectX 11 mode uses D3D11On12 and requires a DirectX 12 capable GPU.

1. Open [Releases](https://github.com/kldhsh123/FluxScale/releases). Run the **Setup.exe** for a per-user installation, or extract the **Portable.zip** and run **FluxScale.exe** inside the folder. Keep the engine, models and runtime files together.
2. Start a game in windowed or borderless mode. Refresh the window list and select the game.
3. Select **Balanced** and **WGC**, then select **Start**. All four presets use **Full screen**. For a separate window, choose **Windowed preview** after applying a preset.
4. Add a game profile and save your settings. Selecting that profile later looks for the saved program and window. Global shortcuts start disabled.

## Quick presets

Start with **Balanced** in the **All settings** tab. Switch presets to try a different trade-off, then save the profile to keep your changes.

| Preset | When to use it | What changes |
| --- | --- | --- |
| Balanced | First run or everyday play | FG2 with 480p motion estimation, fixed 2× generation, performance mode and edge-adaptive sharpening |
| Competitive | Fast camera movement where input response matters | Frayxel Balanced with fixed 2× generation, responsive scheduling, a one-frame presentation queue and linear scaling. VSync is off, so tearing is possible. |
| Casual | Slower games where image detail matters more than latency | FG2 uses automatic motion resolution. Adaptive generation targets 120 FPS with FSR 1 upscaling and performance mode off. |
| Video | Watching a movie or stream | RIFE v4.22-lite with adaptive generation targeting 60 FPS (duplicate-frame skipping and scene-cut protection) and Lanczos scaling. |

## Advanced frame generation

Apply a preset first, then open the advanced frame generation settings and save your profile. Presets reset the following overrides.

- **Crosswind** corrects scrolling and **Vernier** refines fine edges. Both need fast rendering and linear time. Try one at a time if GPU headroom is limited.
- **HUD locking** controls FH_Anchor with fast rendering and static HUD protection. Try the text and reticles option if a crosshair moves with the background.
- **Auto-select FG2 / FG2s** starts from FG2 and uses stepped warm-up to pick a model and pass count. It measures at stream creation, including when smart resolution reopens the stream. Warm-up may increase startup time.
- **Pacer scheduling** can split heavy GPU work across refreshes, smooth uneven input, favor latency near half refresh, and adjust presentation spacing and game frame timestamps. Leave arrival timing off for desktop and video.
- **Native HDR interpolation** keeps captured and generated frames in linear FP16. Use WGC, DirectX 12, Windows HDR, HDR output and fast rendering. Turn camera warp off. Strong repair runs at the safe setting.

The debug window shows the active model, stream memory estimate, sliced pair count and active motion corrections. The estimate excludes capture, display and driver allocations.

## Performance and capture

Frame generation can add latency. Output FPS counts submissions to the swap chain. The game still processes input at its own rate. If the GPU is saturated, try capping the game's FPS or enabling performance mode.

**Capture and privacy.** WGC captures the selected window. DXGI crops the desktop and can include overlapping windows. It pauses on focus loss. Cross-GPU copies can add latency. Experimental scRGB HDR requires WGC and Windows HDR. The default 8-bit interpolation path may show banding.

[Changelog](CHANGELOG.md)

## Development and credits

See the [contributing guide](CONTRIBUTING.md) ([简体中文](readme/CONTRIBUTING.zh-CN.md)) for local development, testing and release packaging. [Report an issue](https://github.com/kldhsh123/FluxScale/issues) with your GPU, Windows version, capture method and reproduction steps, or join the community on [Discord](https://discord.gg/CKrvgCyK4y) and [QQ Group (330316577)](https://qm.qq.com/cgi-bin/qm/qr?k=7rvmrvR100Is9aAp0ZsjmfiG7e0Cv6ZB&jump_from=webapi&authKey=mEN/epjvPHcT+Sb61/XO0Mi5egs2xJBhZm9Wm5MmgEWrpNa0ZOY3fzUf+pvqfijD).

FluxScale by [kldhsh123](https://github.com/kldhsh123) is distributed under [GPL v3](LICENSE). Thanks to [FlyHigh Engine](https://github.com/getflyhigh/flyhigh-engine) by getflyhigh for frame generation and pacing. The [engine code](vendor/flyhigh/LICENSE) uses Apache 2.0. **The bundled FlyHighFG, FlyHighFG2 and FlyHighFG2s weights are licensed separately under [CC BY-NC 4.0](vendor/flyhigh/models/WEIGHTS_LICENSE.md). Commercial use of those weights requires separate permission.** See the [upstream notice](vendor/flyhigh/NOTICE).

The **FluxScale (FSFG) model weights** are hosted in [FluxScale-Models](https://github.com/kldhsh123/FluxScale-Models) and licensed separately under [Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)](https://creativecommons.org/licenses/by-nc/4.0/). Commercial use requires separate permission.

Thanks to [shiquc](https://github.com/shiquc) for [Frayxel Frame Generation](https://github.com/shiquc/Frayxel-Frame-Generation). The bundled DirectX 11, DirectX 12 and Vulkan SDKs and the AI motion fusion model use the [MIT License](vendor/frayxel/LICENSE-Frayxel.txt). See the [Frayxel notice](vendor/frayxel/NOTICE-Frayxel.txt) for corresponding source code and model links.

Thanks to Megvii Research / [hzwer](https://github.com/hzwer) for [Practical-RIFE](https://github.com/hzwer/Practical-RIFE). The bundled RIFE v4.22-lite and v4.26 video interpolation weights are distributed under the [MIT License](models/rife-v4.22-lite/LICENSE-RIFE.txt).

Thanks to [AMD FidelityFX FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR), [NVIDIA Image Scaling](https://github.com/NVIDIAGameWorks/NVIDIAImageScaling) and [Microsoft DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler). See [scaling notices](LICENSE-Scaling.txt) and the license files included with the Windows builds.