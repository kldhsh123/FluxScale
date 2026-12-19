param([string]$BuildFolder='FluxScale-wheel-x64')
$ErrorActionPreference='Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PriorityProbe {
 [DllImport("gdi32.dll")]public static extern int D3DKMTGetProcessSchedulingPriorityClass(IntPtr h,out int v);
}
'@
function Find-Control($id){
    $root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)))
}
function GpuClass {
    $v=0
    if([PriorityProbe]::D3DKMTGetProcessSchedulingPriorityClass($render.Handle,[ref]$v) -ne 0){throw 'priority query failed'}
    $v
}
$p=Start-Process ".\artifacts\$BuildFolder\FluxScale.exe" -ArgumentList '--test-profiles' -PassThru
try {
    for($i=0;$i -lt 80;$i++){
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if(!$p.MainWindowHandle.ToInt64()){continue}
        $root=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
        $button=Find-Control GpuPriority
        if($button -and $button.Current.IsEnabled){break}
    }
    if(!$button -or !$button.Current.IsEnabled){throw 'Button missing or disabled'}
    $tray=Find-Control TrayButton
    if($button.Current.BoundingRectangle.Right -gt $tray.Current.BoundingRectangle.Left){throw 'Wrong order'}
    $toggle=$button.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if($toggle.Current.ToggleState -ne 'Off'){throw 'Not off by default'}
    $child=Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='fluxscale-engine.exe'"
    $render=Get-Process -Id $child.ProcessId
    $before=GpuClass
    Write-Output "Default off; GPU class $before; left of tray"
    foreach($wanted in 5,$before){
        $toggle.Toggle()
        Start-Sleep -Milliseconds 500
        for($j=0;$j -lt 120 -and !$button.Current.IsEnabled;$j++){Start-Sleep -Milliseconds 250}
        $v=GpuClass
        Write-Output "GPU class $v; toggle $($toggle.Current.ToggleState)"
        if($v -ne $wanted -or (($toggle.Current.ToggleState -eq 'On') -ne ($wanted -eq 5))){throw (Find-Control Status).Current.Name}
    }
} finally {if(!$p.HasExited){$null=$p.CloseMainWindow()}}
