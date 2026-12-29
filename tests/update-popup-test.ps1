<#
.SYNOPSIS
Local mock GitHub Release server for testing FluxScale's update popup, changelog,
download progress, SHA-256 verification, cache folder, installer launch, and post-install cleanup.

.EXAMPLE
.\tests\update-popup-test.ps1
.\tests\update-popup-test.ps1 -Slow
.\tests\update-popup-test.ps1 -BadHash
.\tests\update-popup-test.ps1 -NoInstaller
#>
param(
    [string]$Version = '9.9.9',
    [ValidateSet('x64','arm64')][string]$Arch = 'x64',
    [switch]$Slow,
    [switch]$BadHash,
    [switch]$NoInstaller,
    [string]$InstallerPath
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$appDir = Join-Path $root "artifacts\FluxScale-win-$Arch"
$appExe = Join-Path $appDir 'FluxScale.exe'
if (!(Test-Path -LiteralPath $appExe)) {
    throw "Missing $appExe. Run .\build.ps1 -UIOnly first."
}

$archSuffix = if ($Arch -eq 'arm64') { '-arm64' } else { '' }
$tag = "v$Version"
$assetName = "FluxScale-$Version$archSuffix-Setup.exe"
$sumsName = "FluxScale-$Version$archSuffix-SHA256SUMS.txt"

# Pick a real built Setup.exe if available, otherwise fall back to a harmless copy of notepad.exe so launching & closing it tests full post-exit cache deletion safely.
$tempPayload = $null
if (!$InstallerPath) {
    $candidate = Get-ChildItem (Join-Path $root 'artifacts') -Filter "FluxScale-*$archSuffix-Setup.exe" -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1 -ExpandProperty FullName
    if ($candidate) {
        $InstallerPath = $candidate
        Write-Host "Using real installer payload: $InstallerPath" -ForegroundColor Cyan
    } else {
        $tempPayload = Join-Path ([IO.Path]::GetTempPath()) "fluxscale-mock-setup-$([guid]::NewGuid().ToString('N')).exe"
        Copy-Item -LiteralPath (Join-Path $env:SystemRoot 'System32\calc.exe') -Destination $tempPayload -Force
        $InstallerPath = $tempPayload
        Write-Host "No built Setup.exe found in artifacts\; using harmless calc.exe mock installer (run .\packaging\release.ps1 first to test with the real FluxScale Setup.exe)." -ForegroundColor Yellow
    }
}

$payloadBytes = [IO.File]::ReadAllBytes($InstallerPath)
$realHash = (Get-FileHash -LiteralPath $InstallerPath -Algorithm SHA256).Hash.ToLowerInvariant()
$servedHash = if ($BadHash) { '0' * 64 } else { $realHash }

$notes = @"
## FluxScale $tag (Local Test Release)

### Highlights
- New in-app update popup displaying full GitHub Release notes with vertical scrolling and one-click download & install.
- Installer now downloads into the installation `cache` folder, verifies SHA-256 against the release checksum, launches cleanly via ShellExecute after exiting, and automatically removes cached files on next startup.
- Clean NSIS upgrades: detects an existing FluxScale installation, verifies binaries are not locked, clears the previous `app` folder to prevent stale DLLs/models, and preserves all profiles in `%LOCALAPPDATA%\FluxScale\Profiles`.
- Bilingual installer license terms covering FluxScale (GPL v3), FluxScale-Models & FlyHigh weights (CC BY-NC 4.0), FlyHigh Engine code (Apache 2.0), Frayxel (MIT), Practical-RIFE (MIT), AMD FSR 1, NVIDIA NIS, and DXC.

### Engine & Feature Updates
- Upgraded FlyHigh Engine to 0.26.0 (zero local patches) with faster DX12/Vulkan shaders, bitset static-HUD protection, lower VRAM footprint, and FH_Anchor support for FlyHighFG2s.
- Upgraded Frayxel to 0.8.1 with the new Balanced mode across DirectX 12, DirectX 11, and Vulkan, plus 5x/6x multipliers and native scRGB HDR support.
- Added Windows ARM64 build, packaging, and native GitHub Actions workflow support.
- Added close-to-tray, silent startup to tray, HUD region auto-capture screenshot, and automatic persistence for border crop and GPU priority level.
- Added configurable Auto-grab start / stop global hotkey (default F11) and fixed engine-hidden UI options reappearing after restart.

### 中文更新说明
- 新增应用内新版更新弹窗：支持完整滚动查看 GitHub Release 更新日志，并支持一键下载安装。
- 下载的安装包保存在安装目录的 `cache` 文件夹，经 SHA-256 校验通过后直接拉起安装程序并退出旧进程，新版启动后自动清理缓存文件与空 `cache` 目录。
- 改进 NSIS 升级逻辑：检测到旧版安装目录时先校验主程序与引擎未被占用，清空旧版 `app` 目录后再安装新版本，同时完整保留 `%LOCALAPPDATA%\FluxScale\Profiles` 中的全部配置。
- 更新安装程序双语条款，完整覆盖 FluxScale（GPL v3）、FluxScale-Models 与 FlyHigh 权重（CC BY-NC 4.0）、FlyHigh 引擎代码（Apache 2.0）、Frayxel（MIT）、Practical-RIFE（MIT）及缩放/着色器组件。
- 补充长文本段落以测试滚动条与排版表现：
  1. 滚动条应在内容超过 280 DIP 时自动出现，且不挤压底部进度条与操作按钮。
  2. 文本支持自动换行与鼠标划选复制，右侧留出安全边距避免与滚动条重叠。
  3. 点击「下载并安装」后进度条应平滑更新，校验完成后自动退出并拉起安装向导。
  4. 点击「忽略此版本」后重启将不再弹出同一版本；点击「稍后」则下次启动仍会提示。
"@

$assets = if ($NoInstaller) {
    @()
} else {
    @(
        @{
            name = $assetName
            size = $payloadBytes.Length
            digest = "sha256:$servedHash"
        },
        @{
            name = $sumsName
            size = ($servedHash.Length + 2 + $assetName.Length + 1)
        }
    )
}

$releaseJson = @{
    tag_name = $tag
    body = $notes
    assets = $assets
} | ConvertTo-Json -Depth 5

# Bind an ephemeral localhost port
$tcp = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$tcp.Start()
$port = $tcp.LocalEndpoint.Port
$tcp.Stop()

$prefix = "http://127.0.0.1:$port/"
$listener = [Net.HttpListener]::new()
$listener.Prefixes.Add($prefix)
$listener.Start()

Write-Host "Mock release server listening on $prefix ($tag, arch=$Arch, badHash=$BadHash, noInstaller=$NoInstaller)" -ForegroundColor Green

$proc = $null
try {
    $psi = [Diagnostics.ProcessStartInfo]::new($appExe, '--test-profiles')
    $psi.WorkingDirectory = $appDir
    $psi.UseShellExecute = $false
    $psi.Environment['FLUXSCALE_UPDATE_URL'] = $prefix.TrimEnd('/')
    $proc = [Diagnostics.Process]::Start($psi)
    Write-Host "Launched FluxScale.exe (PID $($proc.Id)) with --test-profiles. Close FluxScale or finish update to stop test." -ForegroundColor Cyan

    $pending = $listener.GetContextAsync()
    while ($true) {
        if ($pending.Wait(200)) {
            $ctx = $pending.Result
            $pending = $listener.GetContextAsync()
            $path = $ctx.Request.Url.AbsolutePath
            Write-Host "  [HTTP] $($ctx.Request.HttpMethod) $path" -ForegroundColor DarkGray
            try {
                if ($path -eq '/latest') {
                    $buf = [Text.Encoding]::UTF8.GetBytes($releaseJson)
                    $ctx.Response.ContentType = 'application/json; charset=utf-8'
                    $ctx.Response.ContentLength64 = $buf.Length
                    $ctx.Response.OutputStream.Write($buf, 0, $buf.Length)
                } elseif (!$NoInstaller -and $path -eq "/download/$tag/$sumsName") {
                    $buf = [Text.Encoding]::ASCII.GetBytes("$servedHash  $assetName`n")
                    $ctx.Response.ContentType = 'text/plain'
                    $ctx.Response.ContentLength64 = $buf.Length
                    $ctx.Response.OutputStream.Write($buf, 0, $buf.Length)
                } elseif (!$NoInstaller -and $path -eq "/download/$tag/$assetName") {
                    $ctx.Response.ContentType = 'application/octet-stream'
                    $ctx.Response.ContentLength64 = $payloadBytes.Length
                    $chunkSize = if ($Slow) { [Math]::Max(32768, [int]($payloadBytes.Length / 25)) } else { 262144 }
                    for ($off = 0; $off -lt $payloadBytes.Length; $off += $chunkSize) {
                        $len = [Math]::Min($chunkSize, $payloadBytes.Length - $off)
                        $ctx.Response.OutputStream.Write($payloadBytes, $off, $len)
                        $ctx.Response.OutputStream.Flush()
                        if ($Slow) { Start-Sleep -Milliseconds 90 }
                    }
                    Write-Host "  [HTTP] Finished streaming $assetName ($($payloadBytes.Length) bytes)" -ForegroundColor Green
                } else {
                    $ctx.Response.StatusCode = 404
                }
            } finally {
                $ctx.Response.Close()
            }
        }
        if ($proc.HasExited) { break }
    }

    $cacheDir = Join-Path $appDir 'cache'
    Write-Host "FluxScale.exe exited (code $($proc.ExitCode))." -ForegroundColor Cyan
    if (Test-Path -LiteralPath $cacheDir) {
        Write-Host "Cache folder present at: $cacheDir (will be deleted automatically next time FluxScale launches after installer finishes)." -ForegroundColor Yellow
    } else {
        Write-Host "Cache folder is clean (no leftover files)." -ForegroundColor Green
    }
} finally {
    try { $listener.Stop(); $listener.Close() } catch {}
    if ($tempPayload -and (Test-Path -LiteralPath $tempPayload)) {
        Remove-Item -LiteralPath $tempPayload -Force -ErrorAction SilentlyContinue
    }
}
