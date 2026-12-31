param([string]$Tag, [switch]$PortableOnly, [ValidateSet('x64','arm64')][string]$Arch='x64', [switch]$SkipFrayxelVulkan)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
$version=([xml](Get-Content ui/FluxScale.csproj -Raw)).Project.PropertyGroup.Version
if($version -notmatch '^\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?$' -or ($Tag -and $Tag -ne "v$version")){
    throw "Expected release tag v$version"
}
if(!(Select-String -Path Cargo.toml -SimpleMatch "version = `"$version`"")){throw 'Rust and UI versions differ'}
$dir=Resolve-Path "artifacts/FluxScale-win-$Arch"
$required = [Collections.Generic.List[string]]@(
    'FluxScale.exe','fluxscale-engine.exe','Assets/FluxScale.ico','Languages/en-US.json','Languages/zh-CN.json',
    'frayxel_d3d12.dll','frayxel_gpu.dll','LICENSE-Frayxel.txt','NOTICE-Frayxel.txt',
    'models/rife-v4.22-lite/LICENSE-RIFE.txt','dxcompiler.dll','dxil.dll','NOTICE','LICENSE',
    'LICENSE-FluxScale.txt','LICENSE-FluxScale-Models.txt','LICENSE-Scaling.txt','LICENSE-dxil.txt','LICENSE-dxcompiler.txt',
    'models/WEIGHTS_LICENSE.md','models/flyhighfg.json','models/graph.json','models/models.json'
)
if(!$SkipFrayxelVulkan){ $required.Add('frayxel_vk.dll') }
foreach($file in $required){
    if(!(Test-Path "$dir/$file")){throw "Missing release file $file"}
}
& "$PSScriptRoot/models.ps1" -Root "$dir/models"
$prefix = if($Arch -eq 'arm64'){"artifacts/FluxScale-$version-arm64"}else{"artifacts/FluxScale-$version"}
$assets=@("$prefix-Portable.zip")
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$stream=[IO.File]::Create("$pwd/$prefix-Portable.zip")
try{
    $zip=[IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create)
    try{
        foreach($file in Get-ChildItem $dir -File -Recurse -Exclude *.pdb){
            $name=$file.FullName.Substring($dir.Path.Length+1).Replace('\','/')
            $null=[IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$file.FullName,"FluxScale/$name")
        }
    } finally {$zip.Dispose()}
} finally {$stream.Dispose()}
if(!$PortableOnly){
    & "$PSScriptRoot\manifest.ps1" -Arch $Arch
    $compiler=Get-Command makensis.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
    if(!$compiler){
        $compiler=@("${env:ProgramFiles(x86)}\NSIS\makensis.exe","${env:ProgramFiles}\NSIS\makensis.exe") |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    }
    if(!$compiler){throw 'NSIS (makensis.exe) not found. Install NSIS (winget install -e --id NSIS.NSIS) or pass -PortableOnly.'}
    & $compiler /V2 "/DVERSION=$version" "/DARCH=$Arch" packaging/setup.nsi
    if($LASTEXITCODE){throw 'Installer compilation failed'}
    $assets+="$prefix-Setup.exe"
}
$lines=$assets | ForEach-Object { $h=Get-FileHash $_; $h.Hash.ToLower()+'  '+(Split-Path $_ -Leaf) }
[IO.File]::WriteAllText("$pwd/$prefix-SHA256SUMS.txt",($lines -join "`n")+"`n",[Text.Encoding]::ASCII)
