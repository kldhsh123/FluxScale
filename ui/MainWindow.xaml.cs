using System.Diagnostics;
using System.Text;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow : Window
{
    private Hotkeys? keys;
    private bool applying;
    private Process? engine;
    private int sequence;
    private bool running, busy, closed;
    private readonly DispatcherTimer timer = new() { Interval = TimeSpan.FromMilliseconds(500) };

    public MainWindow()
    {
        InitializeComponent();
        InitLanguages();
        AppWindow.SetIcon(LogoPath);
        InitAppearance();
        _ = UpdateStartup();
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1160, 900));
        keys = new Hotkeys(WinRT.Interop.WindowNative.GetWindowHandle(this),
            pause => DispatcherQueue.TryEnqueue(() => Shortcut(pause)));
        Closed += (_, _) => { closed = true; RemoveTray();watcher.Stop();timer.Stop(); keys.Dispose(); Disconnect(); };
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
        _ = Execute(LoadWindows);
    }

    private sealed record Settings(bool Generate = true, bool Sharp = true, bool Full = true,
        int Mode = 0, int Target = 120, bool Fast = false, int Ratio = 0,
        int Sync = 0, int Latency = 1, int Depth = 3, int Gpu = 0, bool Clip = false,
        bool Cursor = false, bool Show = true, bool Responsive = false, bool Nearest = false,
        bool Warp = false, int Fov = 106, bool ToggleEnabled = false, string ToggleKey = "F8",
        bool PauseEnabled = false, string PauseKey = "F9", int Filter = -1, int Strength = 85, int WarpStrength = 100,
        int Osd = 0,int Corner = 0,int Color = 0,int Font = 18,int Alpha = 75,bool Csv = false,
        bool OsdEnabled = false, string OsdKey = "F10", int Theme = 0, string? Screen=null,bool AutoStart=false,string? Executable=null,bool Dxgi=false,bool Hdr=false,bool Independent=false,int PointerScale=100,string? ProcessName=null,string? WindowKey=null,bool SuperResolutionEnabled=true);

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
            File.WriteAllText(Path.Combine(ProfileDir,$"game-{name}.json"),JsonSerializer.Serialize(cfg));
            Profiles.Items.Add(name);
            Profiles.SelectedItem=name;
            Status.Text=T("selected",name);
        }
        catch(Exception ex) { Status.Text = ex.Message; }
    }

    private int uniformLatency = 1;

    private void PacingChanged(object sender, SelectionChangedEventArgs e)
    {
        if (Latency == null || applying) return;
        if (Latency.IsEnabled) uniformLatency = Integer(Latency, 1);
        UpdateLatency();
    }

    private void UpdateLatency()
    {
        bool responsive = Pacing.SelectedIndex == 1;
        Latency.Value = responsive ? 1 : uniformLatency;
        Latency.IsEnabled = !responsive;
    }

    private static int Integer(NumberBox input, int fallback) =>
        double.IsFinite(input.Value) ? (int)Math.Round(Math.Clamp(input.Value,input.Minimum,input.Maximum)) : fallback;

    private Settings ReadSettings() => new(Generation.IsOn, Sharp.SelectedIndex == 0, Full.SelectedIndex == 1, Mode.SelectedIndex,
        Integer(Target,120), Fast.IsChecked == true, Ratio.SelectedIndex, SyncMode.SelectedIndex,
        Pacing.SelectedIndex == 1 ? uniformLatency : Integer(Latency,1), Integer(QueueDepth,3), Gpu.SelectedIndex, Clip.IsChecked == true,
        CursorCapture.SelectedIndex == 1, ShowFps.IsChecked == true, Pacing.SelectedIndex == 1, Sharp.SelectedIndex == 2,
        Warp.IsChecked == true, Integer(Fov,106), ToggleEnabled.IsChecked == true, ToggleKey.Text.Trim(),
        PauseEnabled.IsChecked == true, PauseKey.Text.Trim(),Sharp.SelectedIndex,(int)Strength.Value,(int)WarpStrength.Value,
        Osd.SelectedIndex,Corner.SelectedIndex,TextColor.SelectedIndex,Integer(FontSizeBox,18),(int)Alpha.Value,
        Csv.IsChecked==true,OsdEnabled.IsChecked==true,OsdKey.Text.Trim(),ThemePicker.SelectedIndex,(ScreenPicker.SelectedItem as ComboBoxItem)?.Tag as string,AutoStart.IsChecked==true,executable,CaptureApi.SelectedIndex==1,HdrOutput.IsChecked==true,CursorCapture.SelectedIndex==2,(int)CursorScale.Value,processName,windowKey,SuperResolution.IsOn);

    private void PointerChanged(object sender, SelectionChangedEventArgs e)
    {
        if(CursorScale!=null) CursorScale.IsEnabled=CursorCapture.IsEnabled && CursorCapture.SelectedIndex==2;
    }
    private void CaptureChanged(object sender, SelectionChangedEventArgs e)
    {
        if (CursorCapture == null || CaptureHelp == null) return;
        CursorCapture.IsEnabled = CaptureApi.SelectedIndex != 1;
        HdrOutput.IsEnabled=CursorCapture.IsEnabled;
        PointerChanged(sender,e);
        CaptureHelp.Visibility = CursorCapture.IsEnabled ? Visibility.Collapsed : Visibility.Visible;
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
    }

    private void Apply(Settings s)
    {
        applying = true;
        PresetHint.Text=T("presetHint");
        Generation.IsOn = s.Generate;
        SelectScreen(s.Screen);
        CaptureApi.SelectedIndex=s.Dxgi?1:0;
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
        Osd.SelectedIndex=Math.Clamp(s.Osd,0,2);
        Corner.SelectedIndex=Math.Clamp(s.Corner,0,3);
        TextColor.SelectedIndex=Math.Clamp(s.Color,0,2);
        FontSizeBox.Value=s.Font;
        Alpha.Value=s.Alpha;
        Csv.IsChecked=s.Csv;
        OsdEnabled.IsChecked=s.OsdEnabled;
        OsdKey.Text=s.OsdKey ?? "F10";
        Sharp.SelectedIndex = s.Filter is >=0 and <=5 ? s.Filter : s.Nearest ? 2 : s.Sharp ? 0 : 1;
        Pacing.SelectedIndex = s.Responsive ? 1 : 0;
        Full.SelectedIndex = s.Full ? 1 : 0;
        Mode.SelectedIndex = Math.Clamp(s.Mode,0,4);
        Target.Value = s.Target;
        Fast.IsChecked = s.Fast;
        Ratio.SelectedIndex = Math.Clamp(s.Ratio,0,4);
        SyncMode.SelectedIndex = Math.Clamp(s.Sync,0,2);
        uniformLatency = Math.Clamp(s.Latency, 1, 3);
        UpdateLatency();
        QueueDepth.Value = s.Depth;
        Gpu.SelectedIndex = Math.Clamp(s.Gpu,0,2);
        Clip.IsChecked = s.Clip;
        CursorCapture.SelectedIndex=s.Independent?2:s.Cursor?1:0;
        CursorScale.Value=Math.Clamp(s.PointerScale,50,300);
        ShowFps.IsChecked = s.Show;
        Warp.IsChecked = s.Warp;
        Fov.Value = s.Fov;
        ToggleEnabled.IsChecked = s.ToggleEnabled;
        ToggleKey.Text = s.ToggleKey ?? "F8";
        PauseEnabled.IsChecked = s.PauseEnabled;
        PauseKey.Text = s.PauseKey ?? "F9";
        applying = false;
        UpdateScaling();
        BindKeys();
    }

    private void BindKeys()
    {
        if (keys == null || applying || closed) return;
        KeyStatus.Text = keys.Bind(ToggleEnabled.IsChecked == true,ToggleKey.Text.Trim(),
            PauseEnabled.IsChecked == true,PauseKey.Text.Trim(),OsdEnabled.IsChecked==true,OsdKey.Text.Trim());
    }

    private void KeysChanged(object sender,RoutedEventArgs e) => BindKeys();
    private void KeyTextChanged(object sender,TextChangedEventArgs e) => BindKeys();

    private async void Shortcut(string command)
    {
        if(command=="restore"){if(tray.Window!=0)RestoreTray();return;}
        if (closed || Targets.SelectedItem == null || (command != "toggle" && !running)) return;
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
            Apply(File.Exists(path) ? JsonSerializer.Deserialize<Settings>(File.ReadAllText(path)) ?? new() : new());
        }
        catch (Exception ex) { Apply(new()); Status.Text = ex.Message; }
    }

    private void Save_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Directory.CreateDirectory(ProfileDir);
            var cfg=WithSelectedProgram(ReadSettings());
            File.WriteAllText(ProfileFile,JsonSerializer.Serialize(cfg));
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
        if (Target != null) Target.IsEnabled = Mode.SelectedIndex is 1 or 4;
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

    private void Disconnect()
    {
        var p = engine;
        engine = null;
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
        AddProfile.IsEnabled = !busy && !running && gameName != null;
        BindCurrent.IsEnabled=Profiles.SelectedIndex>0 && gameName!=null;
        BindExe.IsEnabled=Profiles.SelectedIndex>0;
        Unbind.IsEnabled=Profiles.SelectedIndex>0 && processName.Length>0;
        Menuremove.IsEnabled=Menurename.IsEnabled=Profiles.SelectedIndex>0;
        Manage.IsEnabled=Profiles.IsEnabled = SaveProfile.IsEnabled = ResetProfile.IsEnabled = !busy && !running;
        Refresh.IsEnabled=Targets.IsEnabled=GameOptions.IsEnabled=!busy && !running;
        AutoStart.IsEnabled=!busy && !running && Profiles.SelectedIndex>0 && (gameName!=null || processName.Length>0);
        Action.IsEnabled = !busy && (running || Targets.SelectedItem != null);
        PauseButton.IsEnabled = running && !busy;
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
            Targets.Items.Clear();
            Disconnect();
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
            var info = new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, "fluxscale-engine.exe"))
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
        var list = await Request("list_windows");
        lastState = null;
        Targets.Items.Clear();
        foreach (var item in list.GetProperty("windows").EnumerateArray())
        {
            var pid = item.GetProperty("pid").GetInt32();
            if (pid == Environment.ProcessId) continue;
            Targets.Items.Add(new ComboBoxItem { Content = $"{item.GetProperty("title")}  ·  {pid}", Tag = item });
        }
        ErrorLogs.Visibility = Visibility.Collapsed;
        Status.Text = T("ready", Targets.Items.Count);
        SelectProgram();
        Metrics.Text = T("hint");
    }

    private static async Task<JsonElement> Read(Process p)
    {
        var line = await p.StandardOutput.ReadLineAsync().WaitAsync(TimeSpan.FromSeconds(10));
        using var doc = JsonDocument.Parse(line ?? throw new IOException(T("exited")));
        return doc.RootElement.Clone();
    }

    private async Task<JsonElement> Request(string command)
    {
        var p = engine ?? throw new IOException(T("disconnected"));
        var id = ++sequence;
        var target = (Targets.SelectedItem as ComboBoxItem)?.Tag as JsonElement?;
        var cfg = ReadSettings();
        if (!cfg.SuperResolutionEnabled) cfg = cfg with { Filter=1, Sharp=false, Nearest=false, Strength=0 };
        if(command=="start") logFile=cfg.Csv ? Path.Combine(LogsDir,$"{DateTime.Now:yyyyMMdd-HHmmss-fff}.csv") : null;
        if (command == "start" && (cfg.Full || cfg.Dxgi) && target.HasValue)
            SetForegroundWindow(nint.Parse(target.Value.GetProperty("hwnd").GetString()!));
        var request = JsonSerializer.Serialize(new {
            id, command, preview = new[]{T("previewTitle"),T("input"),T("output")}, hwnd = target?.GetProperty("hwnd").GetString(), pid = target?.GetProperty("pid").GetInt32(),
            hdr=cfg.Hdr && !cfg.Dxgi,dxgi=cfg.Dxgi,screen=cfg.Screen,osd=cfg.Osd,corner=cfg.Corner,color=cfg.Color,font=cfg.Font,opacity=cfg.Alpha,
            strength=cfg.Strength/100.0,filter=cfg.Filter,warp_strength=cfg.WarpStrength/100.0,
            responsive = cfg.Responsive, nearest = cfg.Nearest, factor = cfg.Mode switch { 2 => 3, 3 => 4, _ => 2 },
            warp = cfg.Warp, fov = cfg.Fov, pacer = cfg.Mode == 4, fg = cfg.Generate, sharp = cfg.Sharp, full = cfg.Full, adaptive = cfg.Mode == 1,
            target = cfg.Target, fast = cfg.Fast, ratio = new double[]{0,1,1.5,2,-1}[cfg.Ratio],
            vrr = cfg.Sync == 2, nosync = cfg.Sync == 1, latency = cfg.Responsive ? 1 : cfg.Latency, queue = cfg.Depth,
            gpu = cfg.Gpu switch { 1 => "high-performance", 2 => "low-power", _ => null },
            independent=cfg.Independent && !cfg.Dxgi,cursor_scale=cfg.PointerScale/100.0,clip = cfg.Clip, cursor = cfg.Cursor, show = cfg.Show
        });
        if (command == "start")
        {
            LogNotice.Text = "";
            var options = System.Text.Json.Nodes.JsonNode.Parse(request)!.AsObject();
            foreach (var key in new[] { "hwnd", "pid", "preview" }) options.Remove(key);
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
        if(!applying && ThemePicker.SelectedIndex>=0) SaveAppearance();
    }

    private static string CsvField(JsonElement data, string key)
    {
        if (key.StartsWith("pacer_", StringComparison.Ordinal))
        {
            if (data.TryGetProperty("pacer", out var pacer) && pacer.ValueKind == JsonValueKind.Object
                && pacer.TryGetProperty(key["pacer_".Length..], out var v))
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
                "skipped","depth","desktop_merged","cross_gpu",
                "queue_ms","copy_ms","pacing_ms","bypassed",
                "max_dt_ms","max_capture_ms","max_work_ms","max_surface_ms","resets","stutters",
                "pacer_factor","pacer_dropped","pacer_held","pacer_pressure"
            };
            using var writer=new StreamWriter(logFile,true);
            if(writer.BaseStream.Length==0)writer.WriteLine("utc,"+string.Join(",",fields));
            writer.WriteLine(DateTime.UtcNow.ToString("O")+","+string.Join(",",fields.Select(k=>CsvField(data,k))));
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
            "starting" => T("starting"),
            "error" => EngineText(data.GetProperty("message").GetString()),
            _ => T("idle")
        };
        if (state == "running" && data.TryGetProperty("output_scale", out var factor))
        {
            int w = data.GetProperty("width").GetInt32(), h = data.GetProperty("height").GetInt32();
            float k = factor.GetSingle();
            ResolutionInfo.Text = T("resolutionInfo", w, h, MathF.Round(w*k, MidpointRounding.AwayFromZero),
                MathF.Round(h*k, MidpointRounding.AwayFromZero), k);
        }
        else if (state != "paused") ResolutionInfo.Text = T("resolutionHint");
        if (state == "error") Metrics.Text = "";
        if (state == "running")
            Metrics.Text = T("stats", data.GetProperty("fps"), data.GetProperty("output_fps"), data.GetProperty("generated"), data.GetProperty("skipped"), data.GetProperty("delay_ms"), data.GetProperty("capture_ms"), data.GetProperty("work_ms"), data.GetProperty("pacing_ms"), data.GetProperty("bypassed"), data.GetProperty("queue_ms"), data.GetProperty("copy_ms"), data.GetProperty("surface_ms"), data.GetProperty("surface_per_output_ms"), data.GetProperty("surface_p95_ms"));
        if(state=="running") {
            LogSample(data);
            if(data.TryGetProperty("pacer",out var pacer) && pacer.ValueKind==JsonValueKind.Object)
                Metrics.Text += "\n"+T("pacerStats",pacer.GetProperty("factor"),pacer.GetProperty("display_ms").GetDouble(),pacer.GetProperty("source_ms").GetDouble(),pacer.GetProperty("mid_ms").GetDouble());
            Status.Text+="  ·  "+data.GetProperty("capture_api").GetString();
            if(data.GetProperty("hdr").GetBoolean()) Status.Text+="  ·  scRGB";
            if(data.GetProperty("cross_gpu").GetBoolean()) Status.Text+="  ·  "+T("crossGpu");
        }
        if (state=="running" && data.TryGetProperty("warped",out var warped) && warped.ValueKind==JsonValueKind.Number)
            Metrics.Text += T("warpStats", warped, data.GetProperty("warp_cpu_ms"));
        else if (state is "starting" or "paused" or "resuming") Metrics.Text = "";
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
    private async void Action_Click(object sender, RoutedEventArgs e) =>
        await Execute(async () => Display(await Request(running ? "stop" : "start")));
}
