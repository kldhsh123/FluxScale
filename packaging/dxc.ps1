param(
    [ValidateSet('x64','arm64')][string]$Arch='x64',
    [switch]$NeedExe
)
# Pin the same Microsoft DXC archive and checksum as FlyHigh 0.22.0+.
$ErrorActionPreference="Stop"
$targetRoot = Join-Path $PSScriptRoot '..\target'
$dest = if ($Arch -eq 'arm64') { Join-Path $targetRoot 'dxc-arm64' } else { Join-Path $targetRoot 'debug' }
$zipCache = Join-Path $targetRoot 'dxc_2026_09_29.zip'
$zipSha = 'ad31b1fc8443175d204f77a611fdb3ef2ec42759bdc2f1167368de24a4a7e7f1'

$expected = if ($Arch -eq 'x64') {
    @{
        'dxcompiler.dll'='0689e2fee0a1c9df8662a59680469f24e2a3ad7ce6bbbcc9284f7a83172bfc59'
        'dxil.dll'='64be2368211d257a038a7d4ea6bb3e24c878eb8d588c7b8414fccf759b69c2ac'
    }
} else {
    @{}
}

function Test-PeMachine([string]$FilePath, [uint16]$Want) {
    if (!(Test-Path -LiteralPath $FilePath)) { return $false }
    $bytes = [IO.File]::ReadAllBytes($FilePath)
    if ($bytes.Length -lt 0x40) { return $false }
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($pe -lt 0 -or $pe + 6 -gt $bytes.Length) { return $false }
    return [BitConverter]::ToUInt16($bytes, $pe + 4) -eq $Want
}

function Test-CompilerFiles {
    $wantMachine = if ($Arch -eq 'arm64') { [uint16]0xAA64 } else { [uint16]0x8664 }
    foreach ($name in 'dxcompiler.dll','dxil.dll') {
        $file = Join-Path $dest $name
        if (!(Test-PeMachine $file $wantMachine)) { return $false }
        if ($expected.ContainsKey($name) -and (Get-FileHash -LiteralPath $file).Hash -ne $expected[$name]) { return $false }
    }
    if ($NeedExe -and !(Test-PeMachine (Join-Path $dest 'dxc.exe') $wantMachine)) { return $false }
    return (Test-Path "$dest\LICENSE-dxcompiler.txt") -and (Test-Path "$dest\LICENSE-dxil.txt")
}

if (!(Test-CompilerFiles)) {
    $null = New-Item -ItemType Directory -Force $dest
    if (!(Test-Path -LiteralPath $zipCache) -or (Get-FileHash -LiteralPath $zipCache).Hash -ne $zipSha) {
        Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.9.2609/dxc_2026_09_29.zip' -OutFile $zipCache
        if ((Get-FileHash -LiteralPath $zipCache).Hash -ne $zipSha) { throw 'DXC archive checksum mismatch' }
    }
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zipCache)
    try {
        $files = @{
            "bin/$Arch/dxcompiler.dll"='dxcompiler.dll'
            "bin/$Arch/dxil.dll"='dxil.dll'
            "bin/$Arch/dxc.exe"='dxc.exe'
            'LICENSE-LLVM.txt'='LICENSE-dxcompiler.txt'
            'LICENSE-MS.txt'='LICENSE-dxil.txt'
        }
        foreach ($entry in $archive.Entries) {
            $key = $entry.FullName.Replace('\','/')
            if ($files.ContainsKey($key)) {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $dest $files[$key]), $true)
            }
        }
    } finally { $archive.Dispose() }
    if (!(Test-CompilerFiles)) { throw "Missing or unexpected DXC files for $Arch" }
}
