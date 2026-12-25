<p align="center"><img src="../ui/Assets/FluxScale.png" width="88" alt="FluxScale 标志"></p>
<h1 align="center">FluxScale</h1>
<p align="center">Windows 实时插帧与空间超分工具</p>

<p align="center">
  <a href="https://github.com/kldhsh123/FluxScale/releases"><img src="https://img.shields.io/github/v/release/kldhsh123/FluxScale?style=flat-square&labelColor=57606a&color=0d9488&label=release" alt="Release"></a>
  <a href="https://github.com/kldhsh123/FluxScale/releases"><img src="https://img.shields.io/github/downloads/kldhsh123/FluxScale/total?style=flat-square&labelColor=57606a&color=0d9488&label=downloads" alt="总下载量"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078d4?style=flat-square&labelColor=57606a" alt="平台：Windows 10/11 x64">
  <br>
  <a href="https://github.com/kldhsh123/FluxScale-Models"><img src="https://img.shields.io/badge/uses-FluxScale-1c1c1f?style=flat-square&labelColor=57606a" alt="Uses FluxScale"></a>
  <a href="https://github.com/shiquc/Frayxel-Frame-Generation"><img src="https://img.shields.io/badge/uses-Frayxel-1c1c1f?style=flat-square&labelColor=57606a" alt="Frayxel"></a>
  <a href="https://github.com/getflyhigh/flyhigh-engine"><img src="https://img.shields.io/badge/uses-FlyHigh-1c1c1f?style=flat-square&labelColor=57606a&logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxMDAgMTAwIj48ZyB0cmFuc2Zvcm09InRyYW5zbGF0ZSgtMi40MiAtNC41Nikgc2NhbGUoMS4wNjk4KSIgZmlsbD0iI0ZGRkZGRiI%2BPHBhdGggZD0iTTkxLjM2IDcuNTFMNi4wMCA4NC4wMEw0OC4wMSA2MS40OFoiLz48cGF0aCBmaWxsLW9wYWNpdHk9Ii40NSIgZD0iTTkyLjY0IDguNDlMNTEuOTkgNjQuNTJMNzAuMDAgOTQuMDBaIi8%2BPC9nPjwvc3ZnPg%3D%3D" alt="Uses FlyHigh"></a>
  <a href="https://github.com/hzwer/Practical-RIFE"><img src="https://img.shields.io/badge/uses-RIFE-1c1c1f?style=flat-square&labelColor=57606a" alt="Uses RIFE"></a>
  <img src="https://img.shields.io/badge/GPU-DX12%20%2F%20Vulkan-1c1c1f?style=flat-square&labelColor=57606a" alt="GPU：DX12 / Vulkan">
  <a href="../LICENSE"><img src="https://img.shields.io/badge/license-GPL%20v3-1c1c1f?style=flat-square&labelColor=57606a" alt="许可证：GPL v3"></a>
</p>

<p align="center"><a href="https://github.com/kldhsh123/FluxScale/releases">下载</a> · <a href="../README.md">English</a> · <a href="CONTRIBUTING.zh-CN.md">本地开发</a> · <a href="https://discord.gg/CKrvgCyK4y">Discord</a> · <a href="https://qm.qq.com/cgi-bin/qm/qr?k=7rvmrvR100Is9aAp0ZsjmfiG7e0Cv6ZB&amp;jump_from=webapi&amp;authKey=mEN/epjvPHcT+Sb61/XO0Mi5egs2xJBhZm9Wm5MmgEWrpNa0ZOY3fzUf+pvqfijD">QQ 群：330316577</a></p>

FluxScale 为 Windows 上任意窗口化游戏、视频和应用提供实时 GPU 插帧与空间超分——支持低延迟帧调度、独立超分放大与无感全屏覆盖。

<p align="center"><a href="FluxScale-zh-CN.png"><img src="FluxScale-zh-CN.png" width="680" alt="FluxScale 主界面，展示游戏配置、快速预设、帧生成、超分辨率和输出设置"></a></p>

<h2 align="center">插帧前后对比</h2>

<h3 align="center">12 FPS 对比 48 FPS</h3>

<p align="center"><a href="FluxScale-12vs48.gif"><img src="FluxScale-preview.gif" width="624" alt="左侧为 12 FPS 原片，右侧为 FluxScale 四倍插帧"></a></p>

<p align="center">这段视频选自 Rick Astley 的《Never Gonna Give You Up》。</p>

## 快速开始

需要 Windows 10 2004 或更高版本的 x64 系统和较新的显卡驱动。FluxScale 支持 DirectX 12（默认）和 Vulkan 渲染。Frayxel 的 DirectX 11 模式通过 D3D11On12 运行，仍需支持 DirectX 12 的显卡。

1. 在 [Releases](https://github.com/kldhsh123/FluxScale/releases) 下载 **Setup.exe** 安装到当前用户，或将 **Portable.zip** 完整解压后运行 **FluxScale.exe**。请保留同目录的引擎、模型和运行库。
2. 以窗口化或无边框模式启动游戏，刷新窗口列表并选择游戏。
3. 选择「平衡」和 WGC，点击「开始」。四种预设都会切换到「全屏覆盖」。如需单独查看画面，请在应用预设后选择「独立预览窗口」。
4. 添加游戏配置并保存，下次选择配置时会自动查找相应程序和窗口。全局快捷键默认关闭。

## 四种快速预设

第一次使用，建议在「全部设置」页选择「平衡」。试过其他预设后，点击左侧「保存配置」即可保留当前设置。

| 预设 | 适用场景 | 主要设置 |
| --- | --- | --- |
| 平衡 | 初次使用或日常游戏 | FG2，480p 运动估计，固定 2× 插帧，开启性能模式和边缘自适应锐化 |
| 竞技游戏 | 需要快速转动视角，优先考虑操作响应 | Frayxel 平衡版（Balanced），固定 2× 插帧，调度设为响应优先，最大帧延迟为 1，线性缩放。关闭垂直同步，画面可能撕裂。 |
| 休闲游戏 | 节奏较慢、更看重画面细节的游戏 | FG2，自动选择运动估计分辨率，自适应插帧以 120 FPS 为目标，使用 FSR 1 放大，关闭性能模式。 |
| 视频 | 观看电影或直播 | RIFE v4.22-lite，自适应插帧以 60 FPS 为目标（含重复帧跳过与切镜保护），使用 Lanczos 缩放。 |

## 高级插帧设置

先应用预设，再展开高级插帧设置，调整后保存到配置。重新应用预设会重置以下选项。

- **Crosswind 和 Vernier** 分别修正快速滚动错行和细小边缘抖动。两者都需要快速渲染和线性时间。显卡余量有限时建议逐项试用。
- **HUD 锚定** 需要快速渲染和静态 HUD 保护。如果准星跟着背景移动，可以试用「文字、准星与轮廓」。
- **自动选择 FG2 / FG2s** 需要先选 FG2。每次创建插帧流时按 GPU 预算选择模型和细化次数，包括智能分辨率切换时。分步预热可能增加启动时间。
- **Pacer 调度选项** 可按负载分片渲染、平滑不均匀的输入帧、在半刷新率附近优先低延迟、自动分配呈现间隔或校正游戏帧到达时间。桌面和视频建议关闭到达时间校正。
- **原生 HDR 插帧** 以线性 FP16 处理输入帧和生成帧。使用 WGC 和 DirectX 12，开启 Windows HDR、HDR 输出和快速渲染，关闭相机补偿。强修复会降至安全档。

调试窗口显示实际模型、插帧流显存估算、已分片的帧对数量和生效的运动修正。显存估算不包含捕获、显示和驱动分配。

## 性能与捕获

插帧会增加一定延迟。输出 FPS 统计提交到交换链的帧数，游戏自身的输入处理频率不变。显卡满载时可尝试限制游戏帧率或开启性能模式。

**捕获与隐私**　WGC 捕获指定窗口。DXGI 裁剪桌面，可能包含遮挡游戏的窗口，游戏失焦时暂停。跨显卡复制可能增加延迟。实验性 scRGB HDR 需要 WGC 和 Windows HDR，默认的 8 位插帧路径可能导致色带。

[更新日志](../CHANGELOG.md)

## 开发与致谢

[贡献指南](CONTRIBUTING.zh-CN.md) 介绍编译、测试和发布。提交 [问题反馈](https://github.com/kldhsh123/FluxScale/issues) 时请附显卡、系统版本、捕获方式和复现步骤，也欢迎加入 [Discord](https://discord.gg/CKrvgCyK4y) 或 [QQ 群（330316577）](https://qm.qq.com/cgi-bin/qm/qr?k=7rvmrvR100Is9aAp0ZsjmfiG7e0Cv6ZB&jump_from=webapi&authKey=mEN/epjvPHcT+Sb61/XO0Mi5egs2xJBhZm9Wm5MmgEWrpNa0ZOY3fzUf+pvqfijD) 交流。

FluxScale 由 [kldhsh123](https://github.com/kldhsh123) 开发，按 [GPL v3](../LICENSE) 发布。感谢 getflyhigh 的 [FlyHigh Engine](https://github.com/getflyhigh/flyhigh-engine) 提供插帧与帧调度能力。[引擎代码](../vendor/flyhigh/LICENSE) 使用 Apache 2.0。**随附的 FlyHighFG、FlyHighFG2 和 FlyHighFG2s 权重单独采用 [CC BY-NC 4.0](../vendor/flyhigh/models/WEIGHTS_LICENSE.md)，商业使用需要另行授权。** 详见[上游声明](../vendor/flyhigh/NOTICE)。

**FluxScale（FSFG）模型权重**托管于 [FluxScale-Models](https://github.com/kldhsh123/FluxScale-Models)，单独采用[知识共享署名-非商业性使用 4.0 国际许可协议（CC BY-NC 4.0）](https://creativecommons.org/licenses/by-nc/4.0/deed.zh-hans)发布。商业使用需要另行授权。

感谢 [shiquc](https://github.com/shiquc) 提供 [Frayxel Frame Generation](https://github.com/shiquc/Frayxel-Frame-Generation)。随附的 DirectX 11、DirectX 12、Vulkan SDK 和 AI 运动融合模型采用 [MIT 许可](../vendor/frayxel/LICENSE-Frayxel.txt)。对应源码和模型的获取方式见 [Frayxel 分发声明](../vendor/frayxel/NOTICE-Frayxel.txt)。

感谢 Megvii Research / [hzwer](https://github.com/hzwer) 提供 [Practical-RIFE](https://github.com/hzwer/Practical-RIFE)。随附的 RIFE v4.22-lite 与 v4.26 视频插帧权重采用 [MIT 许可](../models/rife-v4.22-lite/LICENSE-RIFE.txt)。

感谢 [AMD FidelityFX FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR)、[NVIDIA Image Scaling](https://github.com/NVIDIAGameWorks/NVIDIAImageScaling) 和 [Microsoft DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler)。相关声明见[缩放算法许可](../LICENSE-Scaling.txt)及程序目录内的许可文件。