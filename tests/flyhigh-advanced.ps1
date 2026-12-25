param([string]$BuildFolder='FluxScale-win-x64',[string]$Baseline,[switch]$Frayxel,[switch]$FxDx11,[switch]$SkipHdr,[ValidateSet('dx12','vulkan')][string]$Backend='dx12')
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$form=[Windows.Forms.Form]::new()
$form.Text="FluxScale motion test $PID"
$form.ClientSize=[Drawing.Size]::new(1280,720)
$form.BackColor=[Drawing.Color]::DarkBlue
$box=[Windows.Forms.Panel]::new()
$box.Size=[Drawing.Size]::new(160,120)
$box.Top=230
$box.BackColor=[Drawing.Color]::Orange
$form.Controls.Add($box)
$form.Show()
function Request-Engine($job){
    $p.StandardInput.WriteLine(($job|ConvertTo-Json -Compress))
    $line=$p.StandardOutput.ReadLineAsync()
    if(!$line.Wait(15000) -or !$line.Result){throw 'Engine disconnected'}
    $reply=$line.Result|ConvertFrom-Json
    if(!$reply.ok){throw $reply.error.message}
    $reply.result
}
function Test-Stream($folder,$label,$opts,$count=2){
    $p=[Diagnostics.Process]::new()
    $p.StartInfo.FileName="$pwd\artifacts\$folder\fluxscale-engine.exe"
    $p.StartInfo.UseShellExecute=$false
    $p.StartInfo.RedirectStandardInput=$p.StartInfo.RedirectStandardOutput=$p.StartInfo.RedirectStandardError=$true
    $p.StartInfo.CreateNoWindow=$true
    $null=$p.Start()
    $errors=$p.StandardError.ReadToEndAsync()
    try{
        $null=$p.StandardOutput.ReadLine()
        $form.Activate()
        $job=@{command='start';backend=$Backend;hwnd="$($form.Handle)";pid=$PID;model='flyhighfg2';fg=$true;internal=480;fast=$true;static_hud=$true;gpu_fallback=$false;target=120;scene=$false;nosync=$true}
        foreach($key in $opts.Keys){$job[$key]=$opts[$key]}
        $null=Request-Engine $job
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $samples=@()
        $last=-1
        while($clock.Elapsed.TotalSeconds -lt 75){
            $box.Left=[int](550+510*[Math]::Sin($clock.Elapsed.TotalSeconds*1.6))
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 30
            $s=Request-Engine @{command='status'}
            if($s.state -eq 'error'){throw $s.message}
            if($s.state -ne 'running' -or $last -eq $s.frames){continue}
            if($last -ge 0){$samples+=$s}
            $last=$s.frames
            if($samples.Count -ge $count){
                $producing=$s.generated -gt 0
                if($label -like 'HDR Pacer*'){$producing=$s.generated -gt ($samples[2].generated+1)}
                if($producing -or $samples.Count -ge 18){break}
            }
        }
        if($samples.Count -lt $count -or $s.output_fps -le 0){throw "$label failed to present"}
        $g=$s.generation
        Write-Host "$label $($s.gpu) $($s.width)x$($s.height) generated=$($s.generated) $($g|ConvertTo-Json -Compress)"
        if($job.pacer){Write-Host ($s.pacer|ConvertTo-Json -Compress)}
        if($s.generated -le 0){throw "$label did not interpolate"}
        if($label -like 'HDR Pacer*' -and $samples[-1].generated -le ($samples[2].generated+1)){throw 'Interpolation stopped'}
        if($Frayxel -and ($g.engine -ne 'frayxel' -or $g.model -ne $label -or $s.generated -le $samples[0].generated)){throw 'Frayxel stream mismatch or stalled'}
        if($Frayxel){
            $api=if($FxDx11){'dx11'}else{$Backend}
            if($g.api -ne $api -or $g.factor -ne $opts.factor -or $g.wide -ne [bool]$opts.fx_wide -or $g.pixel -ne [bool]$opts.fx_pixel -or $g.native_hdr -ne [bool]$opts.hdr -or $g.adaptive -ne [bool]$opts.adaptive -or $s.hdr -ne [bool]$opts.hdr){throw "Wrong Frayxel settings"}
        }
        if($opts.anchor -and $g.anchor -ne $opts.anchor){throw 'Anchor mode mismatch'}
        if($label -eq 'budget' -and !$g.warmup_pair_ms){throw 'Missing warm-up timing'}
        if($opts.crosswind -and (!$g.crosswind -or !$g.vernier)){throw 'Motion correction inactive'}
        if($opts.native_hdr -and !$g.native_hdr){throw 'Native HDR inactive'}
        if($opts.ladder -and $g.model -notin 'FlyHighFG2','FlyHighFG2s'){throw 'Unexpected ladder model'}
        if($opts.pacer -and !$s.pacer){throw 'Pacer inactive'}
        foreach($key in 'fps','output_fps','gpu_pair_ms','gpu_mid_ms','delay_ms','dedicated_mib'){
            $values=@($samples|ForEach-Object {$_.$key}|Where-Object {$null -ne $_}|Sort-Object)
            if($values.Count){Write-Host "$key $([math]::Round($values[[int][math]::Floor($values.Count/2)],3))"}
        }
    } finally {
        if(!$p.HasExited){try{$null=Request-Engine @{command='shutdown'}}catch{}}
        if($errors.Wait(5000) -and ($samples.Count -lt $count -or $s.generated -le 0)){[Console]::Error.WriteLine($errors.Result)}
        $p.Dispose()
    }
}
try {
    if($Frayxel){
        Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_wide=$true;factor=2}
        if($FxDx11){
            Test-Stream $BuildFolder 'Frayxel AI' @{fg_engine='frayxel';fx_dx11=$true;fx_ai=$true;factor=2}
            Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=$true;fx_pixel=$true;factor=2}
        }
        foreach($performance in $false,$true){
            $label=if($performance){'Frayxel Performance'}else{'Frayxel Standard'}
            foreach($factor in 2,3,4,5,6){
                Write-Host "Testing ${factor}x"
                Test-Stream $BuildFolder $label @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_performance=$performance;factor=$factor}
            }
        }
        Write-Host 'Testing Frayxel Balanced 2x & Adaptive 100 FPS'
        Test-Stream $BuildFolder 'Frayxel Balanced' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_balanced=$true;factor=2}
        Test-Stream $BuildFolder 'Frayxel Balanced' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_balanced=$true;adaptive=$true;target=100;factor=6}
        Write-Host 'Testing Frayxel Adaptive 100 FPS'
        Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;adaptive=$true;target=100;factor=6}
        Test-Stream $BuildFolder 'Frayxel Performance' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_performance=$true;adaptive=$true;target=120;factor=6}
        if(!$SkipHdr -and $Backend -eq 'dx12'){
            Write-Host 'Testing Frayxel HDR scRGB 2x/5x/6x/Adaptive'
            Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;hdr=$true;factor=2}
            Test-Stream $BuildFolder 'Frayxel Performance' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;fx_performance=$true;hdr=$true;factor=5}
            Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;hdr=$true;factor=6}
            Test-Stream $BuildFolder 'Frayxel Standard' @{fg_engine='frayxel';fx_dx11=[bool]$FxDx11;hdr=$true;adaptive=$true;target=120;factor=6}
        }
        return
    }
    if($Baseline){
        Test-Stream $Baseline 'baseline' @{} 7
        Test-Stream $BuildFolder 'current' @{} 7
    }
    Test-Stream $BuildFolder 'corrections' @{warmup=$true;crosswind=$true;vernier=$true;anchor='hold'}
    Test-Stream $BuildFolder 'ladder' @{ladder=$true;passes=3}
    Test-Stream $BuildFolder 'budget' @{ladder=$true;adaptive=$true;target=360;internal=800;scene=$true}
    Test-Stream $BuildFolder 'pacer' @{slice_pair=$true;pacer=$true;auto_spread=$true;half_fast=$true;even_source=$true;arrival=$true;warmup=$true}
    if(!$SkipHdr -and $Backend -eq 'dx12'){
        Test-Stream $BuildFolder 'HDR' @{hdr=$true;native_hdr=$true;warmup=$true;filter=4;scene=$true}
        $combined=@{hdr=$true;native_hdr=$true;scene=$true;pacer=$true;slice_pair=$true;crosswind=$true;vernier=$true}
        Test-Stream $BuildFolder 'HDR Pacer' $combined 7
        $combined.warmup=$true
        Test-Stream $BuildFolder 'HDR Pacer warmed' $combined 7
    }
} finally {$form.Dispose()}
