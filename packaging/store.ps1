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
& "$root\build.ps1" -UIOnly -StoreBuild
if ($LASTEXITCODE) { throw 'Store UI build failed' }
$source = "$root\artifacts\FluxScale-store-x64"
$assembly = [IO.File]::ReadAllBytes("$source\FluxScale.dll")
if ([Text.Encoding]::ASCII.GetString($assembly).Contains('FindRelease') -or [Text.Encoding]::Unicode.GetString($assembly).Contains('api.github.com/repos/kldhsh123/FluxScale')) {
    throw 'Unexpected desktop updater in Store build'
}
if (![Text.Encoding]::ASCII.GetString($assembly).Contains('CheckStoreUpdates')) {
    throw 'Missing Microsoft Store updater in Store build'
}
$dest = "$root\artifacts\FluxScale-$version-x64.msix"
foreach ($name in 'FluxScale.exe','FluxScale.dll','fluxscale-engine.exe','models\WEIGHTS_LICENSE.md','models\rife-v4.22-lite\LICENSE-RIFE.txt','dxil.dll','frayxel_d3d12.dll','frayxel_gpu.dll','frayxel_vk.dll','LICENSE-Frayxel.txt','NOTICE-Frayxel.txt','dxcompiler.dll','LICENSE-FluxScale.txt','LICENSE-FluxScale-Models.txt','LICENSE-Scaling.txt','NOTICE','LICENSE') {
    if (!(Test-Path "$source\$name")) { throw "Missing $name. Run build.ps1 first." }
}
& "$PSScriptRoot/models.ps1" -Root "$source/models"
$work = New-Item -ItemType Directory -Path "$root\artifacts\msix-$([guid]::NewGuid())"
try {
    # Filter standalone updater strings in the temporary package mapping only.
    $updateKeys = 'autoUpdate','getUpdate','skipUpdate','ignored','invalidRelease','available','noInstaller','downloading','badHash','verified'
    $manifest.Save("$work\AppxManifest.xml")
    $map = @('[Files]', """$work\AppxManifest.xml"" ""AppxManifest.xml""")
    $map += Get-ChildItem $source -Recurse -File -Exclude *.pdb | ForEach-Object {
        $relative = $_.FullName.Substring($source.Length+1)
        $payload = $_.FullName
        if ($relative -like 'Languages\*.json') {
            $strings = Get-Content -LiteralPath $payload -Raw -Encoding UTF8 | ConvertFrom-Json
            foreach ($key in $updateKeys) { $strings.PSObject.Properties.Remove($key) }
            $payload = Join-Path $work $_.Name
            [IO.File]::WriteAllText($payload, ($strings | ConvertTo-Json -Compress), [Text.UTF8Encoding]::new($false))
        }
        """$payload"" ""$relative"""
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
