using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow : Window
{
    private ComboBox[] RowPickers=>[RowA,RowB,RowC,RowD];
    private Hotkeys? keys;
    private bool applying;
    private Process? engine;
    private int sequence;
    private bool running, busy, closed;
    private readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(500) };

    partial void InitReleases();
    partial void TranslateReleases();
    partial void OnWindowRestoredFromTray();

    public MainWindow()
    {
        InitializeComponent();
        InitLanguages();
        InitReleases();
        AppWindow.SetIcon(LogoPath);
        InitAppearance();
        InitBehavior();
        _ = UpdateStartup();
        ResizeForDpi(this, 1160, 900);
        keys = new Hotkeys(WinRT.Interop.WindowNative.GetWindowHandle(this),
            pause => DispatcherQueue.TryEnqueue(() => Shortcut(pause)));
        AppWindow.Closing += (_, args) =>
        {
            if (!allowExit && CloseToTray.IsChecked == true && HideToTrayCore())
                args.Cancel = true;
        };
        Closed += (_, _) => { closed = true; diagnostics?.Close(); cropWindow?.Close(); countdownCancel?.Cancel(); loadCounter?.Dispose(); RemoveTray();watcher.Stop();timer.Stop(); keys.Dispose(); Disconnect(); };
        timer.Tick += async (_, _) => await PollStatus();
        watcher.Tick+=DetectGame;watcher.Start();
        Profiles.Items.Add(defaultProfile);
        try
        {
            if (Directory.Exists(ProfileDir))
                foreach (var path in Directory.GetFiles(ProfileDir,"game-*.json").Order())
                    Profiles.Items.Add(Path.GetFileNameWithoutExtension(path)[5..]);
        }
        catch (IOException ex) { Status.Text = ex.Message; }
        Profiles.SelectedIndex = 0;
        RootLayout.Loaded += (_, _) => UpdateGeneration();
        _ = Execute(LoadWindows);
    }

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(nint hwnd);

    private static void ResizeForDpi(Window window, int dipWidth, int dipHeight)
    {
        var hwnd = WinRT.Interop.WindowNative.GetWindowHandle(window);
        uint dpi = hwnd != 0 ? GetDpiForWindow(hwnd) : 96;
        if (dpi == 0) dpi = 96;
        int width = (int)Math.Round(dipWidth * dpi / 96.0);
        int height = (int)Math.Round(dipHeight * dpi / 96.0);
        var work = Microsoft.UI.Windowing.DisplayArea.GetFromWindowId(
            window.AppWindow.Id, Microsoft.UI.Windowing.DisplayAreaFallback.Nearest).WorkArea;
        if (work.Width > 0 && work.Height > 0)
        {
            width = Math.Min(width, Math.Max(320, work.Width - 24));
            height = Math.Min(height, Math.Max(240, work.Height - 24));
        }
        window.AppWindow.Resize(new Windows.Graphics.SizeInt32(width, height));
    }

    private sealed record Settings(bool Generate = true, bool Sharp = true, bool Full = true,
        int Mode = 0, int Target = 120, bool Fast = false, int Ratio = 0,
        int Sync = 0, int Latency = 1, int Depth = 3, int Gpu = 0, bool Clip = true,
        bool Cursor = false, bool Show = true, bool Responsive = false, bool Nearest = false,
        bool Warp = false, int Fov = 106, bool ToggleEnabled = false, string ToggleKey = "F8",
        bool PauseEnabled = false, string PauseKey = "F9", int Filter = -1, int Strength = 85, int WarpStrength = 100,
        int Osd = 0,int Corner = 0,int Color = 0,int Font = 18,int Alpha = 75,bool Csv = false,
        bool OsdEnabled = false, string OsdKey = "F10", int Theme = 0, string? Screen=null,bool AutoStart=false,string? Executable=null,bool Dxgi=false,bool Hdr=false,bool Independent=true,int PointerScale=100,string? ProcessName=null,string? WindowKey=null,bool SuperResolutionEnabled=true,
        int FrameModel=1, int MotionSize=0, int BlendMode=0, bool HudPin=true, int Trajectory=0, bool MiddleWarp=false,
        int RenderPath=0,int LinearTime=0,int MotionPasses=0,int RepairMode=0,
        bool Smart=false,bool FollowRefresh=false,bool SceneGuard=true,int Countdown=0,int[][]? Regions=null,int Schema=1,int[]? Rows=null,bool StaticHud=false,
        string? GpuId=null,int CaptureCard=0,int Transfer=0,int TransferLimit=0,bool FallbackEnabled=true,int[]? Crop=null,int Backend=0,bool Autotune=false,
        int AnchorMode=0,bool Crosswind=false,bool Vernier=false,bool NativeHdr=false,bool Ladder=false,bool Warmup=false,bool SlicePair=false,bool EvenSource=false,bool HalfFast=false,bool AutoSpread=false,bool Arrival=false,int FrameEngine=0,int FxMode=0,
        int FxVersion=0,int FxBackend=0,bool FxWide=false,bool FxPixel=false,int FluxModel=0,int RifeModel=0,bool AutoGrabEnabled=false,string AutoGrabKey="F11",int GpuPriorityLevel=1);

    private static readonly string[] FluxModels = { "fsfg-base", "fsfg-lite", "fsfg-pro" };
    private static readonly string[] RifeModels = { "rife-v4.22-lite", "rife-v4.26" };
    private static readonly string ProfileDir = Path.Combine(
        Packaged ? Windows.Storage.ApplicationData.Current.LocalFolder.Path :
            Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "FluxScale"),
        Environment.GetCommandLineArgs().Contains("--test-profiles") ? $"Test-{Environment.ProcessId}" : "Profiles");
    private string? gameName,gamePath;
    private string processName="";
    private string ProfileFile => Path.Combine(ProfileDir, Profiles.SelectedIndex > 0
        ? $"game-{Profiles.SelectedItem}.json" : "default.json");
    private string? windowKey;
    private static string TitleKey(JsonElement item) =>
        Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(
            Encoding.UTF8.GetBytes(item.GetProperty("title").GetString()??"")));

    private Settings WithSelectedProgram(Settings cfg)
    {
        if(Targets.SelectedItem is not ComboBoxItem {Tag:JsonElement item})return cfg;
        if(gameName==null)throw new IOException(T("targetGone"));
        using var process=Process.GetProcessById(item.GetProperty("pid").GetInt32());
        if(!string.Equals(process.ProcessName,gameName,StringComparison.OrdinalIgnoreCase))
            throw new IOException(T("targetGone"));
        return cfg with {ProcessName=gameName,Executable=gamePath,WindowKey=TitleKey(item)};
    }

    private void SelectProgram()
    {
        ComboBoxItem? match=null;
        if(processName.Length>0)
        {
            foreach(var candidate in Targets.Items.OfType<ComboBoxItem>())
            {
                if(candidate.Tag is not JsonElement item)continue;
                try
                {
                    using var process=Process.GetProcessById(item.GetProperty("pid").GetInt32());
                    if(!string.Equals(process.ProcessName,processName,StringComparison.OrdinalIgnoreCase))continue;
                    if(executable!=null && !string.Equals(process.MainModule?.FileName,executable,StringComparison.OrdinalIgnoreCase))continue;
                    match??=candidate;
                    if(windowKey==TitleKey(item)){match=candidate;break;}
                }
                catch(Exception ex) when(ex is ArgumentException or InvalidOperationException or System.ComponentModel.Win32Exception)
                { continue; }
            }
        }
        Targets.SelectedItem=match;
        if(match==null && processName.Length>0)Status.Text=T("waitingForProgram",processName);
    }

    private void Add_Click(object sender, RoutedEventArgs e)
    {
        if (gameName == null) return;
        try
        {
            Directory.CreateDirectory(ProfileDir);
            var name=gameName;
            for(int n=2;File.Exists(Path.Combine(ProfileDir,$"game-{name}.json"));n++)name=$"{gameName} ({n})";
            var cfg=WithSelectedProgram(ReadSettings()) with {AutoStart=false};
            WriteProfile(Path.Combine(ProfileDir,$"game-{name}.json"),cfg);
            Profiles.Items.Add(name);
            Profiles.SelectedItem=name;
            Status.Text=T("selected",name);
        }
        catch(Exception ex) { Status.Text = ex.Message; }
    }

    private static int Integer(NumberBox input, int fallback) =>
        double.IsFinite(input.Value) ? (int)Math.Round(Math.Clamp(input.Value,input.Minimum,input.Maximum)) : fallback;

    private Settings ReadSettings() => new(Generation.IsOn, Sharp.SelectedIndex == 0, Full.SelectedIndex == 1, Mode.SelectedIndex,
        Integer(Target,120), Fast.IsChecked == true, Ratio.SelectedIndex, SyncMode.SelectedIndex,
        Integer(Latency,1), Integer(QueueDepth,3), Gpu.SelectedIndex is 1 or 2 ? Gpu.SelectedIndex : 0, Clip.IsChecked == true,
        CursorCapture.SelectedIndex == 1, ShowFps.IsChecked == true, Pacing.SelectedIndex == 1, Sharp.SelectedIndex == 2,
        Warp.IsChecked == true, Integer(Fov,106), ToggleEnabled.IsChecked == true, ToggleKey.Text.Trim(),
        PauseEnabled.IsChecked == true, PauseKey.Text.Trim(),Sharp.SelectedIndex,(int)Strength.Value,(int)WarpStrength.Value,
        Osd.SelectedIndex,Corner.SelectedIndex,TextColor.SelectedIndex,Integer(FontSizeBox,18),(int)Alpha.Value,
        Csv.IsChecked==true,OsdEnabled.IsChecked==true,OsdKey.Text.Trim(),ThemePicker.SelectedIndex,(ScreenPicker.SelectedItem as ComboBoxItem)?.Tag as string,AutoStart.IsChecked==true,executable,CaptureApi.SelectedIndex==1,HdrOutput.IsChecked==true,CursorCapture.SelectedIndex==2,(int)CursorScale.Value,processName,windowKey,SuperResolution.IsOn,
        FrameModel.SelectedIndex, MotionSize.SelectedIndex, BlendMode.SelectedIndex,
        HudPin.IsChecked==true, Trajectory.SelectedIndex, MiddleWarp.IsChecked==true,
        RenderPath.SelectedIndex,LinearTime.SelectedIndex,MotionPasses.SelectedIndex,RepairMode.SelectedIndex,
        Smart.IsChecked==true,FollowRefresh.IsChecked==true,SceneGuard.IsChecked==true,Integer(Countdown,0),hudRegions,1,RowPickers.Select(x=>x.SelectedIndex-1).Where(i=>i>=0).Distinct().ToArray(),StaticHud.IsChecked==true,
        SelectedGpu,CaptureGpu.SelectedIndex,TransferMode.SelectedIndex,TransferSize.SelectedIndex,GpuFallback.IsChecked==true,cropRect,RenderBackend.SelectedIndex==1?1:0,Autotune.IsChecked==true,
        AnchorMode.SelectedIndex,Crosswind.IsChecked==true,Vernier.IsChecked==true,NativeHdr.IsChecked==true,Ladder.IsChecked==true,Warmup.IsChecked==true,SlicePair.IsChecked==true,EvenSource.IsChecked==true,HalfFast.IsChecked==true,AutoSpread.IsChecked==true,Arrival.IsChecked==true,
        // Stored engine 2 belongs to legacy Frayxel Performance profiles; stored FxVersion 3 is Balanced.
        FrameEngine.SelectedIndex switch { 2 => 3, 3 => 4, var i => i },FxMode.SelectedIndex,
        FxVersion.SelectedIndex switch { 1 => 3, 2 => 1, 3 => 2, _ => 0 },FxBackend.SelectedIndex,FxWide.IsChecked==true,FxPixel.IsChecked==true,FluxModel.SelectedIndex,RifeModel.SelectedIndex,AutoGrabEnabled.IsChecked==true,AutoGrabKey.Text.Trim(),GpuPriorityLevel.SelectedIndex==1?1:0);

    private void PointerChanged(object sender, SelectionChangedEventArgs e)
    {
        if(CursorScale!=null) CursorScale.IsEnabled=CursorCapture.IsEnabled && CursorCapture.SelectedIndex==2;
    }
    private void CaptureChanged(object sender, SelectionChangedEventArgs e)
    {
        if (CursorCapture == null || CaptureHelp == null || RenderBackend == null) return;
        CursorCapture.IsEnabled = CaptureApi.SelectedIndex != 1 || Full.SelectedIndex==1;
        HdrOutput.IsEnabled = CaptureApi.SelectedIndex != 1 && RenderBackend.SelectedIndex != 1;
        UpdateTransfer();
        UpdateGeneration();
        PointerChanged(sender,e);
        CaptureHelp.Visibility = CaptureApi.SelectedIndex != 1 ? Visibility.Collapsed : Visibility.Visible;
    }

    private bool updatingScale;
    private void UpdateScaling()
    {
        if (applying || updatingScale || Strength == null || ScaleHint == null) return;
        bool enabled = SuperResolution.IsOn;
        QualityMode.IsEnabled = Sharp.IsEnabled = enabled;
        Strength.IsEnabled = enabled && Sharp.SelectedIndex is 0 or 4 or 5;
        ScaleHint.Text = T(enabled ? "srHelp" : "srOff");
        updatingScale = true;
        QualityMode.SelectedIndex = (Sharp.SelectedIndex, (int)Strength.Value) switch {
            (4, 60) => 1, (0, 85) => 2, (1, _) => 3, _ => 0
        };
        updatingScale = false;
    }

    private void QualityChanged(object sender, SelectionChangedEventArgs e)
    {
        if (applying || updatingScale || QualityMode.SelectedIndex < 1) return;
        updatingScale = true;
        (Sharp.SelectedIndex, Strength.Value) = QualityMode.SelectedIndex switch {
            1 => (4, 60d), 2 => (0, 85d), _ => (1, 0d)
        };
        updatingScale = false;
        UpdateScaling();
    }

    private void ScalingToggled(object sender, RoutedEventArgs e) => UpdateScaling();
    private void FilterChanged(object sender, SelectionChangedEventArgs e) => UpdateScaling();
    private void StrengthChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e) => UpdateScaling();

    private void OutputChanged(object sender, SelectionChangedEventArgs e)
    {
        bool fullscreen = Full.SelectedIndex == 1;
        ScreenPicker.IsEnabled = Clip.IsEnabled = fullscreen;
        ShowFps.IsEnabled = !fullscreen;
        if(CursorCapture!=null && CaptureApi!=null){
            CursorCapture.IsEnabled=fullscreen || CaptureApi.SelectedIndex!=1;
            PointerChanged(sender,e);
        }
    }

    private void Apply(Settings s)
    {
        applying = true;
        PresetHint.Text=T("presetHint");
        Generation.IsOn = s.Generate;
        SelectScreen(s.Screen);
        CaptureApi.SelectedIndex=s.Dxgi?1:0;
        RenderBackend.SelectedIndex=Math.Clamp(s.Backend,0,1);
        HdrOutput.IsChecked=s.Hdr;
        windowKey=s.WindowKey;
        executable=s.Executable;
        processName=s.ProcessName??"";
        ShowBinding();
        AutoStart.IsEnabled=Profiles.SelectedIndex>0 && processName.Length>0;
        AutoStart.IsChecked=AutoStart.IsEnabled && s.AutoStart;
        SuperResolution.IsOn=s.SuperResolutionEnabled;
        Strength.Value=s.Strength;
        WarpStrength.Value=s.WarpStrength;
        StaticHud.IsChecked=s.StaticHud;
        var rows=s.Rows is {Length:>0}?s.Rows:[0,1,2,3];
        for(int i=0;i<4;i++)RowPickers[i].SelectedIndex=i<rows.Length?Math.Clamp(rows[i]+1,0,8):0;
        Osd.SelectedIndex=Math.Clamp(s.Osd,0,2);
        Corner.SelectedIndex=Math.Clamp(s.Corner,0,3);
        TextColor.SelectedIndex=Math.Clamp(s.Color,0,2);
        FontSizeBox.Value=s.Font;
        Alpha.Value=s.Alpha;
        Csv.IsChecked=s.Csv;
        OsdEnabled.IsChecked=s.OsdEnabled;
        OsdKey.Text=s.OsdKey ?? "F10";
        AutoGrabEnabled.IsChecked=s.AutoGrabEnabled;
        AutoGrabKey.Text=s.AutoGrabKey ?? "F11";
        if (!originalGpuPriority.HasValue)
            GpuPriorityLevel.SelectedIndex = Math.Clamp(s.GpuPriorityLevel, 0, 1);
        Sharp.SelectedIndex = s.Filter is >=0 and <=6 ? s.Filter : s.Nearest ? 2 : s.Sharp ? 0 : 1;
        Pacing.SelectedIndex = s.Responsive ? 1 : 0;
        Full.SelectedIndex = s.Full ? 1 : 0;
        SyncModeChoices(s.FrameEngine != 4);
        Mode.SelectedIndex = s.FrameEngine == 4 && s.Mode == 4 ? 1 : Math.Clamp(s.Mode,0,s.FrameEngine == 4 ? 3 : 4);
        Target.Value = s.Target;
        Fast.IsChecked = s.Fast;
        Ratio.SelectedIndex = Math.Clamp(s.Ratio,0,4);
        SyncMode.SelectedIndex = Math.Clamp(s.Sync,0,2);
        Latency.Value = Math.Clamp(s.Latency, 1, 3);
        QueueDepth.Value = s.Depth;
        ShowGpu(s.Gpu,s.GpuId);
        CaptureGpu.SelectedIndex=Math.Clamp(s.CaptureCard,0,2);
        TransferMode.SelectedIndex=Math.Clamp(s.Transfer,0,2);
        TransferSize.SelectedIndex=Math.Clamp(s.TransferLimit,0,2);
        GpuFallback.IsChecked=s.FallbackEnabled;
        UpdateTransfer();
        Clip.IsChecked = s.Clip;
        CursorCapture.SelectedIndex=s.Cursor?1:s.Independent?2:0;
        CursorScale.Value=Math.Clamp(s.PointerScale,50,300);
        ShowFps.IsChecked = s.Show;
        Warp.IsChecked = s.Warp;
        Fov.Value = s.Fov;
        ToggleEnabled.IsChecked = s.ToggleEnabled;
        ToggleKey.Text = s.ToggleKey ?? "F8";
        PauseEnabled.IsChecked = s.PauseEnabled;
        PauseKey.Text = s.PauseKey ?? "F9";
        // Early Frayxel profiles stored Performance as engine index 2.
        FrameEngine.SelectedIndex = s.FrameEngine switch { 3 => 2, 4 => 3, _ => Math.Clamp(s.FrameEngine,0,1) };
        FluxModel.SelectedIndex = Math.Clamp(s.FluxModel,0,FluxModels.Length-1);
        RifeModel.SelectedIndex = Math.Clamp(s.RifeModel,0,RifeModels.Length-1);
        FxVersion.SelectedIndex = s.FrameEngine==2 ? 2 : s.FxVersion switch { 3 => 1, 1 => 2, 2 => 3, _ => 0 };
        FxBackend.SelectedIndex = Math.Clamp(s.FxBackend,0,2);
        FxWide.IsChecked=s.FxWide;
        FxPixel.IsChecked=s.FxPixel;
        FxMode.SelectedIndex = Math.Clamp(s.FxMode,0,5);
        FrameModel.SelectedIndex = Math.Clamp(s.FrameModel,0,2);
        MotionSize.SelectedIndex = Math.Clamp(s.MotionSize,0,9);
        BlendMode.SelectedIndex = Math.Clamp(s.BlendMode,0,2);
        HudPin.IsChecked = s.HudPin;
        Trajectory.SelectedIndex = Math.Clamp(s.Trajectory,0,2);
        MiddleWarp.IsChecked = s.MiddleWarp;
        RenderPath.SelectedIndex=Math.Clamp(s.RenderPath,0,2);
        LinearTime.SelectedIndex=Math.Clamp(s.LinearTime,0,2);
        MotionPasses.SelectedIndex=Math.Clamp(s.MotionPasses,0,4);
        RepairMode.SelectedIndex=Math.Clamp(s.RepairMode,0,3);
        SceneGuard.IsChecked=s.SceneGuard;
        Autotune.IsChecked=s.Autotune;
        AnchorMode.SelectedIndex=Math.Clamp(s.AnchorMode,0,3);
        Crosswind.IsChecked=s.Crosswind;
        Vernier.IsChecked=s.Vernier;
        NativeHdr.IsChecked=s.NativeHdr;
        Ladder.IsChecked=s.Ladder;
        Warmup.IsChecked=s.Warmup;
        SlicePair.IsChecked=s.SlicePair;
        EvenSource.IsChecked=s.EvenSource;
        HalfFast.IsChecked=s.HalfFast;
        AutoSpread.IsChecked=s.AutoSpread;
        Arrival.IsChecked=s.Arrival;
        Smart.IsChecked=s.Smart;
        FollowRefresh.IsChecked=s.FollowRefresh;
        Countdown.Value=Math.Clamp(s.Countdown,0,15);
        hudRegions=(s.Regions??[]).Where(r=>r is {Length:4} && r[0]>=0 && r[1]>=0 && r[2]<=10000 && r[3]<=10000 && r[0]<r[2] && r[1]<r[3]).Take(16).ToArray();
        UpdateRegionTitle();
        cropRect=NormalizeCrop(s.Crop);
        UpdateCropSummary();
        applying = false;
        UpdateGeneration();
        UpdateScaling();
        BindKeys();
    }

    private void BindKeys()
    {
        if (keys == null || applying || closed) return;
        KeyStatus.Text = keys.Bind(ToggleEnabled.IsChecked == true,ToggleKey.Text.Trim(),
            PauseEnabled.IsChecked == true,PauseKey.Text.Trim(),OsdEnabled.IsChecked==true,OsdKey.Text.Trim(),
            AutoGrabEnabled.IsChecked==true,AutoGrabKey.Text.Trim());
    }

    private void KeysChanged(object sender,RoutedEventArgs e) => BindKeys();
    private void KeyTextChanged(object sender,TextChangedEventArgs e) => BindKeys();

    private async void Shortcut(string command)
    {
        if(command=="restore"){if(tray.Window!=0)RestoreTray();return;}
        if(command=="tray_menu"){if(tray.Window!=0)ShowTrayMenu();return;}
        if (closed || editing) return;
        if (command == "auto_grab")
        {
            if (countdownCancel != null) { countdownCancel.Cancel(); return; }
            if (busy) return;
            if (running)
            {
                await Execute(async () => Display(await Request("stop")));
                return;
            }
            nint fg = GetForegroundWindow();
            if (fg != 0)
            {
                nint root = GetAncestor(fg, 2);
                if (root != 0) fg = root;
            }
            GetWindowThreadProcessId(fg, out uint fgPid);
            bool externalForeground = fg != 0 && fgPid != 0 && fgPid != (uint)Environment.ProcessId;
            await RunAutoGrabStart(externalForeground ? 0 : 5);
            return;
        }
        if (Targets.SelectedItem == null || (command != "toggle" && !running)) return;
        if (busy) return;
        await Execute(async () => Display(await Request(command != "toggle" ? command : running ? "stop" : "start")));
    }

    private async void Pause_Click(object sender,RoutedEventArgs e) =>
        await Execute(async () => Display(await Request("toggle_pause")));

    private void LoadProfile()
    {
        try
        {
            if(Profiles.SelectedItem is string name){Apply(ReadProfile(name));return;}
            var path = ProfileFile;
            if (!File.Exists(path)) path = Path.Combine(ProfileDir, "default.json");
            var loaded = File.Exists(path) ? LoadSafe(path) : new Settings();
            // Default profile is global and should never keep a bound game window across restarts.
            Apply(loaded with { ProcessName = "", Executable = null, WindowKey = null, AutoStart = false });
        }
        catch (Exception ex) { Apply(new()); Status.Text = ex.Message; }
    }

    private void Save_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Directory.CreateDirectory(ProfileDir);
            var cfg = Profiles.SelectedIndex > 0
                ? WithSelectedProgram(ReadSettings())
                : ReadSettings() with { ProcessName = "", Executable = null, WindowKey = null, AutoStart = false };
            WriteProfile(ProfileFile,cfg);
            executable=cfg.Executable;
            processName=cfg.ProcessName??"";
            windowKey=cfg.WindowKey;
            ShowBinding();
            UpdateButtons();
            Status.Text = T("saved");
            PresetHint.Text=T("presetHint");
        }
        catch(Exception ex) { Status.Text = ex.Message; }
    }

    private void Reset_Click(object sender, RoutedEventArgs e) => Apply(new(Executable:executable,ProcessName:processName,WindowKey:windowKey));
    private void ModeChanged(object sender, SelectionChangedEventArgs e)
    {
        UpdateGeneration();
    }
    private async void ProfileChanged(object sender, SelectionChangedEventArgs e)
    {
        if (Profiles.SelectedIndex < 0) { Profiles.SelectedIndex = 0; return; }
        LoadProfile();
        if(busy || editing || keys==null || engine==null)SelectProgram();
        else await Execute(LoadWindows);
        UpdateButtons();
    }

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(nint hwnd);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern nint GetForegroundWindow();
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern nint GetAncestor(nint hwnd, uint gaFlags);
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(nint hwnd, out uint processId);

    private void Disconnect()
    {
        var p = engine;
        engine = null;
        originalGpuPriority = null;
        SyncGpuSwitch();
        GpuPriority.IsEnabled = GpuPriorityLevel.IsEnabled = false;
        if (p == null) return;
        try
        {
            p.StandardInput.Close();
            if (!p.HasExited && !p.WaitForExit(300)) p.Kill(true);
        }
        catch (InvalidOperationException) { }
        finally { p.Dispose(); }
    }

    private void UpdateButtons()
    {
        AddProfile.IsEnabled = !busy && !running && !editing && gameName != null;
        BindCurrent.IsEnabled=Profiles.SelectedIndex>0 && gameName!=null;
        BindExe.IsEnabled=Profiles.SelectedIndex>0;
        Unbind.IsEnabled=Profiles.SelectedIndex>0 && processName.Length>0;
        Menuremove.IsEnabled=Menurename.IsEnabled=Profiles.SelectedIndex>0;
        Manage.IsEnabled=Profiles.IsEnabled = SaveProfile.IsEnabled = ResetProfile.IsEnabled = !busy && !running && !editing;
        AutoGrabStart.IsEnabled=Refresh.IsEnabled=Targets.IsEnabled=GameOptions.IsEnabled=!busy && !running && !editing;
        AutoStart.IsEnabled=!busy && !running && !editing && Profiles.SelectedIndex>0 && (gameName!=null || processName.Length>0);
        Action.IsEnabled = !busy && !editing && (running || Targets.SelectedItem != null);
        GpuPriority.IsEnabled = GpuPriorityLevel.IsEnabled = !busy && !editing && !changingGpuPriority && engine is { HasExited: false };
        PauseButton.IsEnabled = running && !busy;
        UpdateCropSummary();
        if(countdownCancel!=null){Action.IsEnabled=true;Action.Content=T("cancel");return;}
        Action.Content = running ? T("stop") : T("start");
    }

    // Serialize pipe reads without disabling the controls on every status tick.
    private Task? poll;
    private async Task PollStatus()
    {
        if (busy || closed || poll != null || !running) return;
        poll = ReadStatus();
        try { await poll; }
        finally { poll = null; }
    }

    private DateTime lastRecovery;
    private async Task ReadStatus()
    {
        try
        {
            var snapshot = await Request("status");
            if (!closed) Display(snapshot);
        }
        catch (Exception ex)
        {
            if (closed) return;
            timer.Stop();
            running = false;
            LogEngine(ex.ToString());
            ErrorLogs.Visibility = Visibility.Visible;
            Status.Text = T("failure", ex.Message);
            var previous=(Targets.SelectedItem as ComboBoxItem)?.Tag as JsonElement?;
            Disconnect();
            loadCounter?.Dispose();loadCounter=null;
            if(previous is JsonElement source && DateTime.UtcNow-lastRecovery>TimeSpan.FromSeconds(60)){
                lastRecovery=DateTime.UtcNow;
                busy=true;
                try{
                    await LoadWindows();
                    var match=Targets.Items.OfType<ComboBoxItem>().FirstOrDefault(x=>x.Tag is JsonElement t &&
                        t.GetProperty("pid").GetInt32()==source.GetProperty("pid").GetInt32() &&
                        t.GetProperty("hwnd").GetString()==source.GetProperty("hwnd").GetString());
                    if(match!=null&&!closed){
                        Targets.SelectedItem=match;
                        Display(await Request("start",ReadSettings() with{Countdown=0}));
                    }
                }catch(Exception failure){Disconnect();Status.Text=T("failure",failure.Message);}
                finally{busy=false;}
            }
        }
        finally { if (!closed) UpdateButtons(); }
    }

    private async Task Execute(Func<Task> operation)
    {
        if (busy || closed) return;
        busy = true;
        UpdateButtons();
        try
        {
            if (poll != null)
            {
                await poll;
                if (closed || !running) return;
            }
            await operation();
        }
        catch (Exception ex) when (!closed)
        {
            timer.Stop();
            running = false;
            LogEngine(ex.ToString());
            ErrorLogs.Visibility = Visibility.Visible;
            Status.Text = T("failure", ex.Message);
            Targets.Items.Clear();
            Disconnect();
        }
        catch (Exception) when (closed) { }
        finally { busy = false; if (!closed) UpdateButtons(); }
    }

    private async Task LoadWindows()
    {
        if (engine is not { HasExited: false })
        {
            Disconnect();
            var info = new ProcessStartInfo(GpuScheduling.EnginePath)
            {
                WorkingDirectory = AppContext.BaseDirectory, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
                StandardErrorEncoding = Encoding.UTF8, StandardOutputEncoding = Encoding.UTF8, StandardInputEncoding = new UTF8Encoding(false)
            };
            engine = Process.Start(info) ?? throw new IOException(T("launch"));
            engine.ErrorDataReceived += (_, e) => { if (e.Data is { Length: > 0 } line) LogEngine(line); };
            engine.BeginErrorReadLine();
            var ready = await Read(engine);
            if (ready.GetProperty("event").GetString() != "ready" ||
                (await Request("hello")).GetProperty("protocol").GetInt32() != 1)
                throw new IOException(T("protocol"));
        }
        RefreshScreens();
        await RefreshAdapters();
        var list = await Request("list_windows");
        lastState = null;
        var entries = new List<(JsonElement Item, nint Hwnd, int Pid, string Label)>();
        foreach (var item in list.GetProperty("windows").EnumerateArray())
        {
            var pid = item.GetProperty("pid").GetInt32();
            if (pid == Environment.ProcessId) continue;
            nint hwnd = ulong.TryParse(item.GetProperty("hwnd").GetString(), out var raw)
                ? unchecked((nint)(nuint)raw)
                : 0;
            entries.Add((item, hwnd, pid, $"{item.GetProperty("title")}  ·  {pid}"));
        }
        var icons = await Task.Run(() => entries.Select(e => WindowIcons.CapturePixels(e.Hwnd, e.Pid)).ToArray());
        if (closed) return;
        Targets.Items.Clear();
        for (int i = 0; i < entries.Count; i++)
        {
            var e = entries[i];
            var pixels = icons[i].Pixels ?? WindowIcons.CaptureShellPixels(icons[i].FallbackExe);
            var comboItem = new ComboBoxItem
            {
                Content = WindowIcons.CreateRow(pixels, e.Label),
                Tag = e.Item,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
            };
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(comboItem, e.Label);
            ToolTipService.SetToolTip(comboItem, e.Label);
            Targets.Items.Add(comboItem);
        }
        ErrorLogs.Visibility = Visibility.Collapsed;
        Status.Text = T("ready", Targets.Items.Count);
        SelectProgram();
        metrics = T("hint");
    }

    private static async Task<JsonElement> Read(Process p)
    {
        var line = await p.StandardOutput.ReadLineAsync().WaitAsync(TimeSpan.FromSeconds(10));
        using var doc = JsonDocument.Parse(line ?? throw new IOException(T("exited")));
        return doc.RootElement.Clone();
    }

    private async Task<JsonElement> Request(string command, Settings? settings=null)
    {
        var p = engine ?? throw new IOException(T("disconnected"));
        var id = ++sequence;
        var target = (Targets.SelectedItem as ComboBoxItem)?.Tag as JsonElement?;
        var cfg = settings??ReadSettings();
        // Apply session constraints without replacing saved FlyHigh or display settings.
        bool fx = cfg.Generate && cfg.FrameEngine is 1 or 2;
        bool flux = cfg.FrameEngine==3;
        bool rife = cfg.Generate && cfg.FrameEngine==4;
        bool ai = fx && cfg.FxVersion==2;
        bool balanced = fx && !ai && cfg.FrameEngine!=2 && cfg.FxVersion==3;
        bool dx11 = fx && (ai || cfg.FxBackend==1);
        bool fxAdaptive = fx && !ai && cfg.FxMode == 5;
        bool fxHdr = fx && cfg.Hdr && !cfg.Dxgi && !ai && cfg.FxBackend != 2;
        if (fx) cfg = cfg with { Backend=!ai && cfg.FxBackend==2 ? 1 : 0, Hdr=fxHdr, Warp=false, Autotune=false, Smart=false,
            Mode=fxAdaptive ? 1 : 0, FollowRefresh=fxAdaptive && cfg.FollowRefresh };
        if (rife) cfg = cfg with { Hdr=false, Warp=false, Autotune=false, Smart=false, Mode=cfg.Mode==4 ? 1 : cfg.Mode };
        if (!cfg.SuperResolutionEnabled) cfg = cfg with { Filter=1, Sharp=false, Nearest=false, Strength=0 };
        if(command=="start" && cfg.Countdown>0 && !await WaitToStart(cfg.Countdown))
            return JsonSerializer.SerializeToElement(new {state="idle"});
        if(command=="start") logFile=cfg.Csv ? Path.Combine(LogsDir,$"{DateTime.Now:yyyyMMdd-HHmmss-fff}.csv") : null;
        if (command == "start" && (cfg.Full || cfg.Dxgi) && target.HasValue)
            SetForegroundWindow(nint.Parse(target.Value.GetProperty("hwnd").GetString()!));
        var request = JsonSerializer.Serialize(new {
            id, command, preview = new[]{T("previewTitle"),T("input"),T("output")}, hwnd = target?.GetProperty("hwnd").GetString(), pid = target?.GetProperty("pid").GetInt32(),
            hdr=cfg.Hdr && !cfg.Dxgi && cfg.Backend != 1,dxgi=cfg.Dxgi,screen=cfg.Screen,osd=cfg.Osd,osd_rows=cfg.Rows,static_hud=cfg.StaticHud,corner=cfg.Corner,color=cfg.Color,font=cfg.Font,opacity=cfg.Alpha,
            strength=cfg.Strength/100.0,filter=cfg.Filter,warp_strength=cfg.WarpStrength/100.0,
            responsive = cfg.Responsive, nearest = cfg.Nearest, factor = fx ? (ai ? 2 : fxAdaptive ? 6 : Math.Clamp(cfg.FxMode, 0, 4) + 2) : cfg.Mode switch { 2 => 3, 3 => 4, _ => 2 },
            warp = cfg.Warp, fov = cfg.Fov, pacer = cfg.Mode == 4, fg = cfg.Generate, sharp = cfg.Sharp, full = cfg.Full, adaptive = cfg.Mode == 1,
            fg_engine = fx ? "frayxel" : rife ? "rife" : flux ? "fluxscale" : "flyhigh", fx_performance = fx && (cfg.FrameEngine==2 || cfg.FxVersion==1),
            fx_balanced=balanced, fx_dx11=dx11, fx_ai=ai, fx_wide=fx && !ai && cfg.FxWide, fx_pixel=dx11 && !ai && !balanced && !fxHdr && !fxAdaptive && cfg.FxPixel,
            model = rife ? RifeModels[cfg.RifeModel] : flux ? FluxModels[cfg.FluxModel] : new[]{"flyhighfg","flyhighfg2","flyhighfg2s"}[cfg.FrameModel],
            @internal = new[]{0,2,360,480,600,800,1,288,240,192}[cfg.MotionSize],
            blend = new[]{"fh_v1","soft","decisive"}[cfg.BlendMode],
            fast_render=OverrideFlag(cfg.RenderPath),linear=OverrideFlag(cfg.LinearTime),
            anchor=new[]{"auto","hold","contours","off"}[cfg.AnchorMode],
            crosswind=cfg.Crosswind,
            vernier=cfg.Vernier,
            native_hdr=cfg.NativeHdr,
            ladder=cfg.Ladder,
            warmup=cfg.Warmup,
            slice_pair=cfg.SlicePair,
            even_source=cfg.EvenSource,
            half_fast=cfg.HalfFast,
            auto_spread=cfg.AutoSpread,
            arrival=cfg.Arrival,
            passes=cfg.MotionPasses-1,repair=cfg.RepairMode-1,scene=cfg.SceneGuard,
            smart=cfg.Smart,follow_refresh=cfg.FollowRefresh,regions=cfg.Regions,crop=cfg.Crop,
            pin = cfg.HudPin, middles = cfg.MiddleWarp,
            contrail = new[]{"auto","on","off"}[cfg.Trajectory],
            target = cfg.Target, fast = cfg.Fast, ratio = new double[]{0,1,1.5,2,-1}[cfg.Ratio],
            vrr = cfg.Sync == 2, nosync = cfg.Sync == 1, latency = cfg.Latency, queue = cfg.Depth,
            gpu=Selector(cfg),backend=cfg.Backend==1?"vulkan":"dx12",autotune=cfg.Autotune,tune_cache=Path.Combine(Path.GetDirectoryName(ProfileDir)!,"TuneCache"),capture_gpu=cfg.Dxgi?1:cfg.CaptureCard,
            transfer=cfg.Transfer,transfer_size=cfg.TransferLimit,gpu_fallback=cfg.FallbackEnabled,
            independent=cfg.Independent && (!cfg.Dxgi || cfg.Full),cursor_scale=cfg.PointerScale/100.0,clip = cfg.Clip, cursor = cfg.Cursor, show = cfg.Show
        });
        if (command == "start")
        {
            samples.Clear();lastSample=-1;loggedFrame=-1;
            liveData=""; metrics=""; sessionInfo=""; resolutionInfo="";
            LogNotice.Text = "";
            var options = System.Text.Json.Nodes.JsonNode.Parse(request)!.AsObject();
            foreach (var key in new[] { "hwnd", "pid", "preview", "tune_cache" }) options.Remove(key);
            LogEngine($"capture={(cfg.Dxgi ? "DXGI" : "WGC")} {options.ToJsonString()}");
        }
        await p.StandardInput.WriteLineAsync(request);
        var reply = await Read(p);
        if (reply.GetProperty("id").GetInt32() != id) throw new IOException(T("sequence"));
        if (!reply.GetProperty("ok").GetBoolean())
            throw new IOException(EngineText(reply.GetProperty("error").GetProperty("message").GetString()));
        return reply.GetProperty("result");
    }

    private string? logFile;
    private long loggedFrame=-1;
    private void ThemeChanged(object sender,SelectionChangedEventArgs e)
    {
        RootLayout.RequestedTheme=ThemePicker.SelectedIndex switch {1=>ElementTheme.Light,2=>ElementTheme.Dark,_=>ElementTheme.Default};
        refreshDiagnostics?.Invoke();
        refreshCropTheme?.Invoke();
        if(!applying && ThemePicker.SelectedIndex>=0) SaveAppearance();
    }

    private static string CsvField(JsonElement data, string key)
    {
        var group = key.Split('_',2)[0];
        if(group=="bypass")group="bypass_reasons";
        if (key!="generation_rate" && (group is "pacer" or "generation" or "bypass_reasons"))
        {
            if (data.TryGetProperty(group, out var pacer) && pacer.ValueKind == JsonValueKind.Object
                && pacer.TryGetProperty(key[(key.IndexOf('_')+1)..], out var v) && v.ValueKind != JsonValueKind.Null)
                return v.ValueKind == JsonValueKind.Number && key == "pacer_pressure"
                    ? v.GetDouble().ToString("0.###", System.Globalization.CultureInfo.InvariantCulture)
                    : v.GetRawText();
            return "";
        }
        return data.TryGetProperty(key, out var prop) && prop.ValueKind != JsonValueKind.Null ? prop.GetRawText() : "";
    }

    private void LogSample(JsonElement data)
    {
        if(logFile==null || data.GetProperty("frames").GetInt64()==loggedFrame)return;
        try{
            Directory.CreateDirectory(Path.GetDirectoryName(logFile)!);
            string[] fields={
                "frames","generated","fps","output_fps","capture_ms","work_ms","delay_ms","surface_p95_ms",
                "skipped","depth","desktop_merged","cross_gpu","transfer_path","input_gbps","gpu_fallback",
                "queue_ms","copy_ms","gpu_copy_ms","scene_wait_ms","scene_missed","overload","pacing_ms","invalid_capture_samples","invalid_delay_samples","bypassed","generation_rate","interpolated_inputs","bypass_target","bypass_drain","bypass_cooldown","bypass_late","bypass_deadline","bypass_cut","bypass_shed","bypass_no_pair","bypass_pacer",
                "max_dt_ms","max_capture_ms","max_work_ms","max_surface_ms","resets","stutters",
                "pacer_factor","pacer_dropped","pacer_held","pacer_pressure","pacer_reason","pacer_monitor_hz",
                "pacer_capacity_hz","pacer_display_ms","pacer_policy_source_hz","pacer_pair_ms","pacer_mid_ms",
                "generation_model","generation_width","generation_height","generation_blend","generation_pin",
                "generation_contrail","generation_precise","generation_middles",
                "generation_anchor","generation_crosswind","generation_vernier","generation_native_hdr","generation_pairs_sliced","generation_memory_mib",
                "received_fps","generated_fps","interval_ms","low_fps","gpu_pair_ms","gpu_mid_ms",
                "memory_mib","budget_mib","monitor_hz","target_fps","cuts","adjustments","shed","regions","gpu_busy","adapter_busy","dedicated_mib","capacity_mib","gpu_pressure","memory_pressure"
            };
            using var writer=new StreamWriter(logFile,true);
            if(writer.BaseStream.Length==0)writer.WriteLine("utc,"+string.Join(",",fields));
            writer.WriteLine(DateTime.UtcNow.ToString("O")+","+string.Join(",",fields.Select(k=>k=="gpu_busy"?gpuBusy?.ToString("F1",System.Globalization.CultureInfo.InvariantCulture)??"":CsvField(data,k))));
            loggedFrame=data.GetProperty("frames").GetInt64();
        }catch(Exception ex) when(ex is IOException or UnauthorizedAccessException){logFile=null;Status.Text=ex.Message;}
    }

    private void Display(JsonElement data)
    {
        if (data.GetProperty("state").GetString() == "error" && !data.Equals(lastState))
            LogEngine(data.GetRawText());
        lastState=data;
        var state = data.GetProperty("state").GetString();
        ErrorLogs.Visibility = state == "error" ? Visibility.Visible : Visibility.Collapsed;
        running = state is "starting" or "running" or "paused" or "resuming";
        if (running) timer.Start(); else timer.Stop();
        var manual = state == "paused" && data.TryGetProperty("manual", out var flag) && flag.GetBoolean();
        PauseButton.Content = manual ? T("resume") : T("pause");
        Status.Text = state switch {
            "running" => T("running", data.GetProperty("depth"), data.GetProperty("width"), data.GetProperty("height"), data.GetProperty("gpu")),
            "paused" => manual ? T("manual") : T("paused"),
            "resuming" => T("resuming"),
            "starting" => T(data.TryGetProperty("warming",out var warming) && warming.ValueKind==JsonValueKind.True ? "warming" : "starting"),
            "error" => EngineText(data.GetProperty("message").GetString()),
            _ => T("idle")
        };
        // Focus changes and manual pauses carry no new performance sample.
        if (state is "paused" or "resuming")
        {
            refreshDiagnostics?.Invoke();
        refreshCropTheme?.Invoke();
            return;
        }
        if (state == "running" && data.TryGetProperty("output_scale", out var factor))
        {
            int w = data.GetProperty("width").GetInt32(), h = data.GetProperty("height").GetInt32();
            float k = factor.GetSingle();
            resolutionInfo = T("resolutionInfo", w, h, MathF.Round(w*k, MidpointRounding.AwayFromZero),
                MathF.Round(h*k, MidpointRounding.AwayFromZero), k);
        }
        else if (state == "starting")
        {
            liveData = ""; metrics = ""; sessionInfo = ""; resolutionInfo = "";
        }
        else if (sessionInfo.Length == 0)
        {
            resolutionInfo = T("resolutionHint");
        }
        if(!running){loadCounter?.Dispose();loadCounter=null;}
        if (state == "running")
        {
            string M(string key) => data.TryGetProperty(key, out var v) && v.ValueKind == JsonValueKind.Number
                ? v.GetDouble().ToString("0.0") : "—";
            metrics = T("stats", data.GetProperty("fps"), data.GetProperty("output_fps"), data.GetProperty("generated"), data.GetProperty("skipped"), M("delay_ms"), M("capture_ms"), M("work_ms"), M("pacing_ms"), data.GetProperty("bypassed"), M("queue_ms"), M("copy_ms"), M("surface_ms"), M("surface_per_output_ms"), M("surface_p95_ms"));
            int invalidCapture = data.TryGetProperty("invalid_capture_samples", out var ic) && ic.ValueKind == JsonValueKind.Number ? ic.GetInt32() : 0;
            int invalidDelay = data.TryGetProperty("invalid_delay_samples", out var id) && id.ValueKind == JsonValueKind.Number ? id.GetInt32() : 0;
            if (invalidCapture > 0 || invalidDelay > 0)
                metrics += "\n" + T("invalidTimingSamples", invalidCapture, invalidDelay);
        }
        if(state=="running") {
            Track(data);
            ReportLive(data);
            LogSample(data);
            if(data.TryGetProperty("pacer",out var pacer) && pacer.ValueKind==JsonValueKind.Object)
                metrics += "\n"+PacerSummary(pacer);
            if(data.TryGetProperty("generation",out var g) && g.ValueKind==JsonValueKind.Object)
            {
                if(g.TryGetProperty("engine",out var fgEngine) && fgEngine.GetString()=="frayxel")
                    resolutionInfo += " · "+g.GetProperty("model")+" · "+g.GetProperty("api").GetString()?.ToUpperInvariant()
                        +(g.TryGetProperty("adaptive",out var fxAd)&&fxAd.ValueKind==JsonValueKind.True ? " · "+T("fxAdaptive") : " ×"+g.GetProperty("factor"));
                else
                    resolutionInfo += " · "+T("motionStats",g.GetProperty("model"),g.GetProperty("width"),g.GetProperty("height"));
                if(g.TryGetProperty("memory_mib",out var mib))
                {
                    resolutionInfo+="\n"+T("streamMemory",mib);
                    if(g.TryGetProperty("pairs_sliced",out var sliced)) resolutionInfo+=" · "+T("sliceCount",sliced);
                    if(g.TryGetProperty("duplicates",out var dups) && dups.GetInt32()>0) resolutionInfo+=" · "+T("rifeDedup",dups);
                }
                foreach(var (key,label) in new[]{("crosswind","Crosswind"),("vernier","Vernier"),("native_hdr","HDR FP16")})
                    if(g.TryGetProperty(key,out var active)&&active.ValueKind==JsonValueKind.True) resolutionInfo+=" · "+label;
            }
            sessionInfo=Status.Text;
            Status.Text=T("debugRunning");
            sessionInfo+="  ·  "+data.GetProperty("capture_api").GetString();
            if(data.TryGetProperty("backend",out var bk) && bk.GetString() is {Length:>0} bkName)
                sessionInfo+="  ·  "+bkName+(data.TryGetProperty("coop",out var coop)&&coop.ValueKind==JsonValueKind.True?" (Tensor Core)":"");
            if(data.GetProperty("hdr").GetBoolean()) sessionInfo+="  ·  scRGB";
            if(data.TryGetProperty("gpu_fallback",out var retry)&&retry.ValueKind==JsonValueKind.True) sessionInfo+="  ·  "+T("gpuRetried");
            if(data.GetProperty("cross_gpu").GetBoolean()) sessionInfo+="  ·  "+T("crossGpu");
        }
        if (state=="running" && data.TryGetProperty("warped",out var warped) && warped.ValueKind==JsonValueKind.Number)
            metrics += T("warpStats", warped, data.GetProperty("warp_cpu_ms"));
        refreshDiagnostics?.Invoke();
        refreshCropTheme?.Invoke();
    }

    private void SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        gameName = gamePath = null;
        if (Targets.SelectedItem is ComboBoxItem { Tag: JsonElement item })
        {
            try
            {
                using var game = Process.GetProcessById(item.GetProperty("pid").GetInt32());
                gameName = game.ProcessName;
                gamePath = game.MainModule?.FileName;
            }
            catch (Exception ex) { Status.Text = ex.Message; }
        }
        UpdateButtons();
    }
    private async void Refresh_Click(object sender, RoutedEventArgs e) => await Execute(LoadWindows);
    private async void AutoGrabStart_Click(object sender, RoutedEventArgs e)
    {
        if (countdownCancel != null) { countdownCancel.Cancel(); return; }
        await RunAutoGrabStart(5);
    }

    private async Task RunAutoGrabStart(int countdownSeconds)
    {
        await Execute(async () =>
        {
            if (countdownSeconds > 0 && !await WaitToStart(countdownSeconds, "autoGrabCounting"))
            {
                Status.Text = T("autoGrabCancelled");
                return;
            }
            nint fg = GetForegroundWindow();
            if (fg != 0)
            {
                nint root = GetAncestor(fg, 2);
                if (root != 0) fg = root;
            }
            GetWindowThreadProcessId(fg, out uint fgPid);
            await LoadWindows();
            if (closed) return;
            if (fg == 0 || fgPid == 0 || fgPid == (uint)Environment.ProcessId)
            {
                Status.Text = T("autoGrabNone");
                return;
            }
            string fgHwnd = ((ulong)(nuint)fg).ToString();
            var items = Targets.Items.OfType<ComboBoxItem>().ToList();
            var match = items.FirstOrDefault(x => x.Tag is JsonElement t && t.GetProperty("hwnd").GetString() == fgHwnd)
                ?? items.FirstOrDefault(x => x.Tag is JsonElement t && t.GetProperty("pid").GetInt32() == (int)fgPid);
            if (match == null)
            {
                Status.Text = T("autoGrabNone");
                return;
            }
            Targets.SelectedItem = match;
            Display(await Request("start", ReadSettings() with { Countdown = 0 }));
        });
    }
    private async void Action_Click(object sender, RoutedEventArgs e)
    {
        if(countdownCancel!=null){countdownCancel.Cancel();return;}
        await Execute(async () => Display(await Request(running ? "stop" : "start")));
    }
}
