(function (window) {
  'use strict';

  var translations = {
    en: {
      meta: {
        title: 'FluxScale — Real-time GPU Frame Generation & Upscaling for Windows',
        description: 'Open-source real-time GPU frame generation and spatial upscaling for any windowed game, video, or application on Windows 10 and 11.',
        screenshot: 'assets/FluxScale-en-US.png',
        screenshotAlt: 'FluxScale interface showing game profiles, quick presets, frame generation, super resolution, and output settings'
      },
      nav: {
        engines: 'Engines',
        presets: 'Presets',
        download: 'Download',
        faq: 'FAQ',
        community: 'Community',
        getFluxScale: 'Download',
        themeToDark: 'Switch to dark mode',
        themeToLight: 'Switch to light mode'
      },
      hero: {
        platformPill: 'Windows 10 / 11 · x64 & ARM64',
        title: 'Real-time GPU frame generation for every Windows window.',
        lead: 'FluxScale brings four optical-flow and neural interpolation engines, spatial upscaling, and low-latency frame pacing to any windowed game, video, or desktop app—without injecting into game processes.',
        downloadCta: 'Download for Windows',
        githubCta: 'Source on GitHub',
        changelogCta: 'Release notes',
        windowMeta: 'WinUI 3 · Native Rust Engine',
        caption: 'Per-game profiles, quick presets, independent scaling, and real-time diagnostics in one lightweight native window.',
        spec: {
          apisLabel: 'Graphics APIs',
          captureLabel: 'Capture',
          multipliersLabel: 'Generation',
          licenseLabel: 'App License'
        }
      },
      engines: {
        eyebrow: 'INTERPOLATION ENGINES',
        title: 'Four specialized engines, one consistent pipeline.',
        desc: 'Choose the motion model that fits your workload—from adaptive optical-flow games to ultra-low-latency shooters and 24 FPS film playback.',
        flyhigh: {
          desc: 'Powered by FlyHighFG2, FG2s, and FG models with fixed 2×–4× and adaptive frame generation. Includes Pacer frame scheduling, Crosswind scroll correction, Vernier edge refinement, FH_Anchor HUD locking, and native linear FP16 HDR interpolation.',
          meta: 'Models: FG2 · FG2s · FG · Auto-select ladder · Sliced GPU pairs'
        },
        frayxel: {
          badge: 'Up to 6×',
          desc: 'Sub-millisecond optical-flow interpolation built for fast camera movement and low latency. Offers Standard, Balanced, Performance, and AI Motion Fusion modes with scRGB HDR support across DX12, DX11, and Vulkan.',
          meta: '2× – 6× & Adaptive · MIT SDK'
        },
        fsfg: {
          desc: 'Project-trained neural frame generation weights in three tiers—Lite, Base, and Pro (R3)—balancing detail preservation against GPU budget on both DirectX 12 and Vulkan.',
          meta: 'Lite · Base · Pro R3 · FluxScale-Models'
        },
        rife: {
          badge: 'Video & Streams',
          desc: 'Bundled RIFE v4.22-lite and v4.26 neural models tuned for films, anime, and live streams—with automatic duplicate-frame skipping and scene-cut protection so hard edits stay clean.',
          meta: 'v4.22-lite · v4.26 · Duplicate skip & scene-cut guard · MIT'
        }
      },
      caps: {
        scaling: {
          title: 'Spatial Upscaling',
          desc: 'Independent of frame generation: AMD FSR 1, NVIDIA NIS, Edge-Adaptive Sharpening, Lanczos, Bicubic, and Nearest-Neighbor for pixel art.'
        },
        hud: {
          title: 'HUD & Crop Controls',
          desc: 'Draw protected HUD regions over an auto-captured window screenshot, crop black bars permanently per profile, and keep crosshairs steady.'
        },
        workflow: {
          title: 'Desktop Workflow',
          desc: 'Per-game profiles, dual-GPU offload selection, optional real-time GPU priority, system tray minimization, silent startup, and configurable global hotkeys.'
        }
      },
      presets: {
        eyebrow: 'QUICK PRESETS',
        title: 'Sensible defaults for four common setups.',
        desc: 'Start with Balanced on your first run. Apply any preset, fine-tune advanced options if needed, and save them to a per-game profile.',
        col: {
          preset: 'Preset',
          engine: 'Engine & Mode',
          scaling: 'Scaling',
          when: 'Best for'
        },
        balanced: {
          name: 'Balanced',
          tag: 'Default',
          engine: 'FlyHigh FG2 · 2× · 480p motion · Perf ON',
          scaling: 'Edge-Adaptive Sharpening',
          when: 'First run and everyday gaming with steady frame pacing.'
        },
        competitive: {
          name: 'Competitive',
          tag: 'Low latency',
          engine: 'Frayxel Balanced · 2× · Queue 1 · VSync OFF',
          scaling: 'Linear',
          when: 'Fast camera turns where input responsiveness matters most.'
        },
        casual: {
          name: 'Casual',
          tag: 'Detail',
          engine: 'FlyHigh FG2 · Adaptive 120 FPS · Auto motion',
          scaling: 'AMD FSR 1',
          when: 'Slower-paced titles prioritizing sharpness and smooth output.'
        },
        video: {
          name: 'Video',
          tag: 'Media',
          engine: 'RIFE v4.22-lite · Adaptive 60 FPS · Cut guard',
          scaling: 'Lanczos',
          when: 'Movies, anime, and livestreams with clean scene cuts.'
        }
      },
      download: {
        eyebrow: 'DOWNLOAD',
        title: 'Get FluxScale for Windows.',
        desc: 'Self-contained binaries bundled with the Rust engine, WinUI 3 interface, shaders, and model weights. Always synced with the latest GitHub Release.',
        loadingMeta: 'Checking latest release...',
        fallbackDate: 'Latest GitHub Release',
        installerTag: 'Recommended',
        installerTitle: 'Installer (Setup.exe)',
        installerDesc: 'Per-user Windows installation with Start Menu entry, optional desktop shortcut, and clean uninstaller that preserves profiles unless selected.',
        downloadSetup: 'Download Setup.exe',
        portableTag: 'No install',
        portableTitle: 'Portable Archive (.zip)',
        portableDesc: 'Extract the entire folder and run FluxScale.exe directly. Keep the engine, models, and runtime DLLs together in the same directory.',
        downloadPortable: 'Download Portable.zip',
        openReleases: 'View on Releases',
        arm64Fallback: 'ARM64 release assets are published starting from the next release. Until attached to Latest Release, you can download native ARM64 test builds from GitHub Actions Artifacts or build locally with build.ps1 -Arch arm64.',
        openActions: 'Open GitHub Actions',
        shaLink: 'SHA-256 Checksums',
        allReleases: 'All Releases',
        buildSource: 'Build from source'
      },
      quickstart: {
        title: 'Three-step setup',
        step1: 'Launch your game or media player in windowed or borderless fullscreen mode.',
        step2: 'Select the target window in FluxScale, pick the Balanced preset and WGC capture, then click Start.',
        step3a: 'Save a game profile to auto-match next time, or bind a custom global shortcut such as',
        step3b: 'for auto-capture start / stop.'
      },
      reqs: {
        title: 'System requirements',
        os: 'Windows 10 version 2004 or later, or Windows 11 (x64 or ARM64).',
        gpu: 'DirectX 12 capable GPU with current drivers (Vulkan also supported; Frayxel DX11 runs via D3D11On12).',
        hdr: 'Native FP16 / scRGB HDR requires WGC capture and Windows HDR enabled.',
        runtime: 'No separate .NET or WinUI runtime installation required—all packages are self-contained.'
      },
      faq: {
        eyebrow: 'FREQUENTLY ASKED',
        title: 'Technical notes & common questions.',
        q1: 'Does FluxScale inject into game processes or trigger anti-cheat?',
        a1: 'No. FluxScale never hooks DirectX/Vulkan calls or injects DLLs into your game. It captures the game window externally through Windows Graphics Capture (WGC) or DXGI Desktop Duplication and presents interpolated frames in its own overlay window.',
        q2: 'Why must the game run in windowed or borderless mode?',
        a2: 'Exclusive fullscreen bypasses the Desktop Window Manager, preventing external window capture and overlay presentation. Borderless fullscreen or standard windowed mode gives WGC direct access while letting FluxScale scale cleanly to fill your display.',
        q3: 'How does frame generation affect latency and GPU load?',
        a3: 'Frame generation holds at least one source frame to compute motion between consecutive frames, so output smoothness rises while the game’s own input rate stays unchanged. If your GPU is already saturated at 99%, cap the game’s FPS or switch to a secondary GPU for offload.',
        q4: 'When should I choose WGC vs DXGI capture?',
        a4: 'WGC is recommended for almost all scenarios: it captures only the selected window, supports native HDR paths, and ignores overlapping windows. DXGI crops the desktop compositor output and pauses when the target loses focus, making it a fallback when an app blocks WGC.',
        q5: 'Can I use FluxScale or its bundled weights commercially?',
        a5: 'FluxScale’s own code is licensed under GPL v3, and Frayxel / RIFE weights are MIT. However, the bundled FlyHigh (FG / FG2 / FG2s) and FluxScale (FSFG) model weights are licensed separately under CC BY-NC 4.0 and require separate permission for commercial use.'
      },
      community: {
        eyebrow: 'COMMUNITY & OPEN SOURCE',
        title: 'Built in the open, credited transparently.',
        desc: 'Report GPU issues, share game profiles, or contribute code and translations with the community.',
        github: {
          title: 'Issues & Pull Requests',
          desc: 'Report bugs with your GPU model, Windows build, and capture mode, or track roadmap milestones.'
        },
        discord: {
          title: 'Discord Server',
          desc: 'Discuss presets, HDR tuning, dual-GPU setups, and test builds with international users.'
        },
        qq: {
          title: 'Chinese QQ Group',
          desc: 'Join group 330316577 for Chinese troubleshooting, preset sharing, and release feedback.'
        }
      },
      licenses: {
        title: 'Licenses & Upstream Credits',
        fluxscale: 'Application UI, capture pipeline, and host engine by kldhsh123.',
        flyhigh: 'Engine code under Apache 2.0; FlyHighFG, FG2, and FG2s model weights under CC BY-NC 4.0 (non-commercial).',
        fsfg: 'FluxScale (FSFG) Lite, Base, and Pro R3 neural model weights (non-commercial).',
        frayxel: 'D3D11, D3D12, and Vulkan frame generation SDKs plus AI motion fusion model by shiquc.',
        rife: 'RIFE v4.22-lite and v4.26 video interpolation weights by Megvii Research / hzwer.',
        scalingName: 'Scaling & Shaders',
        scaling: 'AMD FidelityFX FSR 1, NVIDIA Image Scaling (NIS), and Microsoft DirectX Shader Compiler (DXC).'
      },
      footer: {
        copy: 'Open-source under GPL v3 · Built by kldhsh123',
        releases: 'Releases',
        changelog: 'Changelog',
        contributing: 'Contributing'
      }
    },

    zh: {
      meta: {
        title: 'FluxScale — Windows 实时 GPU 插帧与空间超分工具',
        description: '开源的 Windows 10/11 实时 GPU 插帧与空间超分工具，为任意窗口化游戏、视频和应用带来低延迟高帧率体验。',
        screenshot: 'assets/FluxScale-zh-CN.png',
        screenshotAlt: 'FluxScale 主界面，展示游戏配置、快速预设、帧生成、超分辨率与输出设置'
      },
      nav: {
        engines: '插帧引擎',
        presets: '快速预设',
        download: '下载',
        faq: '常见问题',
        community: '社区与许可',
        getFluxScale: '下载',
        themeToDark: '切换为深色模式',
        themeToLight: '切换为浅色模式'
      },
      hero: {
        platformPill: 'Windows 10 / 11 · x64 与 ARM64',
        title: '为 Windows 任意窗口带来实时 GPU 插帧与超分。',
        lead: 'FluxScale 集成四大光流与神经网络插帧引擎、独立空间超分与低延迟帧调度，适用于任意窗口化游戏、视频和桌面应用，且完全不向游戏进程注入任何模块。',
        downloadCta: '下载 Windows 版',
        githubCta: 'GitHub 源码',
        changelogCta: '更新日志',
        windowMeta: 'WinUI 3 · 原生 Rust 引擎',
        caption: '集分游戏配置、一键快捷预设、独立超分放大与实时性能诊断于一体的轻量原生窗口。',
        spec: {
          apisLabel: '图形接口',
          captureLabel: '画面捕获',
          multipliersLabel: '插帧倍率',
          licenseLabel: '软件许可'
        }
      },
      engines: {
        eyebrow: 'INTERPOLATION ENGINES · 插帧引擎',
        title: '四大专精引擎，统一渲染管线。',
        desc: '按不同场景自由切换运动模型——涵盖通用自适应游戏插帧、超低延迟竞技射击与 24 FPS 影视流畅播放。',
        flyhigh: {
          desc: '内置 FlyHighFG2、FG2s 与 FG 模型，支持固定 2×–4× 与自适应帧率生成。完整集成 Pacer 帧调度、Crosswind 滚动修正、Vernier 边缘细化、FH_Anchor HUD 锚定以及原生线性 FP16 HDR 插帧。',
          meta: '模型：FG2 · FG2s · FG · 阶梯自动选模 · GPU 分片调度'
        },
        frayxel: {
          badge: '最高 6×',
          desc: '面向高速视角转动与低延迟场景打造的亚毫秒级光流插帧。提供标准版、平衡版、性能版与 AI 运动融合模式，支持 DX12、DX11 与 Vulkan 以及 scRGB HDR。',
          meta: '2× – 6× 与自适应 · MIT 许可 SDK'
        },
        fsfg: {
          desc: '项目自研训练的神经网络插帧权重，提供 Lite、Base 与 Pro（R3）三档规格，在 DirectX 12 与 Vulkan 下平衡画质细节与显卡开销。',
          meta: 'Lite · Base · Pro R3 · FluxScale-Models'
        },
        rife: {
          badge: '影视与直播',
          desc: '内置 RIFE v4.22-lite 与 v4.26 神经网络模型，专为电影、番剧和直播调优——自带重复帧跳过与切镜保护，硬切镜头干净不糊。',
          meta: 'v4.22-lite · v4.26 · 重复帧跳过与切镜保护 · MIT'
        }
      },
      caps: {
        scaling: {
          title: '独立空间超分',
          desc: '可与插帧独立开启：支持 AMD FSR 1、NVIDIA NIS、边缘自适应锐化、Lanczos、双三次（Bicubic）及面向像素风的临近采样。'
        },
        hud: {
          title: 'HUD 保护与裁剪',
          desc: '打开 HUD 编辑器自动截取目标窗口画面并框选静态保护区，支持按配置永久保存黑边裁剪，稳住准星与界面文字。'
        },
        workflow: {
          title: '桌面日常体验',
          desc: '分游戏独立配置、双显卡协同分工、可选实时 GPU 优先级、关闭最小化到托盘、静默开机自启与可自定义全局快捷键。'
        }
      },
      presets: {
        eyebrow: 'QUICK PRESETS · 快速预设',
        title: '四种典型场景，开箱即用。',
        desc: '首次使用推荐选择「平衡」预设。套用任意预设后均可按需微调高级参数，并保存到对应游戏配置中。',
        col: {
          preset: '预设',
          engine: '引擎与模式',
          scaling: '缩放算法',
          when: '适用场景'
        },
        balanced: {
          name: '平衡',
          tag: '默认推荐',
          engine: 'FlyHigh FG2 · 2× · 480p 运动估计 · 性能模式开',
          scaling: '边缘自适应锐化',
          when: '首次体验与日常绝大多数游戏，兼顾画质与稳帧调度。'
        },
        competitive: {
          name: '竞技游戏',
          tag: '低延迟',
          engine: 'Frayxel 平衡版 · 2× · 队列 1 · 垂直同步关',
          scaling: '线性缩放',
          when: '需要快速转动视角、优先保障跟手度与输入响应的竞技游戏。'
        },
        casual: {
          name: '休闲游戏',
          tag: '画质优先',
          engine: 'FlyHigh FG2 · 自适应 120 FPS · 自动运动分辨率',
          scaling: 'AMD FSR 1',
          when: '节奏偏慢、更注重画面锐度与高刷新率顺滑观感的单机作品。'
        },
        video: {
          name: '视频',
          tag: '影音媒体',
          engine: 'RIFE v4.22-lite · 自适应 60 FPS · 切镜保护',
          scaling: 'Lanczos',
          when: '电影、番剧与在线直播，自动跳过重复帧并保护镜头切换。'
        }
      },
      download: {
        eyebrow: 'DOWNLOAD · 下载获取',
        title: '下载 Windows 版 FluxScale。',
        desc: '独立打包包含 Rust 引擎、WinUI 3 界面、着色器与模型权重，实时同步 GitHub 最新正式版本。',
        loadingMeta: '正在获取最新版本信息…',
        fallbackDate: 'GitHub 最新正式版',
        installerTag: '推荐安装',
        installerTitle: '安装版（Setup.exe）',
        installerDesc: '当前用户目录安装，带开始菜单快捷方式、可选桌面图标与干净卸载程序，卸载时默认保留个人配置。',
        downloadSetup: '下载 Setup.exe',
        portableTag: '绿色免装',
        portableTitle: '便携压缩包（.zip）',
        portableDesc: '完整解压后直接运行 FluxScale.exe 即可使用，请保持同目录下的引擎、模型与运行库文件完整。',
        downloadPortable: '下载 Portable.zip',
        openReleases: '前往 Releases 查看',
        arm64Fallback: 'ARM64 正式安装包将在下个版本起随 Release 自动附带。在此之前，可先从 GitHub Actions Artifacts 下载原生 ARM64 测试包，或本地运行 build.ps1 -Arch arm64 编译。',
        openActions: '打开 GitHub Actions',
        shaLink: 'SHA-256 校验文件',
        allReleases: '历史版本',
        buildSource: '从源码编译'
      },
      quickstart: {
        title: '三步快速上手',
        step1: '将游戏或视频播放器切换为「窗口化」或「无边框全屏」模式。',
        step2: '在 FluxScale 中选择目标窗口，选用「平衡」预设与 WGC 捕获，点击「开始」。',
        step3a: '保存为游戏配置以便下次自动识别，也可绑定全局快捷键（如',
        step3b: '）一键自动抓取并开始 / 停止。'
      },
      reqs: {
        title: '系统要求',
        os: 'Windows 10 2004 及以上版本，或 Windows 11（x64 / ARM64）。',
        gpu: '支持 DirectX 12 的显卡与较新驱动（同时支持 Vulkan；Frayxel DX11 通过 D3D11On12 运行）。',
        hdr: '原生 FP16 / scRGB HDR 插帧需使用 WGC 捕获并开启 Windows HDR。',
        runtime: '全量独立打包，无需额外安装 .NET 或 Windows App Runtime。'
      },
      faq: {
        eyebrow: 'FREQUENTLY ASKED · 常见问题',
        title: '技术说明与常见疑问。',
        q1: 'FluxScale 会注入游戏进程或触发反作弊吗？',
        a1: '不会。FluxScale 不劫持 DirectX/Vulkan 接口，也不向游戏进程注入任何 DLL。软件仅通过系统标准 Windows Graphics Capture（WGC）或 DXGI 桌面复制捕获外部窗口画面，并在独立覆盖窗口中呈现插帧结果。',
        q2: '为什么游戏需要设为窗口化或无边框模式？',
        a2: '独占全屏会绕过桌面窗口管理器（DWM），导致外部程序无法捕获画面和覆盖呈现。使用无边框全屏或窗口化模式后，WGC 可直接获取画面，FluxScale 也能将其清晰放大至全屏显示。',
        q3: '插帧对输入延迟和显卡占用有什么影响？',
        a3: '插帧至少需要缓存一帧源画面来计算前后帧运动，因此显示更顺滑但游戏自身的输入采样率不变。如果显卡已被游戏吃满（99%），建议适当限制游戏帧率，或启用第二张显卡分担插帧计算。',
        q4: 'WGC 和 DXGI 两种捕获方式该怎么选？',
        a4: '绝大多数情况优先选 WGC：仅捕获目标窗口、不被前景遮挡污染，并支持原生 HDR 路径。DXGI 会截取桌面合成输出且失焦自动暂停，适合作为个别禁用 WGC 窗口的备选方案。',
        q5: 'FluxScale 和内置模型权重可以商用吗？',
        a5: 'FluxScale 本体源码采用 GPL v3，Frayxel 与 RIFE 权重采用 MIT 许可。但随附的 FlyHigh（FG / FG2 / FG2s）与 FluxScale（FSFG）模型权重单独采用 CC BY-NC 4.0（非商业性使用），商用需另行取得授权。'
      },
      community: {
        eyebrow: 'COMMUNITY & OPEN SOURCE · 社区与开源',
        title: '透明开源，清晰致谢。',
        desc: '欢迎反馈显卡兼容性问题、分享游戏预设，或直接参与代码与本地化贡献。',
        github: {
          title: '问题反馈与 PR',
          desc: '提交 Bug 时欢迎附上显卡型号、系统版本与捕获模式，也可在此查看后续迭代计划。'
        },
        discord: {
          title: 'Discord 社区',
          desc: '与全球用户交流预设调校、HDR 配置、双卡方案以及测试版体验。'
        },
        qq: {
          title: '中文 QQ 交流群',
          desc: '加入 QQ 群 330316577，获取中文使用解答、预设配置分享与新版本测试通知。'
        }
      },
      licenses: {
        title: '开源许可与上游致谢',
        fluxscale: '应用界面、捕获管线与宿主引擎，由 kldhsh123 开发维护。',
        flyhigh: '引擎代码采用 Apache 2.0；FlyHighFG、FG2 与 FG2s 权重采用 CC BY-NC 4.0（非商用）。',
        fsfg: 'FluxScale（FSFG）Lite、Base 与 Pro R3 神经网络模型权重（非商用）。',
        frayxel: 'D3D11、D3D12、Vulkan 插帧 SDK 及 AI 运动融合模型，由 shiquc 开发。',
        rife: 'RIFE v4.22-lite 与 v4.26 视频插帧权重，源自 Megvii Research / hzwer。',
        scalingName: '缩放算法与着色器',
        scaling: 'AMD FidelityFX FSR 1、NVIDIA Image Scaling（NIS）与 Microsoft DirectX Shader Compiler（DXC）。'
      },
      footer: {
        copy: '基于 GPL v3 协议开源 · kldhsh123 维护',
        releases: '发布版本',
        changelog: '更新日志',
        contributing: '贡献指南'
      }
    }
  };

  function getByPath(obj, path) {
    return path.split('.').reduce(function (acc, part) {
      return acc && acc[part] !== undefined ? acc[part] : undefined;
    }, obj);
  }

  window.FluxI18n = {
    translations: translations,
    get: function (lang, key) {
      var val = getByPath(translations[lang] || translations.en, key);
      if (val === undefined) val = getByPath(translations.en, key);
      return val === undefined ? '' : val;
    }
  };
})(window);
