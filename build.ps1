param(
    [switch]$Optimized,
    [switch]$Demo,
    [switch]$FluxDemo,
    [switch]$Test,
    [switch]$EngineOnly,
    [switch]$UIOnly,
    [switch]$StoreBuild,
    [ValidateSet('x64','arm64')][string]$Arch='x64',
    [switch]$SkipFrayxelVulkan
)
$ErrorActionPreference="Stop"
Set-Location $PSScriptRoot
$isArm64 = $Arch -eq 'arm64'
$isArm64Host = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq [System.Runtime.InteropServices.Architecture]::Arm64

if((Get-FileHash vendor/frayxel/motion.json -Algorithm SHA256).Hash -ne '4ce11857b4ad32590dd545b908399bb71d8d4afac4078461c24f98286959ca50'){
    throw 'Frayxel motion model checksum mismatch'
}

if(!$isArm64){
    $sdkHashes=@{
        'frayxel_d3d12.dll'='9f1662d03b877ec1f209044f492d76f17bcd29eb41f91a818ca42e0ce49c5552'
        'frayxel_gpu.dll'='33517379cb71355f71d124377a72238a8065f09ea15c2371e40a29364f1674a5'
        'frayxel_vk.dll'='cbdf25686ac5065553621ccb865ad2f019ea9821ed4d754aa9e61e45ebdc366b'
    }
    $frayxel=foreach($name in $sdkHashes.Keys){
        $path="vendor/frayxel/$name"
        if((Get-FileHash $path -Algorithm SHA256).Hash -ne $sdkHashes[$name]){throw "Frayxel SDK checksum mismatch for $name"}
        $path
    }
    $frayxelNotice='vendor/frayxel/NOTICE-Frayxel.txt'
}else{
    $requiredFx = if($SkipFrayxelVulkan){@('frayxel_d3d12.dll','frayxel_gpu.dll')}else{@('frayxel_d3d12.dll','frayxel_gpu.dll','frayxel_vk.dll')}
    $missingFx = @($requiredFx | Where-Object { !(Test-Path "target/frayxel-arm64/$_") })
    if($missingFx.Count -gt 0 -or !(Test-Path 'target/frayxel-arm64/NOTICE-Frayxel.txt')){
        & "$PSScriptRoot\tools\build-frayxel-arm64.ps1" -SkipVulkan:$SkipFrayxelVulkan
        if($LASTEXITCODE){exit 1}
    }
    $frayxel = @($requiredFx | ForEach-Object { "target/frayxel-arm64/$_" })
    $frayxelNotice = 'target/frayxel-arm64/NOTICE-Frayxel.txt'
}

$dxcDir = if($isArm64){'target/dxc-arm64'}else{'target/debug'}
$rustTarget = if($isArm64){'aarch64-pc-windows-msvc'}else{$null}
$cargoOutDir = if($isArm64){'target/aarch64-pc-windows-msvc/release'}else{'target/release'}
$engineExe = "$cargoOutDir/fluxscale-engine.exe"

if($FluxDemo){$Demo=$true}
if(!$EngineOnly -or $Demo){ & "$PSScriptRoot\packaging\dxc.ps1" -Arch $Arch }
if(Test-Path .tools/cargo/bin/cargo.exe){
    $env:CARGO_HOME="$pwd\.tools\cargo"
    $env:RUSTUP_HOME="$pwd\.tools\rustup"
    $env:Path="$env:CARGO_HOME\bin;$env:Path"
}
if(!$isArm64Host -and (Test-Path .tools/sdk/c)){
    $env:LIB="$pwd\.tools\sdk\c\um\x64;$pwd\.tools\sdk\c\ucrt\x64;$env:LIB"
}
if(Test-Path .tools/nuget){
    $env:DOTNET_CLI_HOME="$pwd\.tools"
    $env:NUGET_PACKAGES="$pwd\.tools\nuget"
}
if(!$UIOnly){
    # FlyHigh matches literal LF-terminated WGSL fragments at runtime.
    $invalidShaders = @(Get-ChildItem vendor/flyhigh/shaders -Recurse -Filter *.wgsl -File |
        Where-Object { [IO.File]::ReadAllText($_.FullName).Contains("`r") })
    if ($invalidShaders.Count) {
        $paths = ($invalidShaders | ForEach-Object { $_.Name }) -join ', '
        throw "FlyHigh WGSL files require LF line endings. Re-check out these files using .gitattributes before rebuilding: $paths"
    }
    if(!$isArm64Host -and !(Get-Command link.exe -ErrorAction SilentlyContinue) -and (Test-Path .tools/sdk/c)){
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="rust-lld.exe"
        $vs=& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -all -products * -sort -property installationPath | Select-Object -First 1
        if($vs){
            $lib=Get-Item "$vs\VC\Tools\MSVC\*\lib\onecore\x64" -ErrorAction SilentlyContinue | Select-Object -Last 1
            if($lib){ $env:LIB="$lib;$env:LIB" }
        }
    }
    $cargoTargetArgs = @()
    if($isArm64){
        $hostArch = if($isArm64Host){'arm64'}else{'x64'}
        $hostTag = if($isArm64Host){'Hostarm64'}else{'Hostx64'}
        $hostTagCandidates = if($isArm64Host){@('Hostarm64','Hostx64')}else{@('Hostx64')}
        $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
        $armMsvc = $null
        if(Test-Path -LiteralPath $vswhere){
            foreach($inst in @(& $vswhere -all -products * -sort -property installationPath 2>$null)){
                foreach($ht in $hostTagCandidates){
                    $cand = Get-ChildItem (Join-Path $inst 'VC\Tools\MSVC\*') -Directory -ErrorAction SilentlyContinue |
                        Sort-Object Name -Descending |
                        Where-Object {
                            (Test-Path -LiteralPath (Join-Path $_.FullName "bin\$ht\arm64\link.exe")) -and
                            ((Test-Path -LiteralPath (Join-Path $_.FullName 'lib\arm64\msvcrt.lib')) -or
                             (Test-Path -LiteralPath (Join-Path $_.FullName 'lib\onecore\arm64\msvcrt.lib')))
                        } | Select-Object -First 1
                    if($cand){ $armMsvc = $cand.FullName; $hostTag = $ht; break }
                }
                if($armMsvc){ break }
            }
        }
        $kitsCandidates = @()
        if($env:WindowsSdkDir){ $kitsCandidates += $env:WindowsSdkDir }
        foreach($regPath in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows Kits\Installed Roots','HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots'){
            if(Test-Path -LiteralPath $regPath){
                $kr = (Get-ItemProperty -LiteralPath $regPath -Name KitsRoot10 -ErrorAction SilentlyContinue).KitsRoot10
                if($kr){ $kitsCandidates += $kr.TrimEnd('\') }
            }
        }
        $kitsCandidates += "${env:ProgramFiles(x86)}\Windows Kits\10"
        $kitsRoot = $null
        $armSdkVer = $null
        foreach($kc in ($kitsCandidates | Where-Object { $_ -and (Test-Path -LiteralPath (Join-Path $_ 'Lib')) } | Select-Object -Unique)){
            $ver = Get-ChildItem (Join-Path $kc 'Lib') -Directory -ErrorAction SilentlyContinue |
                Sort-Object Name -Descending |
                Where-Object {
                    (Test-Path -LiteralPath (Join-Path $_.FullName 'um\arm64\kernel32.lib')) -and
                    (Test-Path -LiteralPath (Join-Path $_.FullName 'ucrt\arm64\ucrt.lib'))
                } | Select-Object -First 1 -ExpandProperty Name
            if($ver){ $kitsRoot = $kc; $armSdkVer = $ver; break }
        }
        if(!$armMsvc -or !$armSdkVer){
            throw "Missing MSVC ARM64 linker/libs or Windows SDK ARM64 libs for Rust aarch64-pc-windows-msvc. Install 'MSVC C++ ARM64/ARM64EC build tools' and 'Windows 11 SDK' in Visual Studio Installer."
        }
        $armBinDir = Join-Path $armMsvc "bin\$hostTag\arm64"
        $hostBinDir = Join-Path $armMsvc "bin\$hostTag\$hostArch"
        # Append (do not prepend) so host x64 build scripts keep using x64 tools while ARM64 link.exe finds its companion DLLs
        $env:PATH = "$env:PATH;$armBinDir;$hostBinDir"
        $env:CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_LINKER = Join-Path $armBinDir 'link.exe'
        $armLibDirs = @(
            (Join-Path $armMsvc 'lib\arm64'),
            (Join-Path $armMsvc 'lib\onecore\arm64'),
            (Join-Path $kitsRoot "Lib\$armSdkVer\um\arm64"),
            (Join-Path $kitsRoot "Lib\$armSdkVer\ucrt\arm64")
        ) | Where-Object { Test-Path -LiteralPath $_ }
        # Pass ARM64 library paths strictly to the aarch64 target (never pollute global LIB for x64 host build scripts)
        $armFlags = ($armLibDirs | ForEach-Object {
            $esc = $_.Replace('\', '\\').Replace('"', '\"')
            '"-L","native=' + $esc + '"'
        }) -join ','
        $cargoTargetArgs = @('--target', $rustTarget, '--config', "target.aarch64-pc-windows-msvc.rustflags=[$armFlags]")
    }
    if($env:FLUX_FORMAT -eq "1"){rustfmt --edition 2024 engine/main.rs examples/compare.rs}
    if($isArm64 -and (Get-Command rustup -ErrorAction SilentlyContinue)){
        $installedTargets = @(rustup target list --installed)
        if($installedTargets -notcontains $rustTarget){
            Write-Host "Installing Rust target $rustTarget ..." -ForegroundColor Cyan
            rustup target add $rustTarget
            if($LASTEXITCODE){exit 1}
        }
    }
    if($Demo){
        cargo build --locked --release --example compare @cargoTargetArgs
        if($LASTEXITCODE){exit 1}
        Copy-Item "$dxcDir/dx*.dll" "$cargoOutDir/examples"
        if($FluxDemo){ & "$cargoOutDir/examples/compare.exe" --fsfg } else { & "$cargoOutDir/examples/compare.exe" }
        exit $LASTEXITCODE
    }
    if($Test){
        if($isArm64 -and !$isArm64Host){
            Write-Warning 'Skipping ARM64 Rust unit test execution on x64 host (building test binary only).'
            cargo test --release --locked --no-run @cargoTargetArgs
        }else{
            cargo test --release --locked @cargoTargetArgs
        }
        if($LASTEXITCODE){exit 1}
    }
    cargo build --locked --release @cargoTargetArgs
    if($LASTEXITCODE){exit 1}
}
$outputDir=if($StoreBuild){"artifacts/FluxScale-store-$Arch"}elseif($Optimized){"artifacts/FluxScale-optimized-$Arch"}else{"artifacts/FluxScale-win-$Arch"}
if($EngineOnly -and (Test-Path $outputDir)){ Copy-Item $engineExe $outputDir -Force }
if(!$EngineOnly){
    # Keep obsolete SDK files out of packages built over an older output directory.
    if(Test-Path "$outputDir/DirectML.dll"){
        Rename-Item -LiteralPath $outputDir -NewName "FluxScale-win-$Arch-backup-$([guid]::NewGuid())"
    }
    $msPlatform = if($isArm64){'ARM64'}else{'x64'}
    $lockHasArch = !$isArm64 -or ((Get-Content ui/packages.lock.json -Raw -ErrorAction SilentlyContinue) -match 'win-arm64')
    $lockArg = if($lockHasArch){'-p:RestoreLockedMode=true'}else{'-p:RestoreLockedMode=false'}
    $engineAbs = [IO.Path]::GetFullPath((Join-Path $pwd $engineExe))
    dotnet build ui $lockArg -c Release -p:Platform=$msPlatform -p:NuGetAudit=false -p:StoreBuild=$StoreBuild "-p:EnginePath=$engineAbs" -o $outputDir
    if($LASTEXITCODE){exit 1}
}
if(!$EngineOnly){
    Copy-Item LICENSE-Scaling.txt $outputDir
    Copy-Item "$dxcDir/dxcompiler.dll", "$dxcDir/dxil.dll", "$dxcDir/LICENSE-dxcompiler.txt", "$dxcDir/LICENSE-dxil.txt" $outputDir -Force
    Copy-Item vendor/flyhigh/models $outputDir -Recurse -Force
    Copy-Item vendor/flyhigh/NOTICE, vendor/flyhigh/LICENSE $outputDir
}
function Copy-FsfgModel([string]$Destination) {
    foreach($name in 'fsfg-base','fsfg-lite','fsfg-pro','rife-v4.22-lite','rife-v4.26'){
        $dir=Join-Path $Destination "models/$name"
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        Copy-Item "models/$name/*" $dir -Force
    }
}
if(!$UIOnly){ Copy-FsfgModel $cargoOutDir }
if(Test-Path $outputDir){ Copy-FsfgModel $outputDir }
function Copy-FrayxelRuntime([string]$Destination) {
    $models=Join-Path $Destination 'models/frayxel'
    New-Item -ItemType Directory -Path $models -Force | Out-Null
    Copy-Item vendor/frayxel/motion.json $models -Force
    Copy-Item $frayxel $Destination -Force
    Copy-Item vendor/frayxel/LICENSE-Frayxel.txt, $frayxelNotice $Destination -Force
}
if(!$UIOnly){ Copy-FrayxelRuntime $cargoOutDir }
if(Test-Path $outputDir){
    Copy-FrayxelRuntime $outputDir
}
