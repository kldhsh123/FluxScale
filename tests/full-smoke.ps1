<#
.SYNOPSIS
End-to-end full-feature smoke test covering all frame generation engines, models,
backends, scaling filters, capture/crop/pause flows, and optional UI/admin suites.

.EXAMPLE
.\tests\full-smoke.ps1
.\tests\full-smoke.ps1 -SkipHdr -SkipUi
.\tests\full-smoke.ps1 -IncludeAdmin -IncludeDualGpu -StopOnError
#>
param(
    [string]$BuildFolder = 'FluxScale-win-x64',
    [switch]$SkipHdr,
    [switch]$SkipVulkan,
    [switch]$SkipUi,
    [switch]$IncludeAdmin,
    [switch]$IncludeDualGpu,
    [switch]$StopOnError
)

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)

$exe = Join-Path $PWD "artifacts\$BuildFolder\fluxscale-engine.exe"
if (!(Test-Path -LiteralPath $exe)) {
    throw "Missing build artifact: $exe (run .\build.ps1 first)"
}

Add-Type -AssemblyName System.Windows.Forms, System.Drawing

$form = [Windows.Forms.Form]::new()
$form.Text = "FluxScale Full Smoke Test $PID"
$form.ClientSize = [Drawing.Size]::new(1280, 720)
$form.StartPosition = 'CenterScreen'
$form.BackColor = [Drawing.Color]::FromArgb(16, 28, 72)

$box = [Windows.Forms.Panel]::new()
$box.Size = [Drawing.Size]::new(180, 120)
$box.Top = 260
$box.BackColor = [Drawing.Color]::Orange
$form.Controls.Add($box)

$bar = [Windows.Forms.Panel]::new()
$bar.Size = [Drawing.Size]::new(120, 48)
$bar.Top = 100
$bar.BackColor = [Drawing.Color]::Cyan
$form.Controls.Add($bar)

$form.Show()

$script:results = New-Object System.Collections.Generic.List[object]
$script:suiteTimer = [Diagnostics.Stopwatch]::StartNew()

function Pump-Pattern([double]$seconds) {
    $box.Left = [int](520 + 460 * [Math]::Sin($seconds * 1.9))
    $bar.Left = [int](540 + 460 * [Math]::Cos($seconds * 2.7))
    [Windows.Forms.Application]::DoEvents()
}

function Start-EngineProcess {
    $p = [Diagnostics.Process]::new()
    $p.StartInfo.FileName = $exe
    $p.StartInfo.UseShellExecute = $false
    $p.StartInfo.RedirectStandardInput = $true
    $p.StartInfo.RedirectStandardOutput = $true
    $p.StartInfo.RedirectStandardError = $true
    $p.StartInfo.StandardOutputEncoding = [Text.Encoding]::UTF8
    $p.StartInfo.StandardErrorEncoding = [Text.Encoding]::UTF8
    $p.StartInfo.CreateNoWindow = $true
    $null = $p.Start()
    $ready = $p.StandardOutput.ReadLineAsync()
    if (!$ready.Wait(15000) -or !$ready.Result) {
        throw 'Engine failed to emit ready event'
    }
    return $p
}

function Send-Engine([Diagnostics.Process]$proc, [hashtable]$job, [int]$timeoutMs = 15000) {
    $proc.StandardInput.WriteLine(($job | ConvertTo-Json -Compress -Depth 6))
    $line = $proc.StandardOutput.ReadLineAsync()
    if (!$line.Wait($timeoutMs) -or !$line.Result) {
        throw 'Engine disconnected or timed out'
    }
    $reply = $line.Result | ConvertFrom-Json
    if (!$reply.ok) {
        throw $reply.error.message
    }
    return $reply.result
}

function Stop-EngineProcess([Diagnostics.Process]$proc) {
    if ($null -eq $proc) { return }
    try {
        if (!$proc.HasExited) {
            try { $null = Send-Engine $proc @{ command = 'shutdown' } 5000 } catch {}
            if (!$proc.WaitForExit(3000)) { $proc.Kill() }
        }
    } catch {} finally {
        $proc.Dispose()
    }
}

function Add-Result([string]$name, [string]$status, [double]$sec, [string]$detail) {
    $script:results.Add([PSCustomObject]@{
        Case    = $name
        Status  = $status
        Seconds = [math]::Round($sec, 1)
        Detail  = $detail
    })
    $color = switch ($status) {
        'PASS' { 'Green' }
        'SKIP' { 'Yellow' }
        default { 'Red' }
    }
    Write-Host ("[{0}] {1} ({2:N1}s) - {3}" -f $status, $name, $sec, $detail) -ForegroundColor $color
}

function Invoke-Case([string]$name, [scriptblock]$body, [string]$skipReason = '') {
    if ($skipReason) {
        Add-Result $name 'SKIP' 0 $skipReason
        return
    }
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try {
        $detail = & $body
        $sw.Stop()
        Add-Result $name 'PASS' $sw.Elapsed.TotalSeconds ([string]$detail)
    } catch {
        $sw.Stop()
        $loc = if ($_.InvocationInfo.ScriptName) {
            " ($(Split-Path -Leaf $_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber))"
        } else { '' }
        $msg = "$($_.Exception.Message)$loc"
        Add-Result $name 'FAIL' $sw.Elapsed.TotalSeconds $msg
        if ($StopOnError) { throw }
    }
}

function Test-EngineStream(
    [string]$label,
    [hashtable]$opts,
    [scriptblock]$verify = $null,
    [int]$minSamples = 2,
    [int]$timeoutSec = 70,
    [bool]$requireGenerated = $true
) {
    $proc = Start-EngineProcess
    $stderr = $proc.StandardError.ReadToEndAsync()
    $samples = @()
    $lastStatus = $null
    try {
        $form.Activate()
        $job = @{
            command      = 'start'
            backend      = 'dx12'
            hwnd         = "$($form.Handle)"
            pid          = $PID
            model        = 'flyhighfg2'
            fg           = $true
            internal     = 360
            fast         = $true
            static_hud   = $true
            gpu_fallback = $false
            target       = 120
            scene        = $false
            nosync       = $true
            show         = $true
        }
        foreach ($k in $opts.Keys) { $job[$k] = $opts[$k] }
        $null = Send-Engine $proc $job 20000
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $lastFrame = -1
        while ($clock.Elapsed.TotalSeconds -lt $timeoutSec) {
            Pump-Pattern $clock.Elapsed.TotalSeconds
            Start-Sleep -Milliseconds 30
            $s = Send-Engine $proc @{ command = 'status' }
            $lastStatus = $s
            if ($s.state -eq 'error') { throw $s.message }
            if ($s.state -ne 'running' -or $s.frames -eq $lastFrame) { continue }
            if ($lastFrame -ge 0) { $samples += $s }
            $lastFrame = $s.frames
            if ($samples.Count -ge $minSamples) {
                if (!$requireGenerated -or $s.generated -gt 0 -or $samples.Count -ge 14) { break }
            }
        }
        if ($samples.Count -lt $minSamples -or $null -eq $lastStatus -or $lastStatus.output_fps -le 0) {
            throw "$label failed to produce running output"
        }
        if ($requireGenerated -and $lastStatus.generated -le 0) {
            throw "$label generated 0 frames"
        }
        if ($null -ne $verify) {
            & $verify $lastStatus $samples
        }
        $g = $lastStatus.generation
        $modelText = if ($null -ne $g -and $g.model) { $g.model } else { 'passthrough' }
        $pairText = if ($null -ne $lastStatus.gpu_pair_ms) { " pair=$([math]::Round($lastStatus.gpu_pair_ms,2))ms" } else { '' }
        $midText = if ($null -ne $lastStatus.gpu_mid_ms) { " mid=$([math]::Round($lastStatus.gpu_mid_ms,2))ms" } else { '' }
        return "$modelText [$($lastStatus.backend)] $($lastStatus.width)x$($lastStatus.height) $($lastStatus.fps)->$($lastStatus.output_fps) FPS gen=$($lastStatus.generated)$pairText$midText"
    } catch {
        $errText = $_.Exception.Message
        if ($stderr.Wait(1500) -and $stderr.Result) {
            $tail = ($stderr.Result -split "`r?`n" | Where-Object { $_ } | Select-Object -Last 6) -join ' | '
            if ($tail) { $errText = "$errText :: $tail" }
        }
        throw $errText
    } finally {
        Stop-EngineProcess $proc
    }
}

Write-Host "=== FluxScale Full Smoke Suite ($BuildFolder) ===" -ForegroundColor Cyan

try {
    # ------------------------------------------------------------------
    # 0. Engine IPC discovery & snapshot sanity check
    # ------------------------------------------------------------------
    Invoke-Case 'IPC: hello / adapters / list_windows / snapshot' {
        $proc = Start-EngineProcess
        try {
            $hello = Send-Engine $proc @{ command = 'hello' }
            if ($hello.protocol -ne 1) { throw 'Unexpected protocol version' }
            $wins = Send-Engine $proc @{ command = 'list_windows' }
            if (!$wins.windows -or $wins.windows.Count -eq 0) { throw 'No windows returned' }
            $gpus = Send-Engine $proc @{ command = 'adapters' }
            if (!$gpus.adapters -or $gpus.adapters.Count -eq 0) { throw 'No adapters returned' }
            Pump-Pattern 0.2
            $shot = Send-Engine $proc @{ command = 'snapshot'; hwnd = "$($form.Handle)"; pid = $PID; dxgi = $false }
            if (!(Test-Path -LiteralPath $shot.path) -or (Get-Item -LiteralPath $shot.path).Length -le 0) {
                throw 'Snapshot BMP missing or empty'
            }
            Remove-Item -LiteralPath $shot.path -Force -ErrorAction SilentlyContinue
            "protocol=$($hello.protocol) windows=$($wins.windows.Count) adapters=$($gpus.adapters.Count) snapshot=$($shot.width)x$($shot.height)"
        } finally {
            Stop-EngineProcess $proc
        }
    }

    # ------------------------------------------------------------------
    # 1. FlyHigh Engine (All 3 models, modes, backends, advanced)
    # ------------------------------------------------------------------
    Invoke-Case 'FlyHigh: FlyHighFG (DX12 2x)' {
        Test-EngineStream 'FlyHighFG' @{ model = 'flyhighfg'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG') { throw "Expected FlyHighFG, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2 (DX12 2x)' {
        Test-EngineStream 'FlyHighFG2 2x' @{ model = 'flyhighfg2'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG2') { throw "Expected FlyHighFG2, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2 (DX12 3x)' {
        Test-EngineStream 'FlyHighFG2 3x' @{ model = 'flyhighfg2'; factor = 3 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG2') { throw "Expected FlyHighFG2, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2 (DX12 4x)' {
        Test-EngineStream 'FlyHighFG2 4x' @{ model = 'flyhighfg2'; factor = 4 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG2') { throw "Expected FlyHighFG2, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2 (DX12 Adaptive 120)' {
        Test-EngineStream 'FlyHighFG2 Adaptive' @{ model = 'flyhighfg2'; adaptive = $true; target = 120 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG2') { throw "Expected FlyHighFG2, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2s (DX12 2x)' {
        Test-EngineStream 'FlyHighFG2s' @{ model = 'flyhighfg2s'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'FlyHighFG2s') { throw "Expected FlyHighFG2s, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FlyHigh: FlyHighFG2 (Vulkan 2x)' {
        Test-EngineStream 'FlyHighFG2 Vulkan' @{ backend = 'vulkan'; model = 'flyhighfg2'; factor = 2 } {
            param($s)
            if ($s.backend -ne 'Vulkan' -or $s.generation.model -ne 'FlyHighFG2') { throw 'Vulkan FlyHighFG2 mismatch' }
        }
    } $(if ($SkipVulkan) { '-SkipVulkan' } else { '' })

    Invoke-Case 'FlyHigh: Crosswind + Vernier + FH_Anchor + Warmup' {
        Test-EngineStream 'FlyHigh corrections' @{ model = 'flyhighfg2'; internal = 480; warmup = $true; crosswind = $true; vernier = $true; anchor = 'hold' } {
            param($s)
            if (!$s.generation.crosswind -or !$s.generation.vernier -or $s.generation.anchor -ne 'hold') {
                throw 'Corrections or FH_Anchor inactive'
            }
        }
    }

    Invoke-Case 'FlyHigh: Model Ladder (FG2 / FG2s)' {
        Test-EngineStream 'FlyHigh ladder' @{ model = 'flyhighfg2'; ladder = $true; passes = 3; scene = $true } {
            param($s)
            if ($s.generation.model -notin 'FlyHighFG2', 'FlyHighFG2s') {
                throw "Unexpected ladder model: $($s.generation.model)"
            }
        }
    }

    Invoke-Case 'FlyHigh: Pacer + Sliced Pairs' {
        Test-EngineStream 'FlyHigh Pacer' @{ model = 'flyhighfg2'; pacer = $true; slice_pair = $true; auto_spread = $true; half_fast = $true; even_source = $true; arrival = $true } {
            param($s)
            if (!$s.pacer) { throw 'Pacer telemetry missing' }
        }
    }

    Invoke-Case 'FlyHigh: Camera Warp + Middle Warp' {
        Test-EngineStream 'FlyHigh Warp' @{ model = 'flyhighfg2'; warp = $true; middles = $true } {
            param($s)
            if ($null -eq $s.warped) { throw 'Warp telemetry missing' }
        }
    }

    Invoke-Case 'FlyHigh: Native HDR FP16 (DX12)' {
        Test-EngineStream 'FlyHigh Native HDR' @{ model = 'flyhighfg2'; hdr = $true; native_hdr = $true; filter = 4; scene = $true } {
            param($s)
            if (!$s.hdr -or !$s.generation.native_hdr) { throw 'Native HDR inactive' }
        }
    } $(if ($SkipHdr) { '-SkipHdr' } else { '' })

    # ------------------------------------------------------------------
    # 2. FluxScale Self-Developed Engine (All 3 FSFG R3 models)
    # ------------------------------------------------------------------
    Invoke-Case 'FluxScale: Lite R3 (DX12 2x)' {
        Test-EngineStream 'FluxScale Lite R3' @{ fg_engine = 'fluxscale'; model = 'fsfg-lite'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'fsfg-lite') { throw "Expected fsfg-lite, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FluxScale: Base R3 (DX12 2x)' {
        Test-EngineStream 'FluxScale Base R3' @{ fg_engine = 'fluxscale'; model = 'fsfg-base'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'fsfg-base') { throw "Expected fsfg-base, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FluxScale: Pro R3 (DX12 2x)' {
        Test-EngineStream 'FluxScale Pro R3' @{ fg_engine = 'fluxscale'; model = 'fsfg-pro'; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'fsfg-pro') { throw "Expected fsfg-pro, got $($s.generation.model)" }
        }
    }

    Invoke-Case 'FluxScale: Base R3 (Vulkan 2x)' {
        Test-EngineStream 'FluxScale Base R3 Vulkan' @{ backend = 'vulkan'; fg_engine = 'fluxscale'; model = 'fsfg-base'; factor = 2 } {
            param($s)
            if ($s.backend -ne 'Vulkan' -or $s.generation.model -ne 'fsfg-base') { throw "Vulkan FSFG mismatch ($($s.backend), $($s.generation.model))" }
        }
    } $(if ($SkipVulkan) { '-SkipVulkan' } else { '' })

    # ------------------------------------------------------------------
    # 3. Frayxel Engine (Standard / Performance / AI across DX12 / DX11 / Vulkan)
    # ------------------------------------------------------------------
    foreach ($factor in 2, 3, 4, 5, 6) {
        $f = $factor
        Invoke-Case "Frayxel: Standard DX12 ${f}x" {
            Test-EngineStream "Frayxel Standard DX12 ${f}x" @{ fg_engine = 'frayxel'; factor = $f } {
                param($s)
                if ($s.generation.engine -ne 'frayxel' -or $s.generation.api -ne 'dx12' -or $s.generation.factor -ne $f) {
                    throw 'Frayxel Standard DX12 mismatch'
                }
            }
        }
    }

    Invoke-Case 'Frayxel: Standard DX12 Wide + Adaptive 100 FPS' {
        Test-EngineStream 'Frayxel Standard DX12 Adaptive' @{ fg_engine = 'frayxel'; fx_wide = $true; adaptive = $true; target = 100; factor = 6 } {
            param($s)
            if ($s.generation.engine -ne 'frayxel' -or !$s.generation.wide -or !$s.generation.adaptive) {
                throw 'Frayxel Wide/Adaptive mismatch'
            }
        }
    }

    Invoke-Case 'Frayxel: Balanced DX12 2x & Adaptive 100 FPS' {
        $r1 = Test-EngineStream 'Frayxel Balanced DX12 2x' @{ fg_engine = 'frayxel'; fx_balanced = $true; factor = 2 } {
            param($s)
            if ($s.generation.model -notin 'Frayxel Balanced', 'Frayxel Standard') { throw "Wrong Frayxel Balanced model: $($s.generation.model)" }
        }
        $r2 = Test-EngineStream 'Frayxel Balanced DX12 Adaptive' @{ fg_engine = 'frayxel'; fx_balanced = $true; adaptive = $true; target = 100; factor = 6 } {
            param($s)
            if ($s.generation.model -notin 'Frayxel Balanced', 'Frayxel Standard' -or !$s.generation.adaptive) { throw 'Frayxel Balanced Adaptive mismatch' }
        }
        "$r1 | $r2"
    }

    Invoke-Case 'Frayxel: Performance DX12 2x & Adaptive 120 FPS' {
        $r1 = Test-EngineStream 'Frayxel Perf DX12 2x' @{ fg_engine = 'frayxel'; fx_performance = $true; factor = 2 } {
            param($s)
            if ($s.generation.model -ne 'Frayxel Performance') { throw 'Wrong Frayxel model' }
        }
        $r2 = Test-EngineStream 'Frayxel Perf DX12 Adaptive' @{ fg_engine = 'frayxel'; fx_performance = $true; adaptive = $true; target = 120; factor = 6 } {
            param($s)
            if ($s.generation.model -ne 'Frayxel Performance' -or !$s.generation.adaptive) { throw 'Frayxel Performance Adaptive mismatch' }
        }
        "$r1 | $r2"
    }

    Invoke-Case 'Frayxel: Standard DX11 2x + 6x + Pixel + Adaptive' {
        $r1 = Test-EngineStream 'Frayxel Std DX11 Pixel' @{ fg_engine = 'frayxel'; fx_dx11 = $true; fx_pixel = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or !$s.generation.pixel) { throw 'Frayxel DX11 Pixel mismatch' }
        }
        $r2 = Test-EngineStream 'Frayxel Std DX11 6x' @{ fg_engine = 'frayxel'; fx_dx11 = $true; factor = 6 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or $s.generation.factor -ne 6) { throw 'Frayxel DX11 6x mismatch' }
        }
        $r3 = Test-EngineStream 'Frayxel Std DX11 Adaptive' @{ fg_engine = 'frayxel'; fx_dx11 = $true; adaptive = $true; target = 100; factor = 6 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or !$s.generation.adaptive) { throw 'Frayxel DX11 Adaptive mismatch' }
        }
        "$r1 | $r2 | $r3"
    }

    Invoke-Case 'Frayxel: Balanced & Performance DX11 2x' {
        $r1 = Test-EngineStream 'Frayxel Balanced DX11' @{ fg_engine = 'frayxel'; fx_dx11 = $true; fx_balanced = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or $s.generation.model -notin 'Frayxel Balanced', 'Frayxel Standard') { throw 'Frayxel Balanced DX11 mismatch' }
        }
        $r2 = Test-EngineStream 'Frayxel Perf DX11' @{ fg_engine = 'frayxel'; fx_dx11 = $true; fx_performance = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or $s.generation.model -ne 'Frayxel Performance') { throw 'Frayxel Perf DX11 mismatch' }
        }
        "$r1 | $r2"
    }

    Invoke-Case 'Frayxel: AI Motion Fusion (DX11 2x)' {
        Test-EngineStream 'Frayxel AI' @{ fg_engine = 'frayxel'; fx_dx11 = $true; fx_ai = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'dx11' -or $s.generation.model -ne 'Frayxel AI') { throw 'Frayxel AI mismatch' }
        }
    }

    Invoke-Case 'Frayxel: Standard, Balanced & Performance Vulkan (2x / 6x / Adaptive)' {
        $r1 = Test-EngineStream 'Frayxel Std VK 6x' @{ backend = 'vulkan'; fg_engine = 'frayxel'; factor = 6 } {
            param($s)
            if ($s.generation.api -ne 'vulkan' -or $s.generation.factor -ne 6) { throw 'Frayxel Vulkan 6x mismatch' }
        }
        $r2 = Test-EngineStream 'Frayxel Std VK Adaptive' @{ backend = 'vulkan'; fg_engine = 'frayxel'; adaptive = $true; target = 100; factor = 6 } {
            param($s)
            if ($s.generation.api -ne 'vulkan' -or !$s.generation.adaptive) { throw 'Frayxel Vulkan Adaptive mismatch' }
        }
        $r3 = Test-EngineStream 'Frayxel Balanced VK 2x' @{ backend = 'vulkan'; fg_engine = 'frayxel'; fx_balanced = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'vulkan' -or $s.generation.model -notin 'Frayxel Balanced', 'Frayxel Standard') { throw 'Frayxel Balanced Vulkan mismatch' }
        }
        $r4 = Test-EngineStream 'Frayxel Perf VK 2x' @{ backend = 'vulkan'; fg_engine = 'frayxel'; fx_performance = $true; factor = 2 } {
            param($s)
            if ($s.generation.api -ne 'vulkan' -or $s.generation.model -ne 'Frayxel Performance') { throw 'Frayxel Perf Vulkan mismatch' }
        }
        "$r1 | $r2 | $r3 | $r4"
    } $(if ($SkipVulkan) { '-SkipVulkan' } else { '' })

    Invoke-Case 'Frayxel: HDR scRGB (DX12 2x + Adaptive, DX11 2x)' {
        $r1 = Test-EngineStream 'Frayxel HDR DX12' @{ fg_engine = 'frayxel'; hdr = $true; factor = 2 } {
            param($s)
            if (!$s.hdr -or !$s.generation.native_hdr) { throw 'Frayxel DX12 HDR inactive' }
        }
        $r2 = Test-EngineStream 'Frayxel HDR DX12 Adaptive' @{ fg_engine = 'frayxel'; hdr = $true; adaptive = $true; target = 120; factor = 6 } {
            param($s)
            if (!$s.hdr -or !$s.generation.native_hdr -or !$s.generation.adaptive) { throw 'Frayxel DX12 HDR Adaptive inactive' }
        }
        $r3 = Test-EngineStream 'Frayxel HDR DX11' @{ fg_engine = 'frayxel'; fx_dx11 = $true; hdr = $true; factor = 2 } {
            param($s)
            if (!$s.hdr -or !$s.generation.native_hdr -or $s.generation.api -ne 'dx11') { throw 'Frayxel DX11 HDR inactive' }
        }
        "$r1 | $r2 | $r3"
    } $(if ($SkipHdr) { '-SkipHdr' } else { '' })

    # ------------------------------------------------------------------
    # 4. Practical-RIFE Video Engine (Both models, DX12 & Vulkan)
    # ------------------------------------------------------------------
    Invoke-Case 'RIFE: v4.22-lite (DX12 Adaptive 60 FPS)' {
        Test-EngineStream 'RIFE v4.22-lite' @{ fg_engine = 'rife'; model = 'rife-v4.22-lite'; adaptive = $true; target = 60; scene = $true; filter = 3 } {
            param($s)
            if ($s.generation.engine -ne 'rife' -or $s.generation.model -ne 'RIFE v4.22-lite') {
                throw "Expected RIFE v4.22-lite, got $($s.generation.model)"
            }
        }
    }

    Invoke-Case 'RIFE: v4.26 (DX12 Fixed 2x)' {
        Test-EngineStream 'RIFE v4.26' @{ fg_engine = 'rife'; model = 'rife-v4.26'; factor = 2; scene = $true } {
            param($s)
            if ($s.generation.engine -ne 'rife' -or $s.generation.model -ne 'RIFE v4.26') {
                throw "Expected RIFE v4.26, got $($s.generation.model)"
            }
        }
    }

    Invoke-Case 'RIFE: v4.22-lite (Vulkan Fixed 2x)' {
        Test-EngineStream 'RIFE v4.22-lite Vulkan' @{ backend = 'vulkan'; fg_engine = 'rife'; model = 'rife-v4.22-lite'; factor = 2; scene = $true } {
            param($s)
            if ($s.backend -ne 'Vulkan' -or $s.generation.engine -ne 'rife') { throw 'Vulkan RIFE mismatch' }
        }
    } $(if ($SkipVulkan) { '-SkipVulkan' } else { '' })

    # ------------------------------------------------------------------
    # 5. Upscaling Filters, Crop + OSD, DXGI Capture, Pause/Resume
    # ------------------------------------------------------------------
    $filterCases = @(
        @{ Name = 'Edge-Adaptive Sharpening'; Opts = @{ fg = $false; filter = 0; sharp = $true; strength = 0.85 } },
        @{ Name = 'Nearest';                  Opts = @{ fg = $false; filter = 2; nearest = $true } },
        @{ Name = 'Lanczos';                  Opts = @{ fg = $false; filter = 3 } },
        @{ Name = 'AMD FSR 1';                Opts = @{ fg = $false; filter = 4; strength = 0.6 } },
        @{ Name = 'NVIDIA NIS';               Opts = @{ fg = $false; filter = 5; strength = 0.6 } },
        @{ Name = 'Bicubic';                  Opts = @{ fg = $false; filter = 6 } }
    )
    Invoke-Case 'Upscaling Filters: Sharp / Nearest / Lanczos / FSR / NIS / Bicubic' {
        $summary = @()
        foreach ($fc in $filterCases) {
            $res = Test-EngineStream $fc.Name $fc.Opts {
                param($s)
                if ($s.filter -ne $fc.Opts.filter) { throw "$($fc.Name) filter mismatch ($($s.filter))" }
            } 1 30 $false
            $summary += $fc.Name
        }
        "All $($summary.Count) filters OK: $($summary -join ', ')"
    }

    Invoke-Case 'Crop Region + OSD Overlay' {
        Test-EngineStream 'Crop + OSD' @{ model = 'flyhighfg2'; crop = @(1000, 1000, 9000, 9000); osd = 2; osd_rows = @(0, 1, 2, 3) } {
            param($s)
            if ($s.width -ge 1280 -or $s.height -ge 720) {
                throw "Crop not applied ($($s.width)x$($s.height))"
            }
        }
    }

    Invoke-Case 'DXGI Desktop Capture (FlyHighFG2 2x)' {
        $form.TopMost = $true
        try {
            Test-EngineStream 'DXGI Capture' @{ dxgi = $true; model = 'flyhighfg2'; factor = 2 } {
                param($s)
                if ($s.capture_api -ne 'DXGI') { throw "Expected DXGI capture, got $($s.capture_api)" }
            }
        } finally {
            $form.TopMost = $false
        }
    }

    Invoke-Case 'Pause & Resume Flow' {
        $proc = Start-EngineProcess
        try {
            $form.Activate()
            $null = Send-Engine $proc @{
                command = 'start'; backend = 'dx12'; hwnd = "$($form.Handle)"; pid = $PID
                model = 'flyhighfg2'; fg = $true; internal = 360; fast = $true; nosync = $true; gpu_fallback = $false
            } 20000
            $clock = [Diagnostics.Stopwatch]::StartNew()
            $s = $null
            while ($clock.Elapsed.TotalSeconds -lt 30) {
                Pump-Pattern $clock.Elapsed.TotalSeconds
                Start-Sleep -Milliseconds 30
                $s = Send-Engine $proc @{ command = 'status' }
                if ($s.state -eq 'error') { throw $s.message }
                if ($s.state -eq 'running' -and $s.generated -gt 0) { break }
            }
            if (!$s -or $s.state -ne 'running' -or $s.generated -le 0) { throw 'Did not reach running state before pause' }
            $beforeGen = $s.generated

            $null = Send-Engine $proc @{ command = 'toggle_pause' }
            $paused = $false
            for ($i = 0; $i -lt 50; $i++) {
                Pump-Pattern $clock.Elapsed.TotalSeconds
                Start-Sleep -Milliseconds 40
                $s = Send-Engine $proc @{ command = 'status' }
                if ($s.state -eq 'paused') { $paused = $true; break }
            }
            if (!$paused) { throw "Failed to enter paused state (state=$($s.state))" }

            $null = Send-Engine $proc @{ command = 'toggle_pause' }
            $resumed = $false
            for ($i = 0; $i -lt 100; $i++) {
                Pump-Pattern $clock.Elapsed.TotalSeconds
                Start-Sleep -Milliseconds 40
                $s = Send-Engine $proc @{ command = 'status' }
                if ($s.state -eq 'error') { throw $s.message }
                if ($s.state -eq 'running' -and $s.generated -gt $beforeGen) { $resumed = $true; break }
            }
            if (!$resumed) { throw "Failed to resume generation (state=$($s.state), gen=$($s.generated), before=$beforeGen)" }
            "paused -> resumed cleanly (gen $beforeGen -> $($s.generated))"
        } finally {
            Stop-EngineProcess $proc
        }
    }

    # ------------------------------------------------------------------
    # 6. Existing UI / Optional Admin & Dual-GPU Suites
    # ------------------------------------------------------------------
    Invoke-Case 'Sub-suite: UI Smoke (ui-smoke.ps1)' {
        $form.Hide()
        try {
            & "$PSScriptRoot\ui-smoke.ps1" -BuildFolder $BuildFolder
            if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw "ui-smoke.ps1 exited with $LASTEXITCODE" }
            'ui-smoke.ps1 passed'
        } finally {
            $form.Show()
        }
    } $(if ($SkipUi) { '-SkipUi' } else { '' })

    Invoke-Case 'Sub-suite: GPU Priority (gpu-priority-smoke.ps1)' {
        & "$PSScriptRoot\gpu-priority-smoke.ps1" -BuildFolder $BuildFolder
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw "gpu-priority-smoke.ps1 exited with $LASTEXITCODE" }
        'gpu-priority-smoke.ps1 passed'
    } $(if (!$IncludeAdmin) { 'Opt-in (-IncludeAdmin, triggers UAC)' } else { '' })

    Invoke-Case 'Sub-suite: Dual GPU (dual-gpu-smoke.ps1)' {
        & "$PSScriptRoot\dual-gpu-smoke.ps1" -BuildFolder $BuildFolder
        if ($LASTEXITCODE -and $LASTEXITCODE -ne 0) { throw "dual-gpu-smoke.ps1 exited with $LASTEXITCODE" }
        'dual-gpu-smoke.ps1 passed'
    } $(if (!$IncludeDualGpu) { 'Opt-in (-IncludeDualGpu)' } else { '' })
} finally {
    $form.Dispose()
}

$script:suiteTimer.Stop()
$passed = @($script:results | Where-Object { $_.Status -eq 'PASS' }).Count
$failed = @($script:results | Where-Object { $_.Status -eq 'FAIL' }).Count
$skipped = @($script:results | Where-Object { $_.Status -eq 'SKIP' }).Count

Write-Host ''
Write-Host ("=== Summary: {0} PASS, {1} FAIL, {2} SKIP ({3:N1}s) ===" -f $passed, $failed, $skipped, $script:suiteTimer.Elapsed.TotalSeconds) -ForegroundColor $(if ($failed -eq 0) { 'Green' } else { 'Red' })
$script:results | Format-Table -AutoSize Case, Status, Seconds, Detail

if ($failed -gt 0) { exit 1 }
