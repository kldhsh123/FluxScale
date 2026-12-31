<#
.SYNOPSIS
Builds Windows ARM64 Frayxel SDK DLLs (frayxel_gpu.dll, frayxel_d3d12.dll, frayxel_vk.dll)
from unmodified upstream MIT source into target/frayxel-arm64/.

.DESCRIPTION
Works on both native Windows ARM64 hosts (e.g. GitHub Actions windows-11-arm) and
Windows x64 hosts with Visual Studio C++ ARM64 build tools and Windows SDK ARM64 libs.
Synthesizes an ARM64 vulkan-1.lib import library automatically if no ARM64 Vulkan SDK is installed.
#>
param(
    [string]$Ref = '4d9188e0d233ed9ee0e8f0377b769452bc139d2c',
    [string]$RepoUrl = 'https://github.com/shiquc/Frayxel-Frame-Generation.git',
    [switch]$NoFetch,
    [switch]$SkipVulkan
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root

$srcDir    = Join-Path $root '.tools\frayxel'
$outDir    = Join-Path $root 'target\frayxel-arm64'
$armBuild  = Join-Path $root '.tools\frayxel-build-arm64'

$isArm64Host = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq [System.Runtime.InteropServices.Architecture]::Arm64
$hostArch    = if ($isArm64Host) { 'arm64' } else { 'x64' }
$hostTag     = if ($isArm64Host) { 'Hostarm64' } else { 'Hostx64' }

# ---------------------------------------------------------------------------
# 1. Pre-flight check ALL ARM64 native build prerequisites up front
# ---------------------------------------------------------------------------
$missing = [Collections.Generic.List[string]]::new()

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vsInstalls = @()
if (Test-Path -LiteralPath $vswhere) {
    $vsInstalls = @(& $vswhere -all -products * -sort -property installationPath 2>$null | Where-Object { $_ -and (Test-Path -LiteralPath $_) })
}

$vsPath = $null
$msvcRoot = $null
$hostTagCandidates = if ($isArm64Host) { @('Hostarm64', 'Hostx64') } else { @('Hostx64') }
foreach ($inst in $vsInstalls) {
    foreach ($ht in $hostTagCandidates) {
        $cand = Get-ChildItem (Join-Path $inst 'VC\Tools\MSVC\*') -Directory -ErrorAction SilentlyContinue |
            Sort-Object Name -Descending |
            Where-Object {
                (Test-Path -LiteralPath (Join-Path $_.FullName "bin\$ht\arm64\cl.exe")) -and
                (Test-Path -LiteralPath (Join-Path $_.FullName 'lib\arm64\libcmt.lib'))
            } | Select-Object -First 1
        if ($cand) {
            $vsPath = $inst
            $msvcRoot = $cand.FullName
            $hostTag = $ht
            break
        }
    }
    if ($msvcRoot) { break }
}
if (!$msvcRoot) {
    $missing.Add("Visual Studio C++ ARM64 build tools (missing VC\Tools\MSVC\*\bin\$hostTag\arm64\cl.exe & lib\arm64\libcmt.lib; install 'MSVC C++ ARM64/ARM64EC build tools' in Visual Studio Installer)")
}

$vcvarsall = if ($vsPath) { Join-Path $vsPath 'VC\Auxiliary\Build\vcvarsall.bat' } else { $null }
if ($vcvarsall -and !(Test-Path -LiteralPath $vcvarsall)) { $vcvarsall = $null }

$kitsCandidates = @()
if ($env:WindowsSdkDir) { $kitsCandidates += $env:WindowsSdkDir }
foreach ($regPath in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots', 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots') {
    if (Test-Path -LiteralPath $regPath) {
        $kr = (Get-ItemProperty -LiteralPath $regPath -Name KitsRoot10 -ErrorAction SilentlyContinue).KitsRoot10
        if ($kr) { $kitsCandidates += $kr.TrimEnd('\') }
    }
}
$kitsCandidates += "${env:ProgramFiles(x86)}\Windows Kits\10"
$kitsRoot = $null
$winSdkVer = $null
foreach ($kc in ($kitsCandidates | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ 'Lib')) } | Select-Object -Unique)) {
    $ver = Get-ChildItem (Join-Path $kc 'Lib') -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        Where-Object {
            (Test-Path -LiteralPath (Join-Path $_.FullName 'um\arm64\d3d11.lib')) -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'ucrt\arm64\libucrt.lib'))
        } | Select-Object -First 1 -ExpandProperty Name
    if ($ver) {
        $kitsRoot = $kc
        $winSdkVer = $ver
        break
    }
}
if (!$winSdkVer) {
    $checkedKits = ($kitsCandidates | Select-Object -Unique) -join ', '
    $missing.Add("Windows 10/11 SDK ARM64 libraries (checked: $checkedKits; need Lib\*\um\arm64\d3d11.lib & ucrt\arm64\libucrt.lib)")
}

$cmake = Get-Command cmake.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (!$cmake) {
    $cmakeSearch = @(
        (Join-Path $env:ProgramFiles 'CMake\bin\cmake.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'CMake\bin\cmake.exe')
    )
    foreach ($inst in $vsInstalls) {
        $cmakeSearch += Join-Path $inst 'Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe'
    }
    $cmake = $cmakeSearch | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
}
if (!$cmake) {
    $missing.Add('CMake 3.20+ (install via: winget install -e --id Kitware.CMake)')
}

if ($missing.Count -gt 0) {
    $report = "Missing prerequisites for building Frayxel ARM64:`n - " + ($missing -join "`n - ")
    throw $report
}

$ninja = Get-Command ninja.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
if (!$ninja -and $vsPath) {
    $cand = Join-Path $vsPath 'Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe'
    if (Test-Path -LiteralPath $cand) { $ninja = $cand }
}

function Format-CmdArg([string]$Arg) {
    if ($Arg -match '[\s"]') { '"' + $Arg.Replace('"', '\"') + '"' } else { $Arg }
}

function Invoke-MsvcEnv([ValidateSet('arm64','x64')][string]$TargetArch, [string[]]$Commands) {
    $bat = Join-Path $root ".tools\msvc-$TargetArch.cmd"
    $lines = [Collections.Generic.List[string]]::new()
    $lines.Add('@echo off')
    $vcArg = if ($TargetArch -eq 'arm64') {
        if ($hostTag -eq 'Hostarm64') { 'arm64' } else { 'amd64_arm64' }
    } else {
        if ($hostTag -eq 'Hostarm64') { 'arm64_amd64' } else { 'amd64' }
    }
    if ($vcvarsall) {
        $lines.Add("call `"$vcvarsall`" $vcArg")
        $lines.Add('if errorlevel 1 exit /b %errorlevel%')
    } else {
        $binDir    = Join-Path $msvcRoot "bin\$hostTag\$TargetArch"
        $hostBin   = Join-Path $msvcRoot "bin\$hostTag\$hostArch"
        $sdkBinDir = Join-Path $kitsRoot "bin\$winSdkVer\$hostArch"
        $incPaths  = @(
            (Join-Path $msvcRoot 'include'),
            (Join-Path $kitsRoot "Include\$winSdkVer\ucrt"),
            (Join-Path $kitsRoot "Include\$winSdkVer\um"),
            (Join-Path $kitsRoot "Include\$winSdkVer\shared"),
            (Join-Path $kitsRoot "Include\$winSdkVer\winrt")
        ) -join ';'
        $libPaths  = @(
            (Join-Path $msvcRoot "lib\$TargetArch"),
            (Join-Path $msvcRoot "lib\onecore\$TargetArch"),
            (Join-Path $kitsRoot "Lib\$winSdkVer\ucrt\$TargetArch"),
            (Join-Path $kitsRoot "Lib\$winSdkVer\um\$TargetArch")
        ) -join ';'
        $pathAdd = @($binDir, $hostBin, $sdkBinDir) -join ';'
        $lines.Add("set `"PATH=$pathAdd;%PATH%`"")
        $lines.Add("set `"INCLUDE=$incPaths`"")
        $lines.Add("set `"LIB=$libPaths`"")
    }
    if ($ninja) {
        $ninjaDir = Split-Path -Parent $ninja
        $lines.Add("set `"PATH=$ninjaDir;%PATH%`"")
    }
    foreach ($c in $Commands) {
        $lines.Add($c)
        $lines.Add('if errorlevel 1 exit /b %errorlevel%')
    }
    [IO.File]::WriteAllLines($bat, $lines, [Text.UTF8Encoding]::new($false))
    & cmd.exe /d /c $bat
    if ($LASTEXITCODE -ne 0) { throw "MSVC ($TargetArch) build step failed (exit $LASTEXITCODE)" }
}

function Reset-BuildDir([string]$Dir) {
    if (Test-Path -LiteralPath $Dir) { Remove-Item -LiteralPath $Dir -Recurse -Force }
}

# ---------------------------------------------------------------------------
# 2. Ensure Frayxel source tree at pinned commit
# ---------------------------------------------------------------------------
if (!(Test-Path -LiteralPath (Join-Path $srcDir '.git'))) {
    Write-Host "Cloning Frayxel ($Ref) into $srcDir ..." -ForegroundColor Cyan
    git clone --filter=blob:none $RepoUrl $srcDir
    if ($LASTEXITCODE -ne 0) { throw 'git clone Frayxel failed' }
} elseif (!$NoFetch) {
    git -C $srcDir fetch --tags --force origin
    if ($LASTEXITCODE -ne 0) { throw 'git fetch Frayxel failed' }
}

$sparse = git -C $srcDir config --bool core.sparseCheckout 2>$null
if ($sparse -eq 'true') {
    git -C $srcDir sparse-checkout add /CMakeLists.txt /LICENSE cmake native frayxel experiments/native_sdr
    if ($LASTEXITCODE -ne 0) { throw 'git sparse-checkout add failed' }
}
git -C $srcDir checkout --detach $Ref
if ($LASTEXITCODE -ne 0) { throw "git checkout $Ref failed" }
$commit = (git -C $srcDir rev-parse HEAD).Trim()

# ---------------------------------------------------------------------------
# 3. Ensure host dxc.exe (supports DXIL + SPIR-V)
# ---------------------------------------------------------------------------
& "$root\packaging\dxc.ps1" -Arch $hostArch -NeedExe
$dxcExe = if ($isArm64Host) { Join-Path $root 'target\dxc-arm64\dxc.exe' } else { Join-Path $root 'target\debug\dxc.exe' }
if (!(Test-Path -LiteralPath $dxcExe)) { throw "Missing host dxc.exe at $dxcExe" }

# ---------------------------------------------------------------------------
# 4. Prepare Vulkan headers + ARM64 vulkan-1.lib (reuse or synthesize)
# ---------------------------------------------------------------------------
$commonArgs = @(
    '-DBUILD_TESTING=OFF',
    '-DFRAYXEL_STATIC_CRT=ON',
    "-DFX_DXC=$dxcExe"
)
$targets = @('frayxel_gpu', 'frayxel_d3d12')
if ($SkipVulkan) {
    $commonArgs += '-DFRAYXEL_D3D12=ON'
} else {
    function Test-Arm64ImportLib([string]$LibPath) {
        if (!(Test-Path -LiteralPath $LibPath)) { return $false }
        $bytes = [IO.File]::ReadAllBytes($LibPath)
        for ($i = 0; $i + 7 -lt $bytes.Length; $i++) {
            if ($bytes[$i] -eq 0 -and $bytes[$i+1] -eq 0 -and $bytes[$i+2] -eq 0xFF -and $bytes[$i+3] -eq 0xFF -and
                $bytes[$i+4] -eq 0 -and $bytes[$i+5] -eq 0 -and $bytes[$i+6] -eq 0x64 -and $bytes[$i+7] -eq 0xAA) {
                return $true
            }
        }
        return $false
    }
    $vkCandidates = @()
    if ($env:VULKAN_ARM64_SDK) { $vkCandidates += $env:VULKAN_ARM64_SDK }
    if ($env:VULKAN_SDK) { $vkCandidates += $env:VULKAN_SDK }
    $vkCandidates += @(Get-ChildItem 'C:\VulkanSDK' -Directory -ErrorAction SilentlyContinue | Sort-Object Name -Descending | Select-Object -ExpandProperty FullName)
    $vkInc = $null
    $vkLib = $null
    foreach ($rootCand in ($vkCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -Unique)) {
        $incCand = Join-Path $rootCand 'Include'
        if (!(Test-Path -LiteralPath (Join-Path $incCand 'vulkan\vulkan_core.h'))) { continue }
        if (!$vkInc) { $vkInc = $incCand }
        foreach ($libRel in 'LibARM64\vulkan-1.lib', 'Lib\vulkan-1.lib') {
            $libCand = Join-Path $rootCand $libRel
            if (Test-Arm64ImportLib $libCand) {
                $vkInc = $incCand
                $vkLib = $libCand
                break
            }
        }
        if ($vkLib) { break }
    }
    if (!$vkInc) {
        $hdrRepo = Join-Path $root '.tools\vulkan-headers'
        if (!(Test-Path -LiteralPath (Join-Path $hdrRepo 'include\vulkan\vulkan_core.h'))) {
            Write-Host 'Fetching Khronos Vulkan-Headers into .tools/vulkan-headers ...' -ForegroundColor Cyan
            git clone --depth 1 --branch v1.4.309 https://github.com/KhronosGroup/Vulkan-Headers.git $hdrRepo
            if ($LASTEXITCODE -ne 0) { throw 'git clone Vulkan-Headers failed' }
        }
        $vkInc = Join-Path $hdrRepo 'include'
    }
    if (!$vkLib) {
        $vkGenDir = Join-Path $root '.tools\vulkan-arm64'
        New-Item -ItemType Directory -Path $vkGenDir -Force | Out-Null
        $vkDef = Join-Path $vkGenDir 'vulkan-1.def'
        $vkGenLib = Join-Path $vkGenDir 'vulkan-1.lib'
        if (!(Test-Arm64ImportLib $vkGenLib)) {
            $libExe = Join-Path $msvcRoot "bin\$hostTag\arm64\lib.exe"
            if (!(Test-Path -LiteralPath $libExe)) { $libExe = Join-Path $msvcRoot "bin\$hostTag\$hostArch\lib.exe" }
            $coreH = Get-Content -LiteralPath (Join-Path $vkInc 'vulkan\vulkan_core.h') -Raw -Encoding UTF8
            $exports = [regex]::Matches($coreH, 'VKAPI_CALL\s+(vk[A-Za-z0-9_]+)\s*\(') |
                ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique
            if ($exports.Count -lt 50) { throw "Unexpectedly few Vulkan exports parsed from vulkan_core.h ($($exports.Count))" }
            $defLines = @('LIBRARY vulkan-1.dll', 'EXPORTS') + ($exports | ForEach-Object { "    $_" })
            [IO.File]::WriteAllLines($vkDef, $defLines, [Text.UTF8Encoding]::new($false))
            Write-Host "Synthesizing ARM64 vulkan-1.lib ($($exports.Count) exports) ..." -ForegroundColor Cyan
            & $libExe /NOLOGO "/DEF:$vkDef" "/OUT:$vkGenLib" /MACHINE:ARM64
            if ($LASTEXITCODE -ne 0 -or !(Test-Arm64ImportLib $vkGenLib)) {
                throw 'Failed to generate ARM64 vulkan-1.lib import library'
            }
        }
        $vkLib = $vkGenLib
    }
    $commonArgs += "-DVulkan_INCLUDE_DIR=$vkInc"
    $commonArgs += "-DVulkan_LIBRARY=$vkLib"
    $commonArgs += '-DFRAYXEL_NATIVE_SDR=ON'
    $targets += 'frayxel_vk'
}

# ---------------------------------------------------------------------------
# 5. Configure & build Frayxel ARM64 via direct MSVC environment
# ---------------------------------------------------------------------------
$wantGen = if ($isArm64Host -and $ninja) { 'Ninja' } else { 'NMake Makefiles' }
Write-Host "Building Frayxel ARM64 ($commit, host=$hostArch, gen=$wantGen, targets=$($targets -join ',')) ..." -ForegroundColor Cyan

$cacheFile = Join-Path $armBuild 'CMakeCache.txt'
if (Test-Path -LiteralPath $cacheFile) {
    $cacheTxt = Get-Content -LiteralPath $cacheFile -Raw -ErrorAction SilentlyContinue
    if ($cacheTxt -notmatch "CMAKE_GENERATOR:INTERNAL=$([regex]::Escape($wantGen))") {
        Reset-BuildDir $armBuild
    }
}

$argStr = (@('-S', $srcDir, '-B', $armBuild, '-G', $wantGen, '-DCMAKE_BUILD_TYPE=Release') + $commonArgs | ForEach-Object { Format-CmdArg $_ }) -join ' '
Invoke-MsvcEnv 'arm64' @("$(Format-CmdArg $cmake) $argStr")

if ($isArm64Host) {
    $tStr = ($targets | ForEach-Object { Format-CmdArg $_ }) -join ' '
    Invoke-MsvcEnv 'arm64' @("$(Format-CmdArg $cmake) --build $(Format-CmdArg $armBuild) --target $tStr")
} else {
    Write-Host 'Packing D3D11 embedded shaders on host via d3dcompiler_47.dll ...' -ForegroundColor Cyan
    if (-not ('FxShaderPacker' -as [type])) {
        $packerCs = @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;

public static class FxShaderPacker {
    [StructLayout(LayoutKind.Sequential)]
    private struct D3D_SHADER_MACRO {
        public IntPtr Name;
        public IntPtr Definition;
    }

    [DllImport("d3dcompiler_47.dll", CallingConvention = CallingConvention.StdCall)]
    private static extern int D3DCompile(
        byte[] pSrcData,
        UIntPtr SrcDataSize,
        [MarshalAs(UnmanagedType.LPStr)] string pSourceName,
        IntPtr pDefines,
        IntPtr pInclude,
        [MarshalAs(UnmanagedType.LPStr)] string pEntrypoint,
        [MarshalAs(UnmanagedType.LPStr)] string pTarget,
        uint Flags1,
        uint Flags2,
        out IntPtr ppCode,
        out IntPtr ppErrorMsgs);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint ReleaseDelegate(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate IntPtr GetBufferPointerDelegate(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate UIntPtr GetBufferSizeDelegate(IntPtr self);

    private static byte[] ReadBlob(IntPtr blob) {
        IntPtr vtable = Marshal.ReadIntPtr(blob);
        var getPtr = (GetBufferPointerDelegate)Marshal.GetDelegateForFunctionPointer(
            Marshal.ReadIntPtr(vtable, 3 * IntPtr.Size), typeof(GetBufferPointerDelegate));
        var getSize = (GetBufferSizeDelegate)Marshal.GetDelegateForFunctionPointer(
            Marshal.ReadIntPtr(vtable, 4 * IntPtr.Size), typeof(GetBufferSizeDelegate));
        IntPtr ptr = getPtr(blob);
        int len = checked((int)(ulong)getSize(blob));
        byte[] data = new byte[len];
        if (len > 0) Marshal.Copy(ptr, data, 0, len);
        return data;
    }

    private static void ReleaseBlob(IntPtr blob) {
        if (blob == IntPtr.Zero) return;
        IntPtr vtable = Marshal.ReadIntPtr(blob);
        var rel = (ReleaseDelegate)Marshal.GetDelegateForFunctionPointer(
            Marshal.ReadIntPtr(vtable, 2 * IntPtr.Size), typeof(ReleaseDelegate));
        rel(blob);
    }

    private static byte[] Compile(byte[] source, string entry, string[] macroNames) {
        int count = macroNames.Length;
        int structSize = Marshal.SizeOf(typeof(D3D_SHADER_MACRO));
        IntPtr mem = Marshal.AllocHGlobal(structSize * (count + 1));
        var allocs = new List<IntPtr>();
        IntPtr code = IntPtr.Zero;
        IntPtr diag = IntPtr.Zero;
        try {
            IntPtr one = Marshal.StringToHGlobalAnsi("1");
            allocs.Add(one);
            for (int i = 0; i < count; ++i) {
                IntPtr namePtr = Marshal.StringToHGlobalAnsi(macroNames[i]);
                allocs.Add(namePtr);
                var m = new D3D_SHADER_MACRO { Name = namePtr, Definition = one };
                Marshal.StructureToPtr(m, IntPtr.Add(mem, i * structSize), false);
            }
            var term = new D3D_SHADER_MACRO { Name = IntPtr.Zero, Definition = IntPtr.Zero };
            Marshal.StructureToPtr(term, IntPtr.Add(mem, count * structSize), false);

            int hr = D3DCompile(source, (UIntPtr)source.Length, null, mem, IntPtr.Zero,
                entry, "cs_5_0", 1u << 15, 0u, out code, out diag);
            if (hr < 0) {
                string msg = diag != IntPtr.Zero
                    ? Encoding.UTF8.GetString(ReadBlob(diag))
                    : "Cannot compile " + entry + " (HRESULT 0x" + hr.ToString("X8") + ")";
                throw new InvalidOperationException(msg);
            }
            return ReadBlob(code);
        } finally {
            ReleaseBlob(code);
            ReleaseBlob(diag);
            foreach (var p in allocs) Marshal.FreeHGlobal(p);
            Marshal.FreeHGlobal(mem);
        }
    }

    private static byte[] Prepend(string prefix, byte[] body) {
        byte[] pre = Encoding.ASCII.GetBytes(prefix);
        byte[] res = new byte[pre.Length + body.Length];
        Buffer.BlockCopy(pre, 0, res, 0, pre.Length);
        Buffer.BlockCopy(body, 0, res, pre.Length, body.Length);
        return res;
    }

    private static void Emit(StringBuilder sb, string id, byte[] data) {
        sb.Append("static constexpr unsigned char ").Append(id).Append("[] = {");
        for (int i = 0; i < data.Length; ++i) {
            if (i % 32 == 0) sb.Append('\n');
            sb.Append(data[i]).Append(',');
        }
        sb.Append("\n};\n");
    }

    public static void Pack(string standardPath, string perfPath, string balancedPath, string lineFlowPath, string outPath) {
        string[] entries = new string[] {
            "luminance", "shrink", "estimate", "estimate", "estimate",
            "compose", "compose", "gather", "composeAt", "estimate",
            "packRgb", "packRgb", "sprite", "estimate", "luminance",
            "estimate", "compose", "composeAt", "packRgb", "packRgb",
            "composeAt", "composeAt", "detectCut", "composeAt", "composeAt",
            "composeAt", "composeAt"
        };
        string[][] defines = new string[][] {
            new string[0],
            new string[0],
            new string[0],
            new string[] { "FX_FLOW_COARSE", "FX_PAIRED_COARSE" },
            new string[] { "FX_FINE_GRID" },
            new string[0],
            new string[] { "FX_FLOW_ONLY" },
            new string[0],
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_TIMED_PAIR" },
            new string[] { "FX_SPARSE_GRID" },
            new string[] { "FX_FLOW_ONLY", "FX_PACK_RGB" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_TIMED_PAIR", "FX_PACK_RGB" },
            new string[] { "FX_PIXEL_ART" },
            new string[] { "FX_FLOW_COARSE", "FX_PAIRED_COARSE", "FX_WIDE_MOTION" },
            new string[] { "FX_HALF_FLOW" },
            new string[] { "FX_SPARSE_GRID", "FX_HALF_REFINE" },
            new string[] { "FX_FLOW_ONLY", "FX_HALF_FLOW" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_TIMED_PAIR", "FX_HALF_FLOW" },
            new string[] { "FX_FLOW_ONLY", "FX_PACK_RGB", "FX_HALF_FLOW" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_TIMED_PAIR", "FX_PACK_RGB", "FX_HALF_FLOW" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_HALF_FLOW" },
            new string[0],
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_CUSTOM_PHASES" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_CUSTOM_PHASES", "FX_TIMED_PAIR" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_CUSTOM_PHASES", "FX_HALF_FLOW" },
            new string[] { "FX_FLOW_ONLY", "FX_TIMED", "FX_CUSTOM_PHASES", "FX_TIMED_PAIR", "FX_HALF_FLOW" }
        };
        int[] hdrPasses = new int[] { 0, 14, 22, 6, 8, 20, 16, 17, 21, 24, 23, 26, 25 };

        var sb = new StringBuilder(1024 * 1024);
        sb.Append("namespace fxshader {\n");
        string[] paths = new string[] { standardPath, perfPath };
        string[] prefixes = new string[] { "standard", "performance" };
        for (int i = 0; i < 2; ++i) {
            string prefix = prefixes[i];
            byte[] raw = File.ReadAllBytes(paths[i]);
            Emit(sb, prefix + "Source", raw);
            byte[] src = Prepend("#define FX_PAN_SUPPORT 5u\n#define FX_AUTO_CUT 1\n", raw);
            for (int j = 0; j < entries.Length; ++j) {
                byte[] bc = Compile(src, entries[j], defines[j]);
                Emit(sb, prefix + j, bc);
            }
            bool[] hdr = new bool[entries.Length];
            byte[] hdrSrc = Prepend("#define FX_HDR 1\n", src);
            for (int k = 0; k < hdrPasses.Length; ++k) {
                int pass = hdrPasses[k];
                hdr[pass] = true;
                byte[] bc = Compile(hdrSrc, entries[pass], defines[pass]);
                Emit(sb, prefix + "Hdr" + pass, bc);
            }
            sb.Append("static constexpr Bundle ").Append(prefix).Append(" = {{").Append(prefix)
              .Append("Source, sizeof(").Append(prefix).Append("Source)}, {\n");
            for (int j = 0; j < entries.Length; ++j) {
                sb.Append('{').Append(prefix).Append(j).Append(", sizeof(").Append(prefix).Append(j).Append(")},\n");
            }
            sb.Append("}, {\n");
            for (int j = 0; j < entries.Length; ++j) {
                if (hdr[j]) {
                    sb.Append('{').Append(prefix).Append("Hdr").Append(j).Append(", sizeof(")
                      .Append(prefix).Append("Hdr").Append(j).Append(")},\n");
                } else {
                    sb.Append("{nullptr, 0},\n");
                }
            }
            sb.Append("}};\n");
        }
        byte[] balRaw = File.ReadAllBytes(balancedPath);
        byte[] balBc = Compile(balRaw, entries[0], defines[0]);
        sb.Append("#define FX_EMBED_BALANCED 1\n");
        Emit(sb, "balancedLuma", balBc);
        byte[] halfBc = Compile(Prepend("#define FX_HALF_FLOW 1\n", balRaw), entries[0], defines[0]);
        sb.Append("#define FX_EMBED_COMPACT_HALF 1\n");
        Emit(sb, "compactHalfLuma", halfBc);
        if (!string.IsNullOrEmpty(lineFlowPath) && File.Exists(lineFlowPath)) {
            byte[] lineRaw = File.ReadAllBytes(lineFlowPath);
            string[] lineEntries = new string[] { "lineProfiles", "lineConsensus", "correctLines" };
            for (int i = 0; i < lineEntries.Length; ++i) {
                byte[] lineBc = Compile(lineRaw, lineEntries[i], new string[0]);
                Emit(sb, lineEntries[i], lineBc);
            }
        }
        sb.Append("}\n");

        File.WriteAllText(outPath, sb.ToString(), new UTF8Encoding(false));
    }
}
'@
        Add-Type -TypeDefinition $packerCs -Language CSharp
    }
    $bundleDir = Join-Path $armBuild 'Release'
    New-Item -ItemType Directory -Path $bundleDir -Force | Out-Null
    $bundleOut = Join-Path $bundleDir 'embedded_shaders.h'
    $lineFlowSrc = Join-Path $srcDir 'frayxel\line_flow.hlsl'
    [FxShaderPacker]::Pack(
        (Join-Path $srcDir 'frayxel\midpoint.hlsl'),
        (Join-Path $armBuild 'midpoint-performance.hlsl'),
        (Join-Path $srcDir 'frayxel\balanced.hlsl'),
        $(if (Test-Path -LiteralPath $lineFlowSrc) { $lineFlowSrc } else { '' }),
        $bundleOut
    )
    # Satisfy NMake's timestamp prerequisite on frayxel_pack_shaders.exe without building an x64 binary
    $dummyPacker = Join-Path $armBuild 'frayxel_pack_shaders.exe'
    if (!(Test-Path -LiteralPath $dummyPacker)) { [IO.File]::WriteAllBytes($dummyPacker, [byte[]]@()) }
    (Get-Item -LiteralPath $dummyPacker).LastWriteTime = [datetime]'2000-01-01'
    (Get-Item -LiteralPath $bundleOut).LastWriteTime = (Get-Date).AddSeconds(2)

    $nativeTargets = @($targets | Where-Object { $_ -ne 'frayxel_gpu' })
    $armCmds = @()
    if ($nativeTargets.Count -gt 0) {
        $tStr = ($nativeTargets | ForEach-Object { Format-CmdArg $_ }) -join ' '
        $armCmds += "$(Format-CmdArg $cmake) --build $(Format-CmdArg $armBuild) --target $tStr"
    }
    # Build frayxel_gpu/fast so NMake uses our generated Release/embedded_shaders.h without building ARM64 frayxel_pack_shaders
    $armCmds += "$(Format-CmdArg $cmake) --build $(Format-CmdArg $armBuild) --target frayxel_gpu/fast"
    Invoke-MsvcEnv 'arm64' $armCmds
}

# ---------------------------------------------------------------------------
# 6. Collect output DLLs and verify ARM64 PE machine header (0xAA64)
# ---------------------------------------------------------------------------
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
function Assert-Arm64Pe([string]$DllPath) {
    $bytes = [IO.File]::ReadAllBytes($DllPath)
    $peOff = [BitConverter]::ToInt32($bytes, 0x3C)
    $machine = [BitConverter]::ToUInt16($bytes, $peOff + 4)
    if ($machine -ne 0xAA64) {
        throw "Expected ARM64 PE (0xAA64) for $DllPath, got 0x$($machine.ToString('X4'))"
    }
}

foreach ($t in $targets) {
    $dllName = "$t.dll"
    $srcDll = @(
        (Join-Path $armBuild "Release\$dllName"),
        (Join-Path $armBuild "$dllName")
    ) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if (!$srcDll) { throw "Built DLL missing: $dllName" }
    Assert-Arm64Pe $srcDll
    Copy-Item -LiteralPath $srcDll -Destination (Join-Path $outDir $dllName) -Force
    $hash = (Get-FileHash -LiteralPath (Join-Path $outDir $dllName) -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host "Built ARM64 $dllName ($hash)" -ForegroundColor Green
}

$notice = @"
Frayxel Frame Generation (FXFG) by shiquc
Windows ARM64 D3D11, D3D12 and Vulkan DLLs built from unmodified upstream MIT source.
The license is included in LICENSE-Frayxel.txt.
Corresponding upstream source commit:
https://github.com/shiquc/Frayxel-Frame-Generation/tree/$commit
The unmodified motion model ships as models/frayxel/motion.json under the MIT License.
https://github.com/shiquc/Frayxel-Frame-Generation/blob/$commit/frayxel/motion.json
"@
[IO.File]::WriteAllText((Join-Path $outDir 'NOTICE-Frayxel.txt'), $notice, [Text.UTF8Encoding]::new($false))
Write-Host "Frayxel ARM64 DLLs ready in $outDir" -ForegroundColor Green
