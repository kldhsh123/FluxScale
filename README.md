<p align="center"><img src="ui/Assets/FluxScale.png" width="88" alt="FluxScale logo"></p>
<h1 align="center">FluxScale</h1>
<p align="center">Real-time frame generation and spatial upscaling for Windows</p>
<p align="center"><a href="https://github.com/kldhsh123/FluxScale/releases">Download</a> · <a href="readme/README.zh-CN.md">简体中文</a> · <a href="CONTRIBUTING.md">Build from source</a></p>

FluxScale captures a windowed game or video player, generates intermediate frames on the GPU and displays the result in a draggable preview or a click-through fullscreen overlay. You can use frame generation and scaling independently. A WinUI 3 interface controls a separate Rust engine via local JSON messages.

## See the difference

![The same car at normal speed. The left view holds each source frame while the right view inserts three FlyHigh-generated frames.](readme/comparison.gif)

Watch the front wheel as the car crosses the road markings. **Left** holds the 12 FPS input. **Right** inserts three GPU-generated frames between each pair for a 48 FPS sequence. Both sides play at normal speed.

This is an original synthetic scene processed offline through the same FlyHigh Stream API used by FluxScale. The GIF contains 48 source frames and 144 generated frames. It illustrates interpolation quality, including possible edge artifacts. Live performance depends on GPU headroom, source cadence and display refresh rate. [Reproduce the GIF](CONTRIBUTING.md#reproduce-the-comparison).

## Get started

Use Windows 10 version 2004 or later on x64, a DirectX 12 GPU and an up-to-date graphics driver.

1. Open [Releases](https://github.com/kldhsh123/FluxScale/releases). Run the **Setup.exe** for a per-user installation, or extract the **Portable.zip** and run **FluxScale.exe** inside the folder. Keep the engine, models and runtime files together.
2. Start a game in windowed or borderless mode. Refresh the window list and select the game.
3. Select **Balanced** and **WGC**, then select **Start**. All four presets use **Full screen**. For a separate window, choose **Windowed preview** after applying a preset.
4. Add a game profile and save your settings. Selecting that profile later looks for the saved program and window. Global shortcuts start disabled.

## Quick presets

Start with **Balanced** in the **Basics** tab. Switch presets to try a different trade-off, then save the profile to keep your changes.

| Preset | When to use it | What changes |
| --- | --- | --- |
| Balanced | First run or everyday play | Fixed 2× generation, performance mode and edge-adaptive sharpening |
| Competitive | Fast camera movement where input response matters | FlyHigh Pacer targets 144 FPS with responsive scheduling and a one-frame presentation queue. VSync is off, so tearing is possible. |
| Casual | Slower games where image detail matters more than latency | Adaptive generation targets 120 FPS with FSR 1 upscaling and performance mode off. |
| Video | Watching a movie or stream | Fixed 2× generation and Lanczos scaling. A 24 FPS source targets 48 FPS. |

## Performance and capture

Frame generation can add latency. Output FPS counts submissions to the swap chain. The game still processes input at its own rate. If the GPU is saturated, try capping the game's FPS or enabling performance mode.

**Capture and privacy.** WGC captures the selected window. DXGI crops the desktop and can include overlapping windows. It pauses on focus loss. Cross-GPU copies can add latency. Experimental scRGB HDR requires WGC and Windows HDR. The model's 8-bit intermediate representation may show banding.

## Development and credits

See [CONTRIBUTING.md](CONTRIBUTING.md) for local development, testing and release packaging. [Report an issue](https://github.com/kldhsh123/FluxScale/issues) with your GPU, Windows version, capture method and reproduction steps.

FluxScale by [kldhsh123](https://github.com/kldhsh123) is distributed under [GPL v3](LICENSE). Thanks to [FlyHigh Engine](https://github.com/getflyhigh/flyhigh-engine) by getflyhigh for frame generation and pacing. The [engine code](vendor/flyhigh/LICENSE) uses Apache 2.0. **The bundled FlyHighFG weights are licensed separately under [CC BY-NC 4.0](vendor/flyhigh/models/WEIGHTS_LICENSE.md). Commercial use of those weights requires separate permission.** See the [upstream notice](vendor/flyhigh/NOTICE).

Thanks to [AMD FidelityFX FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR), [NVIDIA Image Scaling](https://github.com/NVIDIAGameWorks/NVIDIAImageScaling) and [Microsoft DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler). See [scaling notices](LICENSE-Scaling.txt) and the license files included with the Windows builds.
