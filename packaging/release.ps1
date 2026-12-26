param([string]$Tag, [switch]$PortableOnly)
$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot\.."
$version=([xml](Get-Content ui/FluxScale.csproj -Raw)).Project.PropertyGroup.Version
if($version -notmatch '^\d+\.\d+\.\d+(-[a-zA-Z0-9.-]+)?$' -or ($Tag -and $Tag -ne "v$version")){
    throw "Expected release tag v$version"
}
if(!(Select-String -Path Cargo.toml -SimpleMatch "version = `"$version`"")){throw 'Rust and UI versions differ'}
$dir=Resolve-Path 'artifacts/FluxScale-win-x64'
foreach($file in @('FluxScale.exe','fluxscale-engine.exe','Assets/FluxScale.ico','Languages/en-US.json','Languages/zh-CN.json','frayxel_d3d12.dll','frayxel_gpu.dll','frayxel_vk.dll','LICENSE-Frayxel.txt','NOTICE-Frayxel.txt','models/rife-v4.22-lite/LICENSE-RIFE.txt','dxcompiler.dll','dxil.dll','NOTICE','LICENSE','LICENSE-FluxScale.txt','LICENSE-FluxScale-Models.txt','LICENSE-Scaling.txt','LICENSE-dxil.txt','LICENSE-dxcompiler.txt','models/WEIGHTS_LICENSE.md','models/flyhighfg.json','models/graph.json','models/models.json')){
    if(!(Test-Path "$dir/$file")){throw "Missing release file $file"}
}
& "$PSScriptRoot/models.ps1" -Root "$dir/models"
$prefix="artifacts/FluxScale-$version"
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
    & "$PSScriptRoot\manifest.ps1"
    $compiler=Get-Command makensis.exe -ErrorAction SilentlyContinue
    if(!$compiler){$compiler="${env:ProgramFiles(x86)}\NSIS\makensis.exe"}
    & $compiler /V2 "/DVERSION=$version" packaging/setup.nsi
    if($LASTEXITCODE){throw 'Installer compilation failed'}
    $assets+="$prefix-Setup.exe"
}
$lines=$assets | ForEach-Object { $h=Get-FileHash $_; $h.Hash.ToLower()+'  '+(Split-Path $_ -Leaf) }
[IO.File]::WriteAllText("$pwd/$prefix-SHA256SUMS.txt",($lines -join "`n")+"`n",[Text.Encoding]::ASCII)
