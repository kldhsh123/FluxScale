param([switch]$Dxgi)
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class PointerProbe {
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
 [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls,string title);
 [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(long pt);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w,[Out] int[] r);
 [DllImport("user32.dll")] public static extern bool GetClipCursor([Out] int[] r);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
 [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr w,uint msg,IntPtr wp,IntPtr lp);
}
'@
$null=[PointerProbe]::SetThreadDpiAwarenessContext([IntPtr](-4))
function Bounds($window){
    $rect=[int[]]::new(4)
    if(![PointerProbe]::GetWindowRect($window,$rect)){throw 'Invalid window'}
    return $rect
}
function Clip-Bounds{
    $rect=[int[]]::new(4)
    if(![PointerProbe]::GetClipCursor($rect)){throw 'Missing clip'}
    return $rect -join ','
}
function Pump($n){
    for($i=0;$i -lt $n;$i++){
        $form.BackColor=[Drawing.Color]::FromArgb(20,40,(110+$i%120))
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 20
    }
}
function Ask($job){
    $p.StandardInput.WriteLine(($job|ConvertTo-Json -Compress))
    $line=$p.StandardOutput.ReadLineAsync()
    if(!$line.Wait(10000) -or !$line.Result){throw 'Disconnected'}
    $r=$line.Result|ConvertFrom-Json
    if(!$r.ok){throw $r.error.message}
    return $r.result
}
$original=[Windows.Forms.Cursor]::Position
$clip=Clip-Bounds
$form=[Windows.Forms.Form]::new()
$form.Text="FluxScale pointer probe $PID"
$form.FormBorderStyle='None'
$form.StartPosition='Manual'
$form.Bounds=[Drawing.Rectangle]::new(90,80,640,480)
$form.Cursor=[Windows.Forms.Cursors]::Cross
$form.Add_MouseDown({$script:click=$_.Location})
$form.Show()
$form.Activate()
$p=[Diagnostics.Process]::new()
$p.StartInfo.FileName="$pwd\artifacts\FluxScale-win-x64\fluxscale-engine.exe"
$p.StartInfo.UseShellExecute=$false
$p.StartInfo.RedirectStandardInput=$p.StartInfo.RedirectStandardOutput=$p.StartInfo.RedirectStandardError=$true
$p.StartInfo.CreateNoWindow=$true
try {
    $null=$p.Start()
    $errors=$p.StandardError.ReadToEndAsync()
    $null=$p.StandardOutput.ReadLine()
    [Windows.Forms.Cursor]::Position=$form.PointToScreen([Drawing.Point]::new(320,240))
    Pump 10
    $null=(New-Object -ComObject WScript.Shell).AppActivate($form.Text)
    $form.Activate()
    $form.BringToFront()
    $form.TopMost=$true
    Pump 4
    $pos=[Windows.Forms.Cursor]::Position
    if([PointerProbe]::WindowFromPoint(([long]$pos.Y -shl 32) -bor $pos.X) -ne $form.Handle){throw "Test window obscured"}
    [PointerProbe]::mouse_event(6,0,0,0,[UIntPtr]::Zero)
    Pump 5
    $form.TopMost=$false
    if([PointerProbe]::GetForegroundWindow() -ne $form.Handle){throw "Test window not active"}
    $null=Ask @{command='start';hwnd="$($form.Handle)";pid=$PID;full=$true;clip=$true;independent=$true;dxgi=$Dxgi.IsPresent;crop=@(1000,1000,9000,9000);filter=4}
    for($n=0;$n -lt 100;$n++){
        Pump 5
        $s=Ask @{command='status'}
        if($s.state -eq 'error'){throw $s.message}
        if($s.state -eq 'running' -and $s.cursor_mapped){break}
    }
    if(!$s.cursor_mapped){Write-Host "foreground" ([PointerProbe]::GetForegroundWindow()) "expected" $form.Handle;throw "No mapped cursor: $($s.state) draws=$($s.cursor_draws)"}
    $layer=[PointerProbe]::FindWindow('FluxScaleOutput','FluxScale Pointer')
    $out=Bounds ([PointerProbe]::FindWindow('FluxScaleOutput','FluxScale'))
    $w=$out[2]-$out[0];$h=$out[3]-$out[1]
    $k=[Math]::Min($w/512.0,$h/384.0)
    $hot=$form.Cursor.HotSpot
    $r=$form.Bounds
    $expected=@(($r.X+64),($r.Y+48),($r.Right-64),($r.Bottom-48)) -join ','
    if((Clip-Bounds) -ne $expected){throw "Clip $(Clip-Bounds) expected $expected"}
    foreach($pt in @(@(70,56),@(560,412),@(320,240),@(92,420),@(571,65))){
        $pos=$form.PointToScreen([Drawing.Point]::new($pt[0],$pt[1]))
        [Windows.Forms.Cursor]::Position=$pos
        Pump 8
        $actual=Bounds $layer
        $x=$out[0]+$w/2+($pt[0]+0.5-320)*$k
        $y=$out[1]+$h/2+($pt[1]+0.5-240)*$k
        if(![PointerProbe]::IsWindowVisible($layer) -or [Math]::Abs($actual[0]+$hot.X+0.5-$x) -gt 1 -or [Math]::Abs($actual[1]+$hot.Y+0.5-$y) -gt 1){throw "Hotspot mismatch at $pt mapped=$actual hot=$hot expected=$x,$y"}
        $hit=[PointerProbe]::WindowFromPoint(([long]$pos.Y -shl 32) -bor $pos.X)
        if($hit -ne $form.Handle){throw 'Overlay intercepted the hit'}
        # Send only to the isolated test window after OS hit testing.
        $client=$form.PointToClient([Windows.Forms.Cursor]::Position)
        $l=[IntPtr](($client.Y -shl 16) -bor $client.X)
        $null=[PointerProbe]::SendMessage($hit,513,[IntPtr]1,$l)
        $null=[PointerProbe]::SendMessage($hit,514,[IntPtr]0,$l)
        if($script:click.X -ne $pt[0] -or $script:click.Y -ne $pt[1]){throw 'Wrong client click'}
    }
    $other=[Windows.Forms.Form]::new()
    try {
        $other.Show()
        $other.Activate()
        Pump 15
        if((Clip-Bounds) -ne $clip -or [PointerProbe]::IsWindowVisible($layer)){throw 'Focus loss did not release cursor'}
    } finally { $other.Dispose() }
    $form.Activate()
    Pump 35
    if((Clip-Bounds) -ne $expected -or ![PointerProbe]::IsWindowVisible($layer)){throw 'Focus recovery failed'}
    $null=Ask @{command='toggle_pause'}
    Pump 15
    if((Clip-Bounds) -ne $clip -or [PointerProbe]::IsWindowVisible($layer)){throw 'Pause did not release cursor'}
    $null=Ask @{command='toggle_pause'}
    Pump 30
    if((Clip-Bounds) -ne $expected -or ![PointerProbe]::IsWindowVisible($layer)){throw 'Resume failed'}
    $null=Ask @{command='stop'}
    if((Clip-Bounds) -ne $clip){throw 'Clip not restored'}
    Write-Output "Passed $($s.capture_api) five cursor hit tests, crop, focus change, pause, resume, stop"
} finally {
    if(!$p.HasExited){try{$null=Ask @{command='shutdown'}}catch{}}
    $form.Dispose()
    [Windows.Forms.Cursor]::Position=$original
}
