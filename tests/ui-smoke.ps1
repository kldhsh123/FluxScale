$ErrorActionPreference="Stop"
Set-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
$form=New-Object Windows.Forms.Form
$form.Text="FluxScale UI Test $PID"
$form.BackColor=[Drawing.Color]::Blue
$form.Show()
function Wait-Pattern($count){
    for($i=0;$i -lt $count;$i++){
        $form.BackColor=[Drawing.Color]::FromArgb(30,50,110+($i%100))
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 30
    }
}
$p=Start-Process .\artifacts\FluxScale-win-x64\FluxScale.exe -ArgumentList "--test-profiles" -PassThru
try{
    for($attempt=0;$attempt -lt 60;$attempt++){
        Wait-Pattern 10
        $p.Refresh()
        if($p.HasExited){throw "FluxScale exited during startup ($($p.ExitCode))"}
        if($p.MainWindowHandle -ne 0){break}
    }
    Wait-Pattern 40
    $p.Refresh()
    $root=[Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
    function Find-Control($id){
        $cond=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        $root.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
    }
    $langs="$pwd\artifacts\FluxScale-win-x64\Languages"
    $english=Get-Content "$langs\en-US.json" -Raw -Encoding UTF8|ConvertFrom-Json
    $chinese=Get-Content "$langs\zh-CN.json" -Raw -Encoding UTF8|ConvertFrom-Json
    function Select-Language($pack,$code){
        $picker=Find-Control LanguagePicker
        $pattern=$picker.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        $pattern.Expand()
        Wait-Pattern 10
        $choice=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$pack.name)))
        $choice.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $pattern.Collapse()
        Wait-Pattern 12
        Wait-Pattern 12
        if((Find-Control Refresh).Current.Name -ne $pack.refresh){throw "language switch failed"}
        if((Get-Content "$env:LOCALAPPDATA\FluxScale\Test-$($p.Id)\language.txt" -Raw).Trim() -ne $code){throw "preference missing"}
    }
    $expected=if((Get-UICulture).TwoLetterISOLanguageName -eq "zh"){$chinese}else{$english}
    if((Find-Control Refresh).Current.Name -ne $expected.refresh){throw "system language mismatch"}
    Select-Language $english "en-US"
    function Check-Choices($controlId,$expected){
        $control=Find-Control $controlId
        if(!$control){Wait-Pattern 20; $control=Find-Control $controlId}; if(!$control){throw "missing control $controlId"}
        $selection=$control.GetCurrentPattern([Windows.Automation.SelectionPattern]::Pattern)
        $selected=$selection.Current.GetSelection()[0].Current.Name
        if($selected -ne $expected[0]){throw "$controlId selection mismatch: $selected"}
        $pattern=$control.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        for($retry=0;$retry -lt 8;$retry++){
            if($pattern.Current.ExpandCollapseState -eq 'Collapsed'){$pattern.Expand()}
            Wait-Pattern 8
            $names=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)|ForEach-Object {$_.Current.Name}
            $missing=@($expected|Where-Object {$_ -notin $names})
            if(!$missing.Count){break}
        }
        if($missing.Count){throw "$controlId missing $missing"}
        $pattern.Collapse()
        Wait-Pattern 12
    }
    Check-Choices "Mode" @($english.fixed2,$english.adaptive,$english.fixed3,$english.fixed4,$english.pacer)
    Check-Choices "Pacing" @($english.uniform,$english.responsive)
    Check-Choices "Full" @($english.fullscreen,$english.preview)
    Check-Choices "Ratio" @($english.fit,$english.one,$english.half,$english.two,$english.integer)
    Check-Choices "QualityMode" @($english.srBalanced,$english.srCustom,$english.srQuality,$english.srFast)
    Check-Choices "Sharp" @($english.sharp,$english.linear,$english.nearest,$english.lanczos,$english.fsr,$english.nis)
    $sr=(Find-Control SuperResolution).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $sr.Toggle()
    Wait-Pattern 6
    if((Find-Control Sharp).Current.IsEnabled -or !(Find-Control Generation).Current.IsEnabled){throw "SR toggle failed"}
    $sr.Toggle()
    Wait-Pattern 6
    Check-Choices "CaptureApi" @($english.wgc,$english.desktop)
    Check-Choices "SyncMode" @($english.vsync,$english.nosync,$english.vrr)
    Check-Choices "CursorCapture" @($english.off,$english.cursor,$english.independent)
    Check-Choices "Gpu" @($english.auto,$english.high,$english.low)
    Check-Choices "Osd" @($english.off,$english.compact,$english.detail)
    Check-Choices "Corner" @($english.tl,$english.tr,$english.bl,$english.br)
    Check-Choices "TextColor" @($english.white,$english.mint,$english.amber)
    (Find-Control AppPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    Check-Choices "ThemePicker" @($english.system,$english.light,$english.dark)
    (Find-Control AllPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    Select-Language $chinese "zh-CN"
    Check-Choices "Mode" @($chinese.fixed2,$chinese.adaptive,$chinese.fixed3,$chinese.fixed4,$chinese.pacer)
    Check-Choices "Pacing" @($chinese.uniform,$chinese.responsive)
    Check-Choices "Full" @($chinese.fullscreen,$chinese.preview)
    Check-Choices "Ratio" @($chinese.fit,$chinese.one,$chinese.half,$chinese.two,$chinese.integer)
    Check-Choices "QualityMode" @($chinese.srBalanced,$chinese.srCustom,$chinese.srQuality,$chinese.srFast)
    Check-Choices "Sharp" @($chinese.sharp,$chinese.linear,$chinese.nearest,$chinese.lanczos,$chinese.fsr,$chinese.nis)
    Check-Choices "CaptureApi" @($chinese.wgc,$chinese.desktop)
    Check-Choices "SyncMode" @($chinese.vsync,$chinese.nosync,$chinese.vrr)
    Check-Choices "CursorCapture" @($chinese.off,$chinese.cursor,$chinese.independent)
    Check-Choices "Gpu" @($chinese.auto,$chinese.high,$chinese.low)
    Check-Choices "Osd" @($chinese.off,$chinese.compact,$chinese.detail)
    Check-Choices "Corner" @($chinese.tl,$chinese.tr,$chinese.bl,$chinese.br)
    Check-Choices "TextColor" @($chinese.white,$chinese.mint,$chinese.amber)
    (Find-Control AppPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    Check-Choices "ThemePicker" @($chinese.system,$chinese.light,$chinese.dark)
    (Find-Control AllPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    Select-Language $english "en-US"
    foreach($page in @("VideoPage","InputPage","MonitorPage","AllPage","AppPage")){
        (Find-Control $page).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 7
        $expectedControl=@{VideoPage="Mode";InputPage="Warp";MonitorPage="Osd";AppPage="Login";AllPage="Gpu"}[$page]
        if(!(Find-Control $expectedControl)){throw "Navigation failed: $page"}
    }
    if((Find-Control AuthorLine).Current.Name -notmatch 'kldhsh123'){throw "Author missing"}
    $about=(Find-Control About).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $about.Expand()
    Wait-Pattern 12
    if((Find-Control LicenseText).Current.Name -notmatch 'GNU GENERAL PUBLIC LICENSE'){throw "License missing"}
    $about.Collapse()
    $window=$root.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
    foreach($state in @("Maximized","Normal")){
        $window.SetWindowVisualState([Windows.Automation.WindowVisualState]::$state)
        Wait-Pattern 12
        if($window.Current.WindowVisualState.ToString() -ne $state){throw "Window failed to enter $state"}
    }
    $lnk=Join-Path $env:LOCALAPPDATA "FluxScale\Test-$($p.Id)\FluxScale.lnk"
    $login=(Find-Control Login).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $login.Toggle()
    Wait-Pattern 12
    if(!(Test-Path $lnk)){throw "Missing isolated startup shortcut"}
    $shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
    if($shortcut.TargetPath -ne $p.Path){throw "Wrong shortcut target"}
    $login.Toggle()
    Wait-Pattern 10
    if(Test-Path $lnk){throw "Startup shortcut was not removed"}
    Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class TrayTest { [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr w,IntPtr l); }'
    $hwnd=$p.MainWindowHandle
    (Find-Control TrayButton).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 15
    if([TrayTest]::IsWindowVisible($hwnd)){throw "Tray hide failed"}
    $null=[TrayTest]::PostMessageW($hwnd,0x806d,[IntPtr]1,[IntPtr]0x202)
    Wait-Pattern 15
    if(![TrayTest]::IsWindowVisible($hwnd)){throw "Tray restore failed"}
    (Find-Control AllPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    function Select-TestWindow {
    $combo=Find-Control Targets
    $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Wait-Pattern 12
    $item=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)|Where-Object {$_.Current.Name -like "FluxScale UI Test $PID*"}|Select-Object -First 1
    if(!$item){(Find-Control Status).Current.Name; throw "test window missing"}
    $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse()
    Wait-Pattern 10
    }
    Select-TestWindow
    (Find-Control AddProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 10
    $file=Join-Path $env:LOCALAPPDATA "FluxScale\Test-$($p.Id)\game-powershell.json"
    if(!(Test-Path $file)){throw "profile missing"}
    $cfg=Get-Content -Raw $file|ConvertFrom-Json
    if($cfg.ToggleEnabled -or $cfg.PauseEnabled -or $cfg.Latency -ne 1 -or $cfg.ToggleKey -ne 'F8' -or $cfg.PauseKey -ne 'F9'){throw "unexpected defaults"}
    function Profile-Command($id){
        $menu=Find-Control Manage
        $popup=$menu.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        $label=@{Menurename=$english.rename;Unbind=$english.unbind;BindCurrent=$english.bindCurrent}[$id]
        $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$label)
        for($attempt=0;$attempt -lt 10;$attempt++){
            if($popup.Current.ExpandCollapseState -eq 'Collapsed'){$popup.Expand()}
            Wait-Pattern 8
            $entry=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if($entry){break}
        }
        if(!$entry){throw "Missing menu action $label"}
        $entry.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 12
    }
    Profile-Command Menurename
    (Find-Control ProfileNameInput).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Night session")
    Wait-Pattern 6
    $confirm=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$english.save)))
    if(Find-Control PrimaryButton){$confirm=Find-Control PrimaryButton}
    $confirm.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 15
    if(Test-Path $file){throw "Rename failed"}
    $file=Join-Path (Split-Path $file) "game-Night session.json"
    $renamed=Get-Content -Raw $file|ConvertFrom-Json
    if($renamed.ProcessName -ne "powershell" -or $renamed.Executable -ne $cfg.Executable){throw "Rename lost binding"}
    Profile-Command Unbind
    if((Get-Content -Raw $file|ConvertFrom-Json).ProcessName -ne ""){throw "Detach failed"}
    Select-TestWindow
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 10
    if(!(Get-Content -Raw $file|ConvertFrom-Json).WindowKey){throw "Missing window key"}
    if((Get-Content -Raw $file|ConvertFrom-Json).ProcessName -ne "powershell"){throw "Rebind failed"}
    function Select-Preview {
        $control=Find-Control Full
        $scroll=$null
        if($control.TryGetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern,[ref]$scroll)){
            $scroll.ScrollIntoView()
            Wait-Pattern 10
        }
        $picker=$control.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        $language=if((Find-Control Refresh).Current.Name -eq $english.refresh){$english}else{$chinese}
        for($retry=0;$retry -lt 8;$retry++){
            if($picker.Current.ExpandCollapseState -eq 'Collapsed'){$picker.Expand()}
            Wait-Pattern 10
            $choice=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$language.preview)))
            if($choice){break}
        }
        if(!$choice){throw "Preview option unavailable"}
        $choice.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $picker.Collapse()
        Wait-Pattern 8
        if(!(Find-Control ShowFps).Current.IsEnabled){throw "Preview controls disabled"}
    }
    foreach($preset in @("Competitive","Casual","Video","Balanced")){
        $before=Get-Content -Raw $file
        Select-Preview
        (Find-Control ($preset+"Preset")).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 6
        if((Get-Content -Raw $file) -ne $before){throw "Preset overwrote profile"}
        (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 6
        $saved=Get-Content -Raw $file|ConvertFrom-Json
        if(!$saved.Full -or (Find-Control ShowFps).Current.IsEnabled){throw "Fullscreen preset failed: $preset"}
        $actual="$($saved.Mode),$($saved.Filter),$($saved.Latency),$($saved.Responsive)"
        $expected=@{Competitive="4,1,1,True";Casual="1,4,2,False";Video="0,3,3,False";Balanced="0,0,1,False"}[$preset]
        if($actual -ne $expected){throw "Preset mismatch $preset $actual"}
    }
    $key=(Find-Control PauseKey).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    $key.SetValue('Ctrl+Alt+F7')
    (Find-Control PauseEnabled).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    (Find-Control Warp).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    Wait-Pattern 8
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    $cfg=Get-Content -Raw $file|ConvertFrom-Json
    if(!$cfg.PauseEnabled -or !$cfg.Warp -or $cfg.PauseKey -ne 'Ctrl+Alt+F7'){throw "profile save failed"}
    # Older profiles can store a uniform latency of 2 alongside responsive pacing.
    $cfg.Osd=2
    $cfg.Hdr=$true
    $cfg.Csv=$true
    $cfg.Filter=3
    $cfg.Latency=2
    $cfg.Responsive=$true
    $cfg | ConvertTo-Json | Set-Content -Encoding UTF8 $file
    $profiles=Find-Control Profiles
    $items=$profiles.FindAll([Windows.Automation.TreeScope]::Children,[Windows.Automation.Condition]::TrueCondition)
    $selections=@($items | Where-Object {$_.Current.ControlType -eq [Windows.Automation.ControlType]::ListItem})
    if($selections.Count -ne 2){throw "missing profiles"}
    $other=New-Object Windows.Forms.Form
    $other.Text="Another source $PID"
    $other.Show()
    foreach($entry in $selections){
        $entry.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        Wait-Pattern 15
    }
    $selected=(Find-Control Targets).GetCurrentPattern([Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection()
    if($selected.Count -ne 1 -or $selected[0].Current.Name -notlike "FluxScale UI Test $PID*"){throw "Wrong program restored"}
    $other.Dispose()
    if((Find-Control KeyStatus).Current.Name -notmatch "1"){throw "registration failed"}
    $latency=Find-Control Latency
    $range=$latency.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern)
    if($latency.Current.IsEnabled -or $range.Current.Value -ne 1){throw "responsive latency mismatch"}
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    if((Get-Content -Raw $file|ConvertFrom-Json).Latency -ne 2){throw "uniform preference lost"}
    foreach($id in @("Full","Sharp")){
        if((Find-Control $id).Current.ControlType -ne [Windows.Automation.ControlType]::ComboBox){throw "missing dropdown"}
    }
    Select-Preview
    $button=(Find-Control Action).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    $button.Invoke()
    for($i=0;$i -lt 25;$i++){
        Wait-Pattern 20
        $metric=(Find-Control Metrics).Current.Name
        if($metric -match 'FPS.*?FPS[^0-9]*([0-9]+)' -and [int]$Matches[1] -gt 0){break}
    }
    (Find-Control Status).Current.Name
    $metric
    if((Find-Control ResolutionInfo).Current.Name -notmatch '[0-9]+.+[0-9]+.+[0-9]+.+[0-9]+'){throw "Missing output size"}
    $engineLog=Join-Path (Split-Path $file) 'Logs\engine.log'
    $trace=Get-Content -Raw $engineLog
    if($trace -notmatch 'capture=WGC' -or $trace -notmatch 'DX12 GPU:' -or $trace -match '"hwnd"'){throw "Engine diagnostics missing or unexpected target data"}
    if($i -ge 25){throw "missing generated frames"}
    Select-Language $chinese "zh-CN"
    Wait-Pattern 55
    if((Find-Control Metrics).Current.Name -notmatch 'FPS'){throw "metrics missing after language change"}
    $preview=$root.Current.ProcessId
    $children=Get-CimInstance Win32_Process -Filter "ParentProcessId=$preview AND Name='fluxscale-engine.exe'"
    $titles=[Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty,[int]$children.ProcessId)))
    if(!($titles|Where-Object {$_.Current.Name -like "$($chinese.previewTitle)*"})){throw "localized preview missing"}
    function Invoke-WhenReady($controlId){
        for($attempt=0;$attempt -lt 50;$attempt++){
            $element=Find-Control $controlId
            if($element.Current.IsEnabled){
                try{
                    $element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                    return
                }catch [Windows.Automation.ElementNotEnabledException]{}
            }
            Wait-Pattern 2
        }
        throw "$controlId did not become available"
    }
    Invoke-WhenReady PauseButton
    Wait-Pattern 35
    if((Find-Control Metrics).Current.Name -match "FPS"){throw "pause failed"}
    Invoke-WhenReady PauseButton
    Wait-Pattern 75
    if((Find-Control Metrics).Current.Name -notmatch "FPS"){throw "resume failed"}
    Invoke-WhenReady Action
    Wait-Pattern 30
    if(!(Find-Control Refresh).Current.IsEnabled){throw "stop failed"}
}finally{
    $form.Dispose()
    if(!$p.HasExited){$p.CloseMainWindow()}
}
