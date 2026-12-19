param([string]$BuildFolder='FluxScale-win-x64',[switch]$PipelineTest,[switch]$ModelTest,[ValidateRange(1,3)][int]$PipelineDepth=1,[ValidateSet("FlyHighFG","FlyHighFG2","FlyHighFG2s")][string]$Model="FlyHighFG",
    [ValidateRange(0,86400)][int]$SoakSeconds=0,[switch]$LongRun,[switch]$Features,[int]$Internal=0,[switch]$Middles,[switch]$NoPin,[ValidateSet("fh_v1","soft","decisive")][string]$Blend="fh_v1",
    [ValidateSet("mouse","on","off")][string]$Contrail="mouse",[ValidateSet("dx12","vulkan")][string]$Backend="dx12",[switch]$Autotune,[switch]$Pointer,[switch]$Hdr,[int]$Filter=0,[switch]$Pacer,[switch]$Dxgi,[switch]$Resize,[switch]$Compare,[switch]$Multipliers,[switch]$Adaptive,[switch]$HD,[switch]$Restore,[switch]$QueueTest)
if($ModelTest){$PipelineTest=$true}
if($SoakSeconds){$HD=$true}
if($LongRun){$Features=$true;$HD=$true}
if($QueueTest -or $PipelineTest){$HD=$true}
$ErrorActionPreference="Stop"
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
function Focus-TestWindow($window){
    $window.Activate()
    $window.BringToFront()
    $window.Select()
    $null=(New-Object -ComObject WScript.Shell).AppActivate($window.Text)
    [Windows.Forms.Application]::DoEvents()
}
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName System.Windows.Forms
$drawingRefs=if($PSVersionTable.PSEdition -eq 'Core'){@('System.Drawing.Primitives')}else{@('System.Drawing')}
Add-Type -ReferencedAssemblies $drawingRefs -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class TestDpi { [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(System.Drawing.Point p); [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx); }'
$null=[TestDpi]::SetThreadDpiAwarenessContext([IntPtr](-4))
$form=New-Object Windows.Forms.Form
$form.Text="FluxScale Test Pattern"
$form.ClientSize=New-Object Drawing.Size(480,270)
if($HD){
    $form.FormBorderStyle='None'
    $form.ClientSize=New-Object Drawing.Size(1920,1080)
}
$form.BackColor=[Drawing.Color]::DarkBlue
$box=New-Object Windows.Forms.Panel
$box.BackColor=[Drawing.Color]::Orange
$box.Size=New-Object Drawing.Size(64,64)
$box.Top=90
$form.Controls.Add($box)
if($Dxgi){$form.StartPosition="CenterScreen";$form.TopMost=$true}
if($Pointer){$form.StartPosition="Manual";$form.FormBorderStyle="None";$form.TopMost=$true;$form.Location=[Drawing.Point]::new([Windows.Forms.Cursor]::Position.X-180,[Windows.Forms.Cursor]::Position.Y-150)}
$form.Show()
$p=New-Object Diagnostics.Process
$p.StartInfo.FileName="$pwd\artifacts\$BuildFolder\fluxscale-engine.exe"
$p.StartInfo.UseShellExecute=$false
$p.StartInfo.RedirectStandardInput=$true
$p.StartInfo.RedirectStandardOutput=$true
$p.StartInfo.CreateNoWindow=$true
$p.StartInfo.RedirectStandardError=$true
$p.StartInfo.StandardOutputEncoding=[Text.Encoding]::UTF8
function Invoke-Engine($request){
    if($Features -and $request.command -eq 'start'){
        $request.regions=, @(0,0,1300,1000)
        $request.smart=$true
        $request.linear=$false
        $request.fast_render=$true
        $request.repair=1
        $request.follow_refresh=$true
        $request.scene=$true
    }
    $p.StandardInput.WriteLine(($request|ConvertTo-Json -Depth 6 -Compress))
    $line=$p.StandardOutput.ReadLineAsync()
    if(!$line.Wait(10000)){throw "timeout"}
    if(!$line.Result){throw "$($engineErrors.Result) Exit $($p.ExitCode)"}
    $reply=$line.Result|ConvertFrom-Json
    if(!$reply.ok){throw $reply.error.message}
    $reply.result
}
try{
    $null=$p.Start()
    $engineErrors=$p.StandardError.ReadToEndAsync()
    $p.StandardOutput.ReadLine()
    $target=(Invoke-Engine @{command='list_windows'}).windows|Where-Object hwnd -eq "$($form.Handle)"
    if(!$target){throw "window missing"}
    $full=!($Pointer -or $Hdr -or $Filter -or $Pacer -or $Dxgi -or $Resize -or $Restore -or $HD -or $Compare -or $Multipliers)
    $cases=if($LongRun){@($true)}elseif($Pointer -or $Hdr -or $Filter -or $Pacer -or $Dxgi -or $Resize -or $Restore){@($true)}elseif($HD){@($true,$true)}elseif($Compare -or $Multipliers){@($true,$true)}else{@($false,$true,$true)}
    if($SoakSeconds){$cases=@($true);$memory=@();$lastSample=-1}
    $responsive=($HD -and !$QueueTest)
    $depths=@(1,2,2,1)
    $sourceRate=if($ModelTest){60}else{42}
    $round=0
    if($QueueTest){$cases=@($true,$true,$true,$true)}
    if($PipelineTest){$cases=@($false,$false,$true,$true)}
    if($ModelTest){$cases=@($true,$true,$true)}
    foreach($fg in $cases){
        $depth=if($PipelineTest){$PipelineDepth}elseif($QueueTest){$depths[$round]}else{2}
        $round++
        if($ModelTest){$Model=@("FlyHighFG","FlyHighFG2","FlyHighFG2s")[$round-1]}
        $samples=@()
        $factor=if(!$Multipliers){2}elseif($responsive){4}else{3}
        Focus-TestWindow $form
        Invoke-Engine @{command='start';backend=$Backend;autotune=$Autotune.IsPresent;capture_only=(!$ModelTest -and $PipelineTest -and $round -eq 1);scene=($ModelTest -or !$PipelineTest -or $round -eq 4);model=$Model.ToLowerInvariant();internal=$Internal;pin=(!$NoPin);warp=$Middles.IsPresent;middles=$Middles.IsPresent;blend=$Blend;contrail=$Contrail;independent=$Pointer.IsPresent;cursor_scale=1.5;hdr=$Hdr.IsPresent;filter=$Filter;pacer=$Pacer.IsPresent;dxgi=$Dxgi.IsPresent;hwnd=$target.hwnd;pid=$PID;fg=$fg;sharp=($fg -and !$Multipliers);full=$full;fast=($full -or $HD);adaptive=($full -or $Adaptive);target=120;latency=$depth;queue=3;responsive=($responsive -and !$Multipliers);factor=$factor;nosync=($Multipliers -or $HD);nearest=$Multipliers.IsPresent}
        # Allow first-run GPU kernel autotuning to finish before measuring frames.
        $boot=[Diagnostics.Stopwatch]::StartNew()
        while($boot.Elapsed.TotalSeconds -lt 60){
            $status=Invoke-Engine @{command='status'}
            if($status.state -eq "error"){throw $status.message}
            if($status.state -ne "starting"){break}
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
        }
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $iterations=if($SoakSeconds){($SoakSeconds+15)*60}elseif($LongRun -or $PipelineTest){1600}else{700}
        for($i=0;$i -lt $iterations;$i++){
            if($Features -and $i%60 -eq 20){$form.BackColor=[Drawing.Color]::Yellow}
            if($Features -and $i%60 -eq 32){$form.BackColor=[Drawing.Color]::DarkBlue}
            $box.Left=[int](200+180*[Math]::Sin($i/18))
            [Windows.Forms.Application]::DoEvents()
            if($HD){
                while($clock.Elapsed.TotalMilliseconds -lt (($i+1)*1000/$sourceRate)){[Threading.Thread]::Sleep(1)}
            }else{Start-Sleep -Milliseconds 30}
            if($i%10 -eq 0){
                $status=Invoke-Engine @{command='status'}
                if($status.state -eq "error"){throw $status.message}
                if($status.state -eq "paused"){Focus-TestWindow $form}
                if($SoakSeconds){
                    if($status.state -eq "running" -and $status.frames -ne $lastSample -and $null -ne $status.memory_mib -and $clock.Elapsed.TotalSeconds -ge 5){
                        $lastSample=$status.frames
                        $memory+=[double]$status.memory_mib
                    }
                    if($clock.Elapsed.TotalSeconds -lt $SoakSeconds+5){continue}
                    if($memory.Count -lt 6){throw "Insufficient memory samples"}
                    $n=[Math]::Min(30,[int]($memory.Count/3))
                    $startMiB=($memory|Select-Object -First $n|Measure-Object -Average).Average
                    $endMiB=($memory|Select-Object -Last $n|Measure-Object -Average).Average
                    Write-Output "GPU memory MiB early=$startMiB late=$endMiB samples=$($memory.Count)"
                    if($endMiB-$startMiB -gt 64){throw "GPU memory grew by more than 64 MiB"}
                    break
                }
                if($QueueTest -or $PipelineTest){
                    if($status.state -eq "running" -and $status.frames -gt 0 -and $status.frames -notin $samples.frames){
                        if($status.depth -ne $depth){throw "incorrect engine queue depth"}
                        $samples+=$status
                    }
                    if($samples.Count -ge 5){break}
                    continue
                }
                if($LongRun -and $clock.Elapsed.TotalSeconds -lt 23){continue}
                if($Features -and ($status.frames -lt 180 -or $form.BackColor -eq [Drawing.Color]::Yellow)){continue}
                if(($Filter -or $Pacer) -and $status.frames -lt 90){continue}
                if(((!$Compare -and !$HD) -or $status.frames -gt 100) -and $status.frames -gt 12 -and (!$fg -or $status.generated -gt 5)){break}
            }
        }
        if($QueueTest -or $PipelineTest){
            if($samples.Count -lt 5){throw "only $($samples.Count) samples, state $($status.state)"}
            $steady=$samples[1..4]
            $summary=[ordered]@{round=$round;depth=$depth}
            if($ModelTest){
                $summary.stage=$Model
                if($status.generation.model -cne $Model){throw "Wrong model"}
                foreach($sample in $steady){
                    $total=($sample.bypass_reasons.PSObject.Properties.Value | Measure-Object -Sum).Sum
                    if($total -ne $sample.bypassed){throw "Incorrect bypass count"}
                }
            }elseif($PipelineTest){
                $summary.stage=@("capture","display","generation","generation+scene")[$round-1]
                if($round -eq 1 -and $status.output_fps -ne 0){throw "Capture-only presented frames"}
                if($round -eq 2 -and $status.output_fps -le 0){throw "No display output"}
            }
            foreach($metric in @("generation_rate","bypassed","fps","output_fps","delay_ms","surface_per_output_ms","surface_p95_ms","capture_ms","gpu_copy_ms","adapter_busy","dedicated_mib","capacity_mib","scene_wait_ms","scene_missed","overload")){
                $valid=@($steady | Where-Object { $null -ne $_.$metric })
                $summary[$metric]=if($valid.Count){[Math]::Round(($valid|Measure-Object -Property $metric -Average).Average,2)}else{$null}
            }
            $summary|ConvertTo-Json -Compress
            if($PipelineTest){
                if($status.fps -le 0 -or ($fg -and $status.generated -eq 0)){throw "Pipeline stalled"}
                Invoke-Engine @{command='stop'}
                continue
            }
        }else{$status|ConvertTo-Json}
        if($Features -and ($status.regions -ne 1 -or $status.cuts -le 0 -or !$status.generation.fast_render -or $status.generation.linear -or $status.generation.repair -ne 1 -or !$status.low_fps -or !$status.gpu_pair_ms -or $status.target_fps -ne $status.monitor_hz)){throw "Feature test failed"}
        if($fg -and ($status.generation.model -cne $Model -or $status.generation.height -le 0)){throw "Wrong model or missing internal resolution"}
        if($fg -and $HD -and $Internal -gt 1 -and $status.generation.height -ne $Internal){throw "Internal resolution mismatch"}
        if($fg -and $NoPin -and $status.generation.pin){throw "Unexpected HUD pinning"}
        if($fg -and $Contrail -eq "off" -and $status.generation.contrail){throw "Unexpected trajectory prediction"}
        if($Pacer -and (!$status.pacer -or $status.pacer.delay_ms -gt 35 -or $status.pacer.submitted -le $status.generated -or $status.generated -lt 1)){throw "Pacer low latency scheduling failed"}
        if($Pointer -and $status.cursor_draws -lt 1){throw "Independent pointer missing"}
        if($Hdr -and !$status.hdr){throw "HDR path inactive"}
        if($Filter -and $status.filter -ne $Filter){throw "Incorrect scale filter"}
        if($Multipliers -and $status.generated -le ($status.frames-1)*($factor-2)){throw "missing extra phases"}
        if($full){
            $pt=$form.PointToScreen([Drawing.Point]::new(35,35))
            if([TestDpi]::WindowFromPoint($pt) -ne $form.Handle){throw "overlay intercepts input"}
            "Hit test passed"
        }
        if($Dxgi -and $status.state -eq "paused"){throw "Synthetic source did not receive foreground focus"}
        if(!$full){
            Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
            $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty,$p.Id)
            $preview=[Windows.Automation.AutomationElement]::RootElement.FindFirst([Windows.Automation.TreeScope]::Children,$condition)
            $title=$preview.Current.Name
            if($title -notmatch "([0-9]+) FPS.*?([0-9]+) FPS" -or [int]$Matches[2] -le [int]$Matches[1]){throw "invalid FPS title $title"}
            $title
        }
        if($i -ge $iterations){throw "no frames"}
        if($Dxgi){
            if($status.capture_api -ne "DXGI" -or $status.width -ne $form.ClientSize.Width){throw "DXGI crop mismatch"}
            # Excluded windows are invisible to CopyFromScreen too.
            Invoke-Engine @{command='stop'}
            continue
        }
        # Sample only the synthetic preview's interior. The background is dark blue.
        $bmp=New-Object Drawing.Bitmap(1,1)
        $g=[Drawing.Graphics]::FromImage($bmp)
        try{
            $x=if($full){[int]([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2)}else{[int]($preview.Current.BoundingRectangle.Left+$preview.Current.BoundingRectangle.Width/2)}
            $y=if($full){[int]([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height/2)}else{[int]($preview.Current.BoundingRectangle.Top+$preview.Current.BoundingRectangle.Height/2)}
            if(!$full){
                $bounds=$preview.Current.BoundingRectangle
                $visible=$false
                foreach($row in @(0.5,0.65,0.75)){
                    foreach($col in @(0.5,0.25,0.75)){
                        $x=[int]($bounds.Left+$bounds.Width*$col)
                        $y=[int]($bounds.Top+$bounds.Height*$row)
                        if([TestDpi]::WindowFromPoint([Drawing.Point]::new($x,$y)).ToInt64() -eq $preview.Current.NativeWindowHandle){$visible=$true;break}
                    }
                    if($visible){break}
                }
                if(!$visible){throw "Preview obscured during pixel check"}
            }
            $g.CopyFromScreen($x,$y,0,0,$bmp.Size)
            $c=$bmp.GetPixel(0,0)
            if($c.B -lt 95 -or $c.R -gt 55 -or $c.G -gt 55){throw "preview pixel mismatch $c"}
            "Blue test pixel verified $c"
        }finally{$g.Dispose();$bmp.Dispose()}
        if($Resize){
            $form.ClientSize=New-Object Drawing.Size(640,360)
            for($j=0;$j -lt 400;$j++){
                $box.Left=20+($j%200)
                [Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 35
                $next=Invoke-Engine @{command='status'}
                if($next.state -eq "error"){throw $next.message}
                if($next.state -eq 'running' -and $next.width -gt $status.width -and $next.generated -gt 0){break}
            }
            if($j -eq 400){throw "resize failed"}
            "Resized from $($status.width) to $($next.width) with $($next.generated) generated frames"
        }
        if($full -or $Restore){
            $other=New-Object Windows.Forms.Form
            $other.Text="FluxScale Other $PID"
            try{
                $other.Show()
                Focus-TestWindow $other
                if($Restore){$form.WindowState="Minimized"}
                [Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 450
                $paused=Invoke-Engine @{command='status'}
                if($paused.state -ne 'paused'){throw "pause failed: $($paused.state)"}
                if($fg){
                    $form.WindowState='Minimized'
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Seconds 11
                    if((Invoke-Engine @{command='status'}).state -ne 'paused'){throw "timeout during pause"}
                    $form.WindowState='Normal'
                    [Windows.Forms.Application]::DoEvents()
                }
                # Return focus within the test process without competing with its second form.
                $other.Hide()
                [Windows.Forms.Application]::DoEvents()
                Focus-TestWindow $form
                for($j=0;$j -lt 100;$j++){
                    if($full -and $j % 10 -eq 9 -and [TestDpi]::GetForegroundWindow() -ne $form.Handle){
                        "Test window lost foreground, retrying activation"
                        Focus-TestWindow $form
                    }
                    $box.Left=20+$j
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 30
                    $result=Invoke-Engine @{command='status'}
                    if($result.state -eq 'running' -and $result.frames -gt $paused.frames){break}
                }
                if($j -eq 100 -and $full -and [TestDpi]::GetForegroundWindow() -ne $form.Handle){throw "Test window did not regain foreground"}
                if($j -eq 100){throw "resume failed: $($result.state) $($result.message)"}
                "Resumed from $($paused.frames) to $($result.frames) frames"
                $other.Show()
                Focus-TestWindow $other
                if($Restore){$form.WindowState="Minimized"}
                [Windows.Forms.Application]::DoEvents()
                Start-Sleep -Milliseconds 300
                if((Invoke-Engine @{command='status'}).state -ne 'paused'){throw "second pause failed"}
                if((Invoke-Engine @{command='stop'}).state -ne 'idle'){throw "stop while paused failed"}
            }finally{$other.Dispose()}
        }
        Invoke-Engine @{command='stop'}
        if($HD -or $Compare -or $Multipliers){$responsive=!$QueueTest}else{$full=!$fg}
    }
    Invoke-Engine @{command='shutdown'}
}finally{
    $form.Dispose()
    if(!$p.HasExited -and !$p.WaitForExit(2000)){$p.Kill()}
}
