param([string]$MakeAppx)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (!$MakeAppx) {
    $MakeAppx = Get-ChildItem -Path @(
        "$root\.tools\nuget\microsoft.windows.sdk.buildtools\*\bin\*\x64\makeappx.exe",
        "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe",
        "$env:USERPROFILE\.nuget\packages\microsoft.windows.sdk.buildtools\*\bin\*\x64\makeappx.exe"
    ) -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
}
if (!$MakeAppx) { throw 'Install Windows SDK or specify -MakeAppx.' }
$version = ([xml](Get-Content "$root\ui\FluxScale.csproj" -Raw)).Project.PropertyGroup.Version
if ($version -notmatch '^(\d+\.\d+\.\d+)(?:-[\w.-]+)?$') { throw 'Invalid version' }
$manifest = [xml](Get-Content "$PSScriptRoot\store\AppxManifest.xml" -Raw)
$manifest.Package.Identity.Version = "$($Matches[1]).0"
$source = "$root\artifacts\FluxScale-win-x64"
$dest = "$root\artifacts\FluxScale-$version-x64.msix"
foreach ($name in 'FluxScale.exe','FluxScale.dll','fluxscale-engine.exe','models\WEIGHTS_LICENSE.md','dxil.dll','dxcompiler.dll','LICENSE-FluxScale.txt','LICENSE-Scaling.txt','NOTICE','LICENSE') {
    if (!(Test-Path "$source\$name")) { throw "Missing $name. Run build.ps1 first." }
}
if ((Get-FileHash "$source\models\flyhighfg.bin").Hash -ne '7580818cad626fb862fbb16f883fd20f9fc1abaa36b866d182f2e70085738de6') { throw 'Model checksum mismatch' }
$work = New-Item -ItemType Directory -Path "$root\artifacts\msix-$([guid]::NewGuid())"
try {
    $manifest.Save("$work\AppxManifest.xml")
    $map = @('[Files]', """$work\AppxManifest.xml"" ""AppxManifest.xml""")
    $map += Get-ChildItem $source -Recurse -File -Exclude *.pdb | ForEach-Object {
        $relative = $_.FullName.Substring($source.Length+1)
        """$($_.FullName)"" ""$relative"""
    }
    $map += Get-ChildItem "$PSScriptRoot\store\Logo*.png" | ForEach-Object {
        """$($_.FullName)"" ""Store\$($_.Name)"""
    }
    Set-Content "$work\files.txt" $map -Encoding Unicode
    & $MakeAppx pack /o /f "$work\files.txt" /p "$work\store.msix"
    if ($LASTEXITCODE) { throw 'MSIX packaging failed' }
    Move-Item "$work\store.msix" $dest -Force
    Get-FileHash $dest
} finally {
    Remove-Item -LiteralPath $work.FullName -Recurse -Force
}
