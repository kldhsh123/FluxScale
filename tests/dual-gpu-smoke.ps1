param([string]$BuildFolder="FluxScale-win-x64")
$ErrorActionPreference="Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$form=[Windows.Forms.Form]::new()
$form.Text="FluxScale Dual GPU Test $PID"
$form.ClientSize=[Drawing.Size]::new(1280,1120)
$form.Show()
$p=[Diagnostics.Process]::new()
$p.StartInfo.FileName="$pwd\artifacts\$BuildFolder\fluxscale-engine.exe"
$p.StartInfo.UseShellExecute=$false
$p.StartInfo.RedirectStandardInput=$p.StartInfo.RedirectStandardOutput=$p.StartInfo.RedirectStandardError=$true
$p.StartInfo.CreateNoWindow=$true
function Ask($request){
    $p.StandardInput.WriteLine(($request|ConvertTo-Json -Compress))
    $line=$p.StandardOutput.ReadLineAsync()
    if(!$line.Wait(10000) -or !$line.Result){throw "Engine disconnected"}
    $reply=$line.Result|ConvertFrom-Json
    if(!$reply.ok){throw $reply.error.message}
    $reply.result
}
function Run-Case($job,$path,$retry,$allowOther=$false){
    $job.command='start';$job.hwnd="$($form.Handle)";$job.pid=$PID
    $job.fg=$true
    if(!$job.ContainsKey('fast')){$job.fast=$true}
    if(!$job.ContainsKey('static_hud')){$job.static_hud=$true}
    $job.independent=$true
    $null=Ask $job
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $i=0
    try{
        while($clock.Elapsed.TotalSeconds -lt 25){
            $i++
            $form.BackColor=[Drawing.Color]::FromArgb(255,($i*7)%255,100,($i*13)%255)
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 40
            if($i%6){continue}
            $v=Ask @{command='status'}
            if($v.state -eq 'error'){throw $v.message}
            if($v.state -ne 'running' -or $v.frames -lt 5){continue}
            if(!$allowOther -and $v.transfer_path -ne $path){return $null}
            if($v.gpu_fallback -ne $retry){throw "Unexpected fallback $($v.gpu_fallback)"}
            if($v.hdr -ne [bool]$job.hdr){throw "HDR changed during recovery"}
            return $v
        }
        throw "Timed out waiting for frames"
    } finally {$null=Ask @{command="stop"}}
}
try {
    $null=$p.Start()
    $errors=$p.StandardError.ReadToEndAsync()
    $null=$p.StandardOutput.ReadLine()
    $adapters=(Ask @{command='adapters'}).adapters
    $v=Run-Case @{model='flyhighfg2';fast=$false;internal=2;contrail='on';static_hud=$false;gpu_fallback=$false} WGC $false
    if(!$v){throw "Expected WGC for FlyHighFG2"}
    $v=Run-Case @{model='flyhighfg2s';fast=$true;internal=480;contrail='mouse';static_hud=$false;gpu_fallback=$false} WGC $false
    if(!$v){throw "Expected WGC for FlyHighFG2s"}
    Write-Output "FlyHighFG2 and FlyHighFG2s shader initialization: OK"
    if($adapters.Count -lt 2){Write-Output "SKIP: two distinct adapters are required";return}
    $passed=0
    foreach($card in $adapters){
        $v=Run-Case @{gpu=$card.id;capture_gpu=1;transfer=1;transfer_size=2;gpu_fallback=$false} CPU $false
        if(!$v){continue}
        $passed++
        if($v.height -ne [Math]::Min(1080,$v.raw_size[1])){throw "Pre-transfer size incorrect"}
        Write-Output "CPU: $($v.capture_gpu) -> $($v.gpu) · $($v.raw_size -join 'x') -> $($v.width)x$($v.height)"
        $v=Run-Case @{gpu=$card.id;capture_gpu=1;transfer=2;transfer_size=2;gpu_fallback=$false} D3D12 $false
        if(!$v){throw "Expected D3D12 on $($card.name)"}
        Write-Output "D3D12: $($v.frames) frames"
        $v=Run-Case @{gpu=$card.id;capture_gpu=1;transfer=2;transfer_size=2;hdr=$true;gpu_fallback=$false} D3D12 $false
        if(!$v){throw "Expected D3D12 HDR on $($card.name)"}
        Write-Output "D3D12 FP16: $($v.frames) frames"
    }
    if(!$passed){throw "No cross-adapter route was exercised"}
    $v=Run-Case @{gpu='ffff:ffff';gpu_fallback=$true} WGC $true
    if(!$v){throw "Missing adapter did not recover to WGC"}
    Write-Output "GPU fallback: $($v.gpu)"
} finally {
    if(!$p.HasExited){try {$null=Ask @{command='shutdown'}}catch{}}
    if($errors -and $errors.Wait(3000)){[Console]::Error.WriteLine($errors.Result)}
    $form.Dispose()
}
