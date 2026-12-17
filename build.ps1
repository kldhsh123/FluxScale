param([switch]$Demo,[switch]$Test,[switch]$EngineOnly,[switch]$UIOnly,[switch]$StoreBuild)
$ErrorActionPreference="Stop"
Set-Location $PSScriptRoot
if(!$EngineOnly -or $Demo){ & "$PSScriptRoot\packaging\dxc.ps1" }
if(Test-Path .tools/cargo/bin/cargo.exe){
    $env:CARGO_HOME="$pwd\.tools\cargo"
    $env:RUSTUP_HOME="$pwd\.tools\rustup"
    $env:Path="$env:CARGO_HOME\bin;$env:Path"
}
if(Test-Path .tools/sdk/c){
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
    if(!(Get-Command link.exe -ErrorAction SilentlyContinue) -and (Test-Path .tools/sdk/c)){
        $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="rust-lld.exe"
        $vs=& "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
        $lib=Get-Item "$vs\VC\Tools\MSVC\*\lib\onecore\x64" | Select-Object -Last 1
        $env:LIB="$lib;$env:LIB"
    }
    if($env:FLUX_FORMAT -eq "1"){rustfmt --edition 2024 engine/main.rs examples/compare.rs}
    if($Demo){
        cargo build --locked --release --example compare
        if($LASTEXITCODE){exit 1}
        Copy-Item target/debug/dx*.dll target/release/examples
        & target/release/examples/compare.exe
        exit $LASTEXITCODE
    }
    if($Test){cargo test --release --locked; if($LASTEXITCODE){exit 1}}
    cargo build --locked --release
    if($LASTEXITCODE){exit 1}
}
if($EngineOnly -and (Test-Path artifacts/FluxScale-win-x64)){ Copy-Item target/release/fluxscale-engine.exe artifacts/FluxScale-win-x64 -Force }
$outputDir=if($StoreBuild){'artifacts/FluxScale-store-x64'}else{'artifacts/FluxScale-win-x64'}
if(!$EngineOnly){
    # Keep obsolete SDK files out of packages built over an older output directory.
    if(Test-Path "$outputDir/DirectML.dll"){
        Rename-Item -LiteralPath $outputDir -NewName "FluxScale-win-x64-backup-$([guid]::NewGuid())"
    }
    dotnet build ui -p:RestoreLockedMode=true -c Release -p:Platform=x64 -p:NuGetAudit=false -p:StoreBuild=$StoreBuild -o $outputDir
    if($LASTEXITCODE){exit 1}
}
if(!$EngineOnly){
    Copy-Item LICENSE-Scaling.txt $outputDir
    Copy-Item target/debug/dxcompiler.dll, target/debug/dxil.dll, target/debug/LICENSE-dxcompiler.txt, target/debug/LICENSE-dxil.txt $outputDir
    Copy-Item vendor/flyhigh/models $outputDir -Recurse -Force
    Copy-Item vendor/flyhigh/NOTICE, vendor/flyhigh/LICENSE $outputDir
}
