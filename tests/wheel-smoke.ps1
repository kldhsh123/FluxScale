param([string]$BuildFolder="FluxScale-win-x64",[switch]$Dxgi,[switch]$Full)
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
 [DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls,IntPtr title);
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
$form.Add_MouseWheel({$script:wheel+=$_.Delta})
function Test-Wheel($stage){
    $pos=[Windows.Forms.Cursor]::Position
    $hit=[PointerProbe]::WindowFromPoint(([long]$pos.Y -shl 32) -bor $pos.X)
    if($hit -ne $form.Handle -and $hit -ne $out -or ([PointerProbe]::GetForegroundWindow() -notin @($form.Handle,$out))){throw "$stage hit=$hit expected=$($form.Handle) focus=$([PointerProbe]::GetForegroundWindow())"}
    if($stage -eq 'overlay' -and !$Full -and $hit -ne $out){throw "Preview not hit"}
    $script:wheel=0
    [PointerProbe]::mouse_event(2048,0,0,120,[UIntPtr]::Zero)
    Pump 10
    Write-Output "$stage wheel=$script:wheel"
    if($script:wheel -ne 120){throw "$stage wheel lost or duplicated"}
    [PointerProbe]::mouse_event(2048,0,0,4294967176,[UIntPtr]::Zero)
    Pump 10
    if($script:wheel -ne 0){throw "$stage reverse wheel lost or duplicated"}
}
$form.Show()
$form.Activate()
$p=[Diagnostics.Process]::new()
$p.StartInfo.FileName="$pwd\artifacts\$BuildFolder\fluxscale-engine.exe"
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
    $form.TopMost=$true; Pump 5; Test-Wheel "before"; $form.TopMost=$false
    $null=Ask @{command='start';fg=$true;fast=$true;fg_engine='fluxscale';model='fsfg-base';hwnd="$($form.Handle)";pid=$PID;full=$Full.IsPresent;clip=$Full.IsPresent;independent=$Full.IsPresent;dxgi=$Dxgi.IsPresent;crop=@(1000,1000,9000,9000);filter=4}
    for($n=0;$n -lt 100;$n++){
        Pump 5
        $s=Ask @{command='status'}
        if($s.state -eq 'error'){throw $s.message}
        if($s.state -eq 'running' -and $s.frames -gt 4){break}
    }
    if($s.frames -le 4){Write-Host "foreground" ([PointerProbe]::GetForegroundWindow()) "expected" $form.Handle;throw "No mapped cursor: $($s.state) draws=$($s.cursor_draws)"}
    Pump 10
    if(!$Full){
    $out=[PointerProbe]::FindWindow("FluxScaleOutput",[IntPtr]::Zero)
    $null=[PointerProbe]::SetForegroundWindow($form.Handle);$form.Activate();Pump 6;Write-Host "preview=$out"
    $r=Bounds $out
    [Windows.Forms.Cursor]::Position=[Drawing.Point]::new(($r[0]+300),($r[1]+200))
    Pump 5
    }
    Test-Wheel "overlay"
    $null=Ask @{command='stop'}
} finally {
    if(!$p.HasExited){try{$null=Ask @{command='shutdown'}}catch{}}
    $form.Dispose()
    [Windows.Forms.Cursor]::Position=$original
}
