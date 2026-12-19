# 参与 FluxScale 开发

[English](../CONTRIBUTING.md) · [中文项目介绍](README.zh-CN.md)

## 在 Windows 上构建

交互测试需要一台配备 DirectX 12 显卡的 x64 电脑，系统为 Windows 10（2004 或更高版本）或 Windows 11。请先安装以下工具。

- Git
- Visual Studio Build Tools，勾选「使用 C++ 的桌面开发」、MSVC x64 工具和 Windows 11 SDK 10.0.26100
- .NET 10 SDK
- 通过 rustup 安装的稳定版 Rust

打开 Developer PowerShell，克隆仓库并构建。后续命令都在仓库根目录运行。

```powershell
git clone https://github.com/kldhsh123/FluxScale.git
Set-Location FluxScale
rustup default stable-x86_64-pc-windows-msvc
.\build.ps1 -Test
.\FluxScale.cmd
```

首次构建需要访问 crates.io、NuGet 和微软在 GitHub 上发布的文件。构建脚本会校验指定版本的 DXC 压缩包和 DLL。[FlyHigh 源码快照](../vendor/flyhigh/README.md)、着色器、Frayxel SDK 和模型权重均随仓库提供，无需初始化子模块、安装 Git LFS 或单独下载模型。

自包含构建的输出目录是 `artifacts/FluxScale-win-x64`。界面会从自身所在目录启动引擎，重新构建前请先退出该目录中运行的程序。首次完整构建后，只改 Rust 代码可运行 `./build.ps1 -EngineOnly`，只改 WinUI 界面可运行 `./build.ps1 -UIOnly`。

## 代码与资源目录

- `engine/main.rs` 处理逐行传输的 JSON 命令和会话生命周期。捕获、渲染、帧调度、光标处理和性能监控分别位于 `engine/` 下的独立模块中。
- `ui/` 包含 WinUI 3 界面、用户配置和本地化资源。请同步更新 `ui/Languages/` 下中英文文件的键名和格式占位符，保留旧配置中的选项索引，并为新增设置提供默认值。
- `vendor/flyhigh/` 包含项目使用的两个 Rust 包及其资源。请记录上游改动，更新权重时同步修改 `packaging/models.ps1` 中的校验值，并保留[署名和非商业使用条款](../vendor/flyhigh/models/WEIGHTS_LICENSE.md)。
- `engine/render/frayxel/` 包含三个插帧后端的接入代码。`vendor/frayxel/` 存放 SDK、模型和[分发声明](../vendor/frayxel/NOTICE-Frayxel.txt)。构建时会把 AI 权重复制到 `models/frayxel/motion.json`。更新权重时请同步检查 `build.ps1` 和 `packaging/models.ps1` 中的校验值。
- 依赖变更时请一并提交两个锁文件 `Cargo.lock` 和 `ui/packages.lock.json`。不要提交本地工具、构建产物、个人配置或日志。

## 测试改动

```powershell
.\build.ps1 -Test
.\tests\smoke.ps1 -HD
.\tests\ui-smoke.ps1
```

第一条命令运行 Rust 测试并构建引擎和界面。后两条命令会在已解锁的 Windows 桌面上打开临时窗口。测试期间请保持窗口可见，避免切换焦点。界面测试使用独立配置。GitHub Actions 负责构建和 Rust 测试，桌面和 GPU 测试需要在本地运行。

按改动范围选择专项测试。

| 测试内容 | 命令或参数 |
| --- | --- |
| Pacer 调度 | `./tests/smoke.ps1 -Pacer -HD` |
| FSR 1 或 NIS | `./tests/smoke.ps1 -Filter 4` 或 `./tests/smoke.ps1 -Filter 5` |
| 窗口缩放 | `./tests/smoke.ps1 -Resize` |
| HDR 或 DXGI 捕获 | 在支持的设备上分别运行 `./tests/smoke.ps1 -Hdr` 和 `./tests/smoke.ps1 -Dxgi` |
| FlyHigh 模型 | 运行 `./tests/smoke.ps1 -HD -Model FlyHighFG2s -Internal 480`，再换用 `FlyHighFG2` 和 `FlyHighFG` 重测 |
| Frayxel | 运行 `./tests/flyhigh-advanced.ps1 -Frayxel` 测试 DX12，分别追加 `-FxDx11` 和 `-Backend vulkan` 测试其他后端 |

### 分阶段对比 WGC 捕获

两次测试请使用相同的桌面场景。

```powershell
.\tests\smoke.ps1 -PipelineTest -Adaptive -Model FlyHighFG2s -Internal 360 -PipelineDepth 1
.\tests\smoke.ps1 -PipelineTest -Adaptive -Model FlyHighFG2s -Internal 360 -PipelineDepth 2
```

脚本依次测试仅捕获与复制、显示原帧、关闭场景检测的插帧、开启场景检测的插帧。第一阶段不呈现画面，输出帧数为零是正常现象。请综合比较捕获帧率、输出帧率、显示等待时间和 GPU 负载，并在相近的 GPU 负载下重复测试，再判断队列深度的影响。

## 复现插帧对比图

在同一台配有 GPU 的电脑上安装 Python 3。完成完整构建后运行以下命令。

```powershell
python -m pip install Pillow
python readme/demo.py source
.\build.ps1 -Demo
python readme/demo.py compose "$env:WINDIR\Fonts\arialbd.ttf"
```

生成脚本会在 `target/demo` 中写入 49 张 RGBA 原始帧，包含循环末尾与首帧衔接的一帧。Rust 示例按 12 FPS 的时间戳上传原始帧，在 DX12 上调用 FlyHigh，分别在相邻帧间隔的 25%、50% 和 75% 处生成中间帧，共读回 144 张。

最后一条命令生成 `readme/comparison.gif`。左侧每张原始帧连续显示四次，右侧在两张原始帧之间插入三张生成帧。每组有 11 帧显示 20 毫秒、1 帧显示 30 毫秒，整段 4 秒平均为 48 FPS。若要匹配仓库示例的字体，请将 Arial 路径替换为 DejaVu Sans Bold 的字体文件路径。

## 提交改动

每个 PR 请聚焦一个问题，说明改动内容、原因和已运行的测试。界面变更请附截图。若涉及性能对比，请记录显卡、驱动版本、输入分辨率、源帧率、捕获方式、插帧设置和从捕获到提交的耗时。分享日志前请隐去私人窗口标题和文件路径。

## 打包与发布

请安装包含 Modern UI 2 文件的 NSIS 3。制作分发包时请使用全新检出的仓库副本。

使用 Python 3.9 或更高版本运行 `py packaging/version.py`，默认递增补丁版本号。也可传入 `minor`、`major` 或明确的版本号（如 `0.3.0`）。追加 `--dry-run` 可预览 Rust、WinUI 和商店清单的版本变化。请另行更新 [CHANGELOG.md](../CHANGELOG.md)。

```powershell
.\build.ps1 -Test
.\packaging\release.ps1
```

只需便携包时，可给发布脚本追加 `-PortableOnly` 跳过 NSIS。安装程序会将界面、引擎及其运行文件安装到用户指定的可写目录，默认为 `%LOCALAPPDATA%\Programs\FluxScale`。发布脚本会在编译安装程序前运行 `packaging/manifest.ps1` 生成卸载文件清单。便携压缩包内只有一个 FluxScale 顶层目录。生成的包未经签名。

使用与版本一致的标签（如 `v0.3.0`）在 GitHub 发布正式版或预发布版。[发布工作流](../.github/workflows/release.yml) 会在 Windows 上构建并上传安装程序、便携 ZIP 和 SHA-256 校验文件。仅推送标签不会触发发布。PR 和手动运行只生成 Actions 构建产物。发布任务需要仓库内容写入权限，目标 Release 也必须允许上传附件。

### 运行时验证

运行 `./tests/smoke.ps1 -SoakSeconds 1800`，在预热后采样当前进程的 GPU 显存占用。请比较前后两个采样时段并检查整体趋势，再判断是否存在泄漏。每次测试都应记录显卡、驱动、Windows 内部版本号、分辨率和所用配置。

发布前，请在 NVIDIA、AMD 和 Intel 设备上分别验证 WGC 捕获、窗口缩放和焦点恢复。选择可随时关闭的测试窗口，分别测试锁屏与解锁、睡眠、休眠，并确认以下行为。

- 不会误捕获其他窗口，暂停时会释放光标。
- 恢复后继续捕获原窗口，或显示可恢复的错误。
- 关闭源窗口后停止输出。
- 在真实游戏的同一场景中，分别开启和关闭保护功能，对比 HUD 边缘稳定性和快速转动视角时的画面。
