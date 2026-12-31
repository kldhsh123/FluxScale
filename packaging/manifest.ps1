param([ValidateSet('x64','arm64')][string]$Arch='x64')
# Only remove files shipped by this build. Keep user-created files and profiles.
$ErrorActionPreference='Stop'
$dir=Resolve-Path "$PSScriptRoot/../artifacts/FluxScale-win-$Arch"
$commands=foreach($item in Get-ChildItem $dir -Recurse -File -Exclude *.pdb){
    $relative=$item.FullName.Substring($dir.Path.Length+1).Replace('$','$$')
    'Delete "$INSTDIR\app\'+$relative+'"'
}
$commands+=foreach($item in Get-ChildItem $dir -Recurse -Directory | Sort-Object FullName -Descending){
    $relative=$item.FullName.Substring($dir.Path.Length+1).Replace('$','$$')
    'RMDir "$INSTDIR\app\'+$relative+'"'
}
$commands | Set-Content -Encoding Unicode "$PSScriptRoot/../artifacts/uninstall-files-$Arch.nsh"
