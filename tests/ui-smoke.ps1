param([string]$BuildFolder="FluxScale-win-x64")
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
$p=Start-Process ".\artifacts\$BuildFolder\FluxScale.exe" -ArgumentList "--test-profiles" -PassThru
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
        if($id -in @("Metrics","ResolutionInfo","LiveData")){
            return $debugRoot.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
        }
        $root.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
    }
    $langs="$pwd\artifacts\$BuildFolder\Languages"
    $english=Get-Content "$langs\en-US.json" -Raw -Encoding UTF8|ConvertFrom-Json
    $chinese=Get-Content "$langs\zh-CN.json" -Raw -Encoding UTF8|ConvertFrom-Json
    function Select-Language($pack,$code){
        $picker=Find-Control LanguagePicker
        $pattern=$picker.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        for($retry=0;$retry -lt 10;$retry++){
            if($pattern.Current.ExpandCollapseState -eq 'Collapsed'){$pattern.Expand()}
            Wait-Pattern 10
            $choice=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$pack.name)))
            if($choice){break}
        }
        if(!$choice){throw "Language unavailable: $code"}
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
    (Find-Control AllPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 12
    if(!(Find-Control FrameModel) -or (Find-Control FastHelp)){throw "Unexpected settings layout"}
    if((Find-Control Mode).Current.HelpText -ne $english.helpMode){throw "Missing mode help"}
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
    Check-Choices "FrameEngine" @($english.flyhighEngine,$english.frayxelEngine,$english.fluxEngine,$english.rifeEngine)
    Check-Choices "FrameModel" @($english.fullModel,$english.classicModel,$english.lightModel)
    Check-Choices "Mode" @($english.fixed2,$english.adaptive,$english.fixed3,$english.fixed4,$english.pacer)
    Check-Choices "Pacing" @($english.uniform,$english.responsive)
    Check-Choices "Full" @($english.fullscreen,$english.preview)
    Check-Choices "Ratio" @($english.fit,$english.one,$english.half,$english.two,$english.integer)
    Check-Choices "QualityMode" @($english.srBalanced,$english.srCustom,$english.srQuality,$english.srFast)
    Check-Choices "Sharp" @($english.sharp,$english.linear,$english.nearest,$english.lanczos,$english.fsr,$english.nis,$english.bicubic)
    $sr=(Find-Control SuperResolution).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $sr.Toggle()
    Wait-Pattern 6
    if((Find-Control Sharp).Current.IsEnabled -or !(Find-Control Generation).Current.IsEnabled){throw "SR toggle failed"}
    $sr.Toggle()
    Wait-Pattern 6
    Check-Choices "CaptureApi" @($english.wgc,$english.desktop)
    Check-Choices "SyncMode" @($english.vsync,$english.nosync,$english.vrr)
    Check-Choices "CursorCapture" @($english.independent,$english.cursor,$english.off)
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
    if((Find-Control Fast).Current.HelpText -ne $chinese.helpFast){throw "Help translation failed"}
    Check-Choices "FrameEngine" @($chinese.flyhighEngine,$chinese.frayxelEngine,$chinese.fluxEngine,$chinese.rifeEngine)
    Check-Choices "FrameModel" @($chinese.fullModel,$chinese.classicModel,$chinese.lightModel)
    Check-Choices "Mode" @($chinese.fixed2,$chinese.adaptive,$chinese.fixed3,$chinese.fixed4,$chinese.pacer)
    Check-Choices "Pacing" @($chinese.uniform,$chinese.responsive)
    Check-Choices "Full" @($chinese.fullscreen,$chinese.preview)
    Check-Choices "Ratio" @($chinese.fit,$chinese.one,$chinese.half,$chinese.two,$chinese.integer)
    Check-Choices "QualityMode" @($chinese.srBalanced,$chinese.srCustom,$chinese.srQuality,$chinese.srFast)
    Check-Choices "Sharp" @($chinese.sharp,$chinese.linear,$chinese.nearest,$chinese.lanczos,$chinese.fsr,$chinese.nis,$chinese.bicubic)
    Check-Choices "CaptureApi" @($chinese.wgc,$chinese.desktop)
    Check-Choices "SyncMode" @($chinese.vsync,$chinese.nosync,$chinese.vrr)
    Check-Choices "CursorCapture" @($chinese.independent,$chinese.cursor,$chinese.off)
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
    foreach($page in @("AllPage","AppPage")){
        (Find-Control $page).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 7
        $expectedControl=@{AppPage="Login";AllPage="Gpu"}[$page]
        if(!(Find-Control $expectedControl)){throw "Navigation failed: $page"}
    }
    if((Find-Control AuthorLine).Current.Name -notmatch 'kldhsh123'){throw "Author missing"}
    $about=(Find-Control About).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $about.Expand()
    Wait-Pattern 12
    if((Find-Control LicenseText).Current.Name -notmatch 'GNU GENERAL PUBLIC LICENSE'){throw "License missing"}
    if((Find-Control Credits).Current.Name -notmatch 'shiquc.*Frayxel'){throw "Frayxel credits missing"}
    $licenses=(Find-Control LicensePicker).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    foreach($entry in @{"FluxScale Models (FSFG) $([char]183) CC BY-NC 4.0"='CC BY-NC 4.0';"Frayxel $([char]183) NOTICE"='Frayxel Frame Generation';"Frayxel $([char]183) MIT"='MIT License'}.GetEnumerator()){
        $licenses.Expand()
        Wait-Pattern 10
        $item=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$entry.Key)))
        $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $licenses.Collapse()
        Wait-Pattern 10
        if((Find-Control LicenseText).Current.Name -notmatch $entry.Value){throw "Missing $($entry.Key)"}
    }
    $about.Collapse()
    $window=$root.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern)
    foreach($state in @("Maximized","Normal")){
        $window.SetWindowVisualState([Windows.Automation.WindowVisualState]::$state)
        Wait-Pattern 12
        for($retry=0;$retry -lt 20 -and $window.Current.WindowVisualState.ToString() -ne $state;$retry++){Wait-Pattern 5}
        if($window.Current.WindowVisualState.ToString() -ne $state){throw "Window failed to enter $state"}
    }
    $lnk=Join-Path $env:LOCALAPPDATA "FluxScale\Test-$($p.Id)\FluxScale.lnk"
    $login=(Find-Control Login).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $startMin=(Find-Control StartMinimized).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $closeTray=(Find-Control CloseToTray).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $login.Toggle()
    Wait-Pattern 12
    if(!(Test-Path $lnk)){throw "Missing isolated startup shortcut"}
    $shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
    if($shortcut.TargetPath -ne $p.Path){throw "Wrong shortcut target"}
    if($shortcut.Arguments){throw "Unexpected startup arguments: $($shortcut.Arguments)"}
    $startMin.Toggle()
    Wait-Pattern 10
    $shortcut=(New-Object -ComObject WScript.Shell).CreateShortcut($lnk)
    if($shortcut.Arguments -ne "--tray"){throw "Missing --tray startup argument"}
    $startMin.Toggle()
    Wait-Pattern 8
    $login.Toggle()
    Wait-Pattern 10
    if(Test-Path $lnk){throw "Startup shortcut was not removed"}
    $closeTray.Toggle()
    Wait-Pattern 6
    $closeTray.Toggle()
    Wait-Pattern 6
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
    $popup=$combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    for($attempt=0;$attempt -lt 3;$attempt++){
        if($attempt){
            $popup.Collapse()
            (Find-Control Refresh).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Wait-Pattern 20
        }
        $popup.Expand()
        Wait-Pattern 12
        $item=$root.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)|Where-Object {$_.Current.Name -like "FluxScale UI Test $PID*"}|Select-Object -First 1
        if($item){break}
    }
    if(!$item){(Find-Control Status).Current.Name; throw "test window missing"}
    $item.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $combo.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse()
    Wait-Pattern 10
    }
    Select-TestWindow
    (Find-Control AddProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 10
    $hostProc=(Get-Process -Id $PID).ProcessName
    $file=Join-Path $env:LOCALAPPDATA "FluxScale\Test-$($p.Id)\game-$($hostProc.ToLowerInvariant()).json"
    if(!(Test-Path $file)){throw "profile missing"}
    $cfg=Get-Content -Raw $file|ConvertFrom-Json
    if($cfg.ToggleEnabled -or $cfg.PauseEnabled -or $cfg.AutoGrabEnabled -or $cfg.Latency -ne 1 -or $cfg.ToggleKey -ne 'F8' -or $cfg.PauseKey -ne 'F9' -or $cfg.AutoGrabKey -ne 'F11'){throw "unexpected defaults"}
    function Profile-Command($id){
        for($w=0;$w -lt 40;$w++){
            $menu=Find-Control Manage
            if($menu -and $menu.Current.IsEnabled){break}
            Wait-Pattern 4
        }
        if(!$menu -or !$menu.Current.IsEnabled){throw "Manage menu disabled"}
        $popup=$menu.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
        $label=@{Menurename=$english.rename;Unbind=$english.unbind;BindCurrent=$english.bindCurrent}[$id]
        $condition=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$label)
        for($attempt=0;$attempt -lt 10;$attempt++){
            if($popup.Current.ExpandCollapseState -eq 'Collapsed'){$popup.Expand()}
            Wait-Pattern 8
            $entry=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if($entry -and $entry.Current.IsEnabled){break}
        }
        if(!$entry -or !$entry.Current.IsEnabled){throw "Missing or disabled menu action $label"}
        $entry.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 12
    }
    function Find-InApp($id){
        $found=Find-Control $id
        if($found){return $found}
        $cond=New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        $wins=[Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty,$p.Id)))
        foreach($w in $wins){
            $found=$w.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
            if($found){return $found}
        }
        return $null
    }
    Profile-Command Menurename
    $nameInput=$null
    for($attempt=0;$attempt -lt 25;$attempt++){
        $nameInput=Find-InApp ProfileNameInput
        if($nameInput){break}
        Wait-Pattern 4
    }
    if(!$nameInput){
        $sel=@((Find-Control Profiles).GetCurrentPattern([Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection()|ForEach-Object {$_.Current.Name}) -join ','
        throw "Rename dialog missing (Status=$((Find-Control Status).Current.Name), ProfilesSel='$sel', ManageEnabled=$((Find-Control Manage).Current.IsEnabled))"
    }
    $nameInput.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue("Night session")
    Wait-Pattern 6
    $confirm=$null
    for($attempt=0;$attempt -lt 15;$attempt++){
        $confirm=Find-InApp PrimaryButton
        if(!$confirm){$confirm=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$english.save)))}
        if($confirm){break}
        Wait-Pattern 4
    }
    if(!$confirm){throw "Rename confirm button missing"}
    $confirm.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 15
    if(Test-Path $file){throw "Rename failed"}
    $file=Join-Path (Split-Path $file) "game-Night session.json"
    $renamed=Get-Content -Raw $file|ConvertFrom-Json
    if($renamed.ProcessName -ne $hostProc -or $renamed.Executable -ne $cfg.Executable){throw "Rename lost binding"}
    Profile-Command Unbind
    if((Get-Content -Raw $file|ConvertFrom-Json).ProcessName -ne ""){throw "Detach failed"}
    Select-TestWindow
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 10
    if(!(Get-Content -Raw $file|ConvertFrom-Json).WindowKey){throw "Missing window key"}
    if((Get-Content -Raw $file|ConvertFrom-Json).ProcessName -ne $hostProc){throw "Rebind failed"}
    function Select-Preview($id="Full",$option="preview") {
        $control=Find-Control $id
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
            $choice=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty,$language.$option)))
            if($choice){break}
        }
        if(!$choice){throw "Preview option unavailable"}
        $choice.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $picker.Collapse()
        Wait-Pattern 8
        if($id -eq "Full" -and !(Find-Control ShowFps).Current.IsEnabled){throw "Preview controls disabled"}
    }
    Select-Preview FrameEngine fluxEngine
    Check-Choices "FluxModel" @($english.fsfgBaseModel,$english.fsfgLiteModel,$english.fsfgProModel)
    Select-Preview FrameEngine frayxelEngine
    Check-Choices "FxVersion" @($english.frayxelStandard,$english.frayxelBalanced,$english.frayxelPerformance,$english.frayxelAi)
    Select-Preview FxBackend fxDx11
    Select-Preview FxVersion frayxelBalanced
    if(Find-Control FxPixel){throw 'Balanced mode should hide Pixel art'}
    Select-Preview FxVersion frayxelPerformance
    Check-Choices "FxMode" @($english.fixed2,$english.fixed3,$english.fixed4,$english.fixed5,$english.fixed6,$english.fxAdaptive)
    Select-Preview FxMode fixed4
    foreach($name in 'FxWide','FxPixel'){
        (Find-Control $name).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    }
    Select-Preview FxVersion frayxelAi
    if((Find-Control FxMode) -or (Find-Control FxWide)){throw 'Invalid AI settings visible'}
    Select-Preview FxVersion frayxelPerformance
    Check-Choices "FxMode" @($english.fixed4,$english.fixed2,$english.fixed3,$english.fixed5,$english.fixed6,$english.fxAdaptive)
    if((Find-Control RenderBackend) -or (Find-Control Warp)){throw 'Frayxel unsupported controls visible'}
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 10
    $fxSettings=Get-Content -Raw $file|ConvertFrom-Json
    if(!$fxSettings.FxWide -or !$fxSettings.FxPixel -or $fxSettings.FxBackend -ne 1 -or $fxSettings.FrameEngine -ne 1 -or $fxSettings.FxVersion -ne 1 -or $fxSettings.FxMode -ne 2){throw "Frayxel settings not saved"}
    Select-Preview FrameEngine flyhighEngine
    if(!(Find-Control RenderBackend).Current.IsEnabled){throw 'Backend still locked'}
    Select-Preview FrameModel lightModel
    foreach($preset in @("Competitive","Casual","Video","Balanced")){
        $before=Get-Content -Raw $file
        Select-Preview CursorCapture cursor
        Select-Preview
        (Find-Control ($preset+"Preset")).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 6
        if((Get-Content -Raw $file) -ne $before){throw "Preset overwrote profile"}
        (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Wait-Pattern 6
        $saved=Get-Content -Raw $file|ConvertFrom-Json
        if(!$saved.Independent -or $saved.Cursor){throw "Independent cursor preset failed: $preset"}
        if(!$saved.Full -or (Find-Control ShowFps).Current.IsEnabled){throw "Fullscreen preset failed: $preset"}
        if($preset -eq "Competitive" -and ($saved.FrameEngine -ne 1 -or $saved.FxVersion -ne 3 -or $saved.FxMode -ne 0)){throw "Expected Frayxel Balanced 2x"}
        if($preset -eq "Video" -and $saved.FrameEngine -ne 4){throw "Expected RIFE for Video preset"}
        $generation="$($saved.FrameModel),$($saved.MotionSize),$($saved.Trajectory),$($saved.HudPin),$($saved.Strength)"
        $profile=@{Competitive="1,2,0,True,0";Balanced="1,3,0,True,85";Casual="1,1,0,True,60";Video="1,0,1,False,0"}[$preset]
        if($generation -ne $profile -or $saved.MiddleWarp -or $saved.BlendMode -ne 0){throw "Generation mismatch $preset $generation"}
        $actual="$($saved.Mode),$($saved.Filter),$($saved.Latency),$($saved.Responsive)"
        $expected=@{Competitive="0,1,1,True";Casual="1,4,2,False";Video="1,3,3,False";Balanced="0,0,1,False"}[$preset]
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
        for($w=0;$w -lt 40 -and !((Find-Control Profiles).Current.IsEnabled);$w++){Wait-Pattern 4}
        $entry.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
        Wait-Pattern 15
        for($w=0;$w -lt 40 -and !((Find-Control Profiles).Current.IsEnabled);$w++){Wait-Pattern 4}
    }
    $selected=(Find-Control Targets).GetCurrentPattern([Windows.Automation.SelectionPattern]::Pattern).Current.GetSelection()
    if($selected.Count -ne 1 -or $selected[0].Current.Name -notlike "FluxScale UI Test $PID*"){throw "Wrong program restored"}
    $other.Dispose()
    if((Find-Control KeyStatus).Current.Name -notmatch "1"){throw "registration failed"}
    $latency=Find-Control Latency
    $range=$latency.GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern)
    if(!$latency.Current.IsEnabled -or $range.Current.Value -ne 2){throw "responsive latency mismatch"}
    (Find-Control SaveProfile).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    if((Get-Content -Raw $file|ConvertFrom-Json).Latency -ne 2){throw "uniform preference lost"}
    foreach($id in @("Full","Sharp")){
        if((Find-Control $id).Current.ControlType -ne [Windows.Automation.ControlType]::ComboBox){throw "missing dropdown"}
    }
    Select-Preview
    (Find-Control AppPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
    if((Find-Control AutoUpdate).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Current.ToggleState -ne "On"){throw "Default update check disabled"}
    $toggle=(Find-Control DebugToggle).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle()
    Wait-Pattern 30
    $windows=[Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children,(New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty,$p.Id)))
    $debugRoot=$windows|Where-Object {$_.Current.Name -like "FluxScale *$($english.debugWindow)"}|Select-Object -First 1
    if(!$debugRoot){throw "Debug window missing"}
    (Find-Control AllPage).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-Pattern 8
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
    if((Find-Control LiveData).Current.Name -notmatch 'GPU'){throw "Performance report missing"}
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
    if((Find-Control Status).Current.Name -ne $chinese.manual){throw "pause failed"}
    $snapshot=(Find-Control Metrics).Current.Name
    if($snapshot -notmatch "FPS" -or (Find-Control LiveData).Current.Name -notmatch "GPU" -or !(Find-Control ResolutionInfo).Current.Name){throw "Missing paused statistics"}
    Wait-Pattern 25
    if((Find-Control Metrics).Current.Name -ne $snapshot){throw "Paused statistics changed"}
    Invoke-WhenReady PauseButton
    Wait-Pattern 75
    if((Find-Control Metrics).Current.Name -notmatch "FPS" -or (Find-Control Status).Current.Name -ne $chinese.debugRunning){throw "resume failed"}
    Invoke-WhenReady Action
    Wait-Pattern 30
    if(!(Find-Control Refresh).Current.IsEnabled){throw "stop failed"}
    # The saved FlyHigh session uses HDR and warp. Frayxel must override both for this run only.
    Select-Preview FrameEngine frayxelEngine
    Select-Preview FxVersion frayxelAi
    Invoke-WhenReady Action
    for($i=0;$i -lt 25;$i++){
        Wait-Pattern 20
        if((Find-Control ResolutionInfo).Current.Name -match 'Frayxel AI.*DX11.*2'){break}
    }
    if($i -ge 25){throw "Frayxel preview failed"}
    Invoke-WhenReady Action
    Wait-Pattern 30
    Select-Preview FrameEngine flyhighEngine
    $debugRoot.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
    Wait-Pattern 12
    if($toggle.Current.ToggleState -ne "Off"){throw "Debug toggle failed to reset"}
    Invoke-WhenReady AllPage
    Wait-Pattern 10
    (Find-Control Countdown).GetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern).SetValue(5)
    Wait-Pattern 6
    Invoke-WhenReady Action
    Wait-Pattern 10
    if((Find-Control Action).Current.Name -ne $chinese.cancel){throw "Countdown unavailable"}
    Invoke-WhenReady Action
    Wait-Pattern 12
    if(!(Find-Control Refresh).Current.IsEnabled){throw "Countdown cancellation failed"}
    $advanced=(Find-Control AdvancedFrames).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $advanced.Expand()
    Wait-Pattern 15
    if((Find-Control Crosswind).Current.HelpText -ne $chinese.helpCrosswind){throw "Motion help missing"}
    if((Find-Control PacerTools).Current.IsEnabled){throw "Pacer controls enabled in fixed mode"}
    $fast=(Find-Control Fast).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if($fast.Current.ToggleState -ne 'On'){$fast.Toggle()}
    Wait-Pattern 8
    foreach($id in 'Crosswind','Vernier','Warmup','Ladder'){
        for($retry=0;$retry -lt 15;$retry++){
            $setting=Find-Control $id
            if($setting -and $setting.Current.IsEnabled){break}
            Wait-Pattern 4
        }
        if(!$setting -or !$setting.Current.IsEnabled){throw "Advanced setting unavailable: $id"}
        $setting.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Wait-Pattern 4
    }
    if((Find-Control MotionPasses).Current.IsEnabled){throw "Ladder should choose passes"}
    $advanced.Collapse()
    Invoke-WhenReady SaveProfile
    Wait-Pattern 10
    $profile=Get-Content -Raw $file|ConvertFrom-Json
    if(!$profile.Crosswind -or !$profile.Vernier -or !$profile.Warmup -or !$profile.Ladder){throw "Missing advanced settings"}
    if($profile.Countdown -ne 5){throw "Countdown profile failed"}
    if(!(Test-Path "$file.bak")){throw "Profile backup missing"}
    if($profile.Rows.Count -ne 4){throw "Overlay rows missing"}
    Write-Output "UI smoke passed"
}finally{
    $form.Dispose()
    if(!$p.HasExited){$p.CloseMainWindow()}
}
