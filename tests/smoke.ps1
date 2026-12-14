param([switch]$Pointer,[switch]$Hdr,[int]$Filter=0,[switch]$Pacer,[switch]$Dxgi,[switch]$Resize,[switch]$Compare,[switch]$Multipliers,[switch]$Adaptive,[switch]$HD,[switch]$Restore,[switch]$QueueTest)
if($QueueTest){$HD=$true}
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
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class TestDpi { [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(System.Drawing.Point p); [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx); }'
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
$p.StartInfo.FileName="$pwd\artifacts\FluxScale-win-x64\fluxscale-engine.exe"
$p.StartInfo.UseShellExecute=$false
$p.StartInfo.RedirectStandardInput=$true
$p.StartInfo.RedirectStandardOutput=$true
$p.StartInfo.CreateNoWindow=$true
$p.StartInfo.RedirectStandardError=$true
$p.StartInfo.StandardOutputEncoding=[Text.Encoding]::UTF8
function Invoke-Engine($request){
    $p.StandardInput.WriteLine(($request|ConvertTo-Json -Compress))
    $line=$p.StandardOutput.ReadLineAsync()
    if(!$line.Wait(10000)){throw "timeout"}
    if(!$line.Result){throw "$($p.StandardError.ReadToEnd()) Exit $($p.ExitCode)"}
    $reply=$line.Result|ConvertFrom-Json
    if(!$reply.ok){throw $reply.error.message}
    $reply.result
}
try{
    $null=$p.Start()
    $p.StandardOutput.ReadLine()
    $target=(Invoke-Engine @{command='list_windows'}).windows|Where-Object hwnd -eq "$($form.Handle)"
    if(!$target){throw "window missing"}
    $full=!($Pointer -or $Hdr -or $Filter -or $Pacer -or $Dxgi -or $Resize -or $Restore -or $HD -or $Compare -or $Multipliers)
    $cases=if($Pointer -or $Hdr -or $Filter -or $Pacer -or $Dxgi -or $Resize -or $Restore){@($true)}elseif($HD){@($true,$true)}elseif($Compare -or $Multipliers){@($true,$true)}else{@($false,$true,$true)}
    $responsive=($HD -and !$QueueTest)
    $depths=@(1,2,2,1)
    $round=0
    if($QueueTest){$cases=@($true,$true,$true,$true)}
    foreach($fg in $cases){
        $depth=if($QueueTest){$depths[$round]}else{2}
        $round++
        $samples=@()
        $factor=if(!$Multipliers){2}elseif($responsive){4}else{3}
        Focus-TestWindow $form
        Invoke-Engine @{command='start';independent=$Pointer.IsPresent;cursor_scale=1.5;hdr=$Hdr.IsPresent;filter=$Filter;pacer=$Pacer.IsPresent;dxgi=$Dxgi.IsPresent;hwnd=$target.hwnd;pid=$PID;fg=$fg;sharp=($fg -and !$Multipliers);full=$full;fast=($full -or $HD);adaptive=($full -or $Adaptive);target=120;latency=$depth;queue=3;responsive=($responsive -and !$Multipliers);factor=$factor;nosync=($Multipliers -or $HD);nearest=$Multipliers.IsPresent}
        $clock=[Diagnostics.Stopwatch]::StartNew()
        for($i=0;$i -lt 700;$i++){
            $box.Left=[int](200+180*[Math]::Sin($i/18))
            [Windows.Forms.Application]::DoEvents()
            if($HD){
                while($clock.Elapsed.TotalMilliseconds -lt (($i+1)*1000/42)){[Threading.Thread]::Sleep(1)}
            }else{Start-Sleep -Milliseconds 30}
            if($i%10 -eq 0){
                $status=Invoke-Engine @{command='status'}
                if($status.state -eq "error"){throw $status.message}
                if($status.state -eq "paused"){Focus-TestWindow $form}
                if($QueueTest){
                    if($status.state -eq "running" -and $status.frames -gt 0 -and $status.frames -notin $samples.frames){
                        if($status.depth -ne $depth){throw "incorrect engine queue depth"}
                        $samples+=$status
                    }
                    if($samples.Count -ge 5){break}
                    continue
                }
                if(($Filter -or $Pacer) -and $status.frames -lt 90){continue}
                if(((!$Compare -and !$HD) -or $status.frames -gt 100) -and $status.frames -gt 12 -and (!$fg -or $status.generated -gt 5)){break}
            }
        }
        if($QueueTest){
            if($samples.Count -lt 5){throw "only $($samples.Count) samples, state $($status.state)"}
            $steady=$samples[1..4]
            $summary=[ordered]@{round=$round;depth=$depth}
            foreach($metric in @("fps","output_fps","delay_ms","surface_per_output_ms","surface_p95_ms","capture_ms")){
                $summary[$metric]=[Math]::Round(($steady|Measure-Object -Property $metric -Average).Average,2)
            }
            $summary|ConvertTo-Json -Compress
        }else{$status|ConvertTo-Json}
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
        if($i -ge 700){throw "no frames"}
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
            $x=if($full){[int]([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width/2)}else{500}
            $y=if($full){[int]([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height/2)}else{490}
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
                Focus-TestWindow $form
                for($j=0;$j -lt 100;$j++){
                    $box.Left=20+$j
                    [Windows.Forms.Application]::DoEvents()
                    Start-Sleep -Milliseconds 30
                    $result=Invoke-Engine @{command='status'}
                    if($result.state -eq 'running' -and $result.frames -gt $paused.frames){break}
                }
                if($j -eq 100){throw "resume failed: $($result.state) $($result.message)"}
                "Resumed from $($paused.frames) to $($result.frames) frames"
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
