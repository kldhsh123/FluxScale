# Pin the same Microsoft DXC archive and checksum as FlyHigh 0.22.0.
$ErrorActionPreference="Stop"
$dest=Join-Path $PSScriptRoot '..\target\debug'
$expected=@{
    'dxcompiler.dll'='0689e2fee0a1c9df8662a59680469f24e2a3ad7ce6bbbcc9284f7a83172bfc59'
    'dxil.dll'='64be2368211d257a038a7d4ea6bb3e24c878eb8d588c7b8414fccf759b69c2ac'
}
function Test-CompilerFiles {
    foreach($name in $expected.Keys){
        $file=Join-Path $dest $name
        if(!(Test-Path $file) -or (Get-FileHash $file).Hash -ne $expected[$name]){return $false}
    }
    return (Test-Path "$dest\LICENSE-dxcompiler.txt") -and (Test-Path "$dest\LICENSE-dxil.txt")
}
if(!(Test-CompilerFiles)){
    $null=New-Item -ItemType Directory -Force $dest
    $zip=Join-Path $dest 'dxc.zip'
    Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/microsoft/DirectXShaderCompiler/releases/download/v1.9.2609/dxc_2026_09_29.zip' -OutFile $zip
    if((Get-FileHash $zip).Hash -ne 'ad31b1fc8443175d204f77a611fdb3ef2ec42759bdc2f1167368de24a4a7e7f1'){throw 'DXC archive checksum mismatch'}
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive=[IO.Compression.ZipFile]::OpenRead($zip)
    try{
        $files=@{'bin/x64/dxcompiler.dll'='dxcompiler.dll';'bin/x64/dxil.dll'='dxil.dll';'LICENSE-LLVM.txt'='LICENSE-dxcompiler.txt';'LICENSE-MS.txt'='LICENSE-dxil.txt'}
        foreach($entry in $archive.Entries){
            $key=$entry.FullName.Replace('\','/')
            if($files.ContainsKey($key)){
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,(Join-Path $dest $files[$key]),$true)
            }
        }
    }finally{$archive.Dispose()}
    if(!(Test-CompilerFiles)){throw 'Missing or unexpected DXC files'}
}
