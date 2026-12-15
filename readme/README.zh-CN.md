<p align="center"><img src="../ui/Assets/FluxScale.png" width="88" alt="FluxScale 标志"></p>
<h1 align="center">FluxScale</h1>
<p align="center">Windows 实时插帧与空间超分工具</p>
<p align="center"><a href="https://github.com/kldhsh123/FluxScale/releases">下载</a> · <a href="../README.md">English</a> · <a href="../CONTRIBUTING.md">本地开发</a></p>

FluxScale 捕获窗口化游戏或视频播放器的画面，在 GPU 上生成中间帧，再输出到可拖动的预览窗口或允许点击穿透的全屏覆盖层。插帧和缩放可以独立使用。WinUI 3 前端通过本地 JSON 消息控制 Rust 引擎。

## 插帧前后对比

### 12 FPS 对比 48 FPS

[![左侧为 12 FPS 原片，右侧为 FluxScale 四倍插帧](FluxScale-preview.gif)](FluxScale-12vs48.gif)

这段视频选自 Rick Astley 的《Never Gonna Give You Up》。

## 快速开始

需要 Windows 10 2004 或更高版本的 x64 系统、支持 DirectX 12 的显卡和较新的驱动。

1. 在 [Releases](https://github.com/kldhsh123/FluxScale/releases) 下载 **Setup.exe** 安装到当前用户，或将 **Portable.zip** 完整解压后运行 **FluxScale.exe**。请保留同目录的引擎、模型和运行库。
2. 以窗口化或无边框模式启动游戏，刷新窗口列表并选择游戏。
3. 选择「平衡」和 WGC，点击「开始」。四种预设都会切换到「全屏覆盖」。如需单独查看画面，请在应用预设后选择「独立预览窗口」。
4. 添加游戏配置并保存，下次选择配置时会自动查找相应程序和窗口。全局快捷键默认关闭。

## 四种快速预设

第一次使用，建议在「基础」页选择「平衡」。试过其他预设后，点击左侧「保存配置」即可保留当前设置。

| 预设 | 适用场景 | 主要设置 |
| --- | --- | --- |
| 平衡 | 初次使用或日常游戏 | 固定 2× 插帧，开启性能模式和边缘自适应锐化 |
| 竞技游戏 | 需要快速转动视角，优先考虑操作响应 | FlyHigh Pacer 以 144 FPS 为目标，调度设为响应优先，最大帧延迟为 1。关闭垂直同步，画面可能撕裂。 |
| 休闲游戏 | 节奏较慢、更看重画面细节的游戏 | 自适应插帧以 120 FPS 为目标，使用 FSR 1 放大，关闭性能模式。 |
| 视频 | 观看电影或直播 | 固定 2× 插帧，使用 Lanczos 缩放。以 24 FPS 片源为例，目标输出为 48 FPS。 |

## 性能与捕获

插帧会增加一定延迟。输出 FPS 统计提交到交换链的帧数，游戏自身的输入处理频率不变。显卡满载时可尝试限制游戏帧率或开启性能模式。

**捕获与隐私**　WGC 捕获指定窗口。DXGI 裁剪桌面，可能包含遮挡游戏的窗口，游戏失焦时暂停。跨显卡复制可能增加延迟。实验性 scRGB HDR 需要 WGC 和 Windows HDR，模型的 8 位中间格式可能导致色带。

## 开发与致谢

[贡献指南](../CONTRIBUTING.md) 介绍编译、测试和发布。提交 [问题反馈](https://github.com/kldhsh123/FluxScale/issues) 时请附显卡、系统版本、捕获方式和复现步骤。

FluxScale 由 [kldhsh123](https://github.com/kldhsh123) 开发，按 [GPL v3](../LICENSE) 发布。感谢 getflyhigh 的 [FlyHigh Engine](https://github.com/getflyhigh/flyhigh-engine) 提供插帧与帧调度能力。[引擎代码](../vendor/flyhigh/LICENSE) 使用 Apache 2.0。**随附的 FlyHighFG 权重单独采用 [CC BY-NC 4.0](../vendor/flyhigh/models/WEIGHTS_LICENSE.md)，商业使用需要另行授权。** 详见[上游声明](../vendor/flyhigh/NOTICE)。

感谢 [AMD FidelityFX FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR)、[NVIDIA Image Scaling](https://github.com/NVIDIAGameWorks/NVIDIAImageScaling) 和 [Microsoft DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler)。相关声明见[缩放算法许可](../LICENSE-Scaling.txt)及程序目录内的许可文件。

友情链接: [LINUX DO](https://linux.do/)  