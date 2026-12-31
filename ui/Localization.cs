using System.Globalization;
using System.Text.Json;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml;

namespace FluxScale;

public sealed partial class MainWindow
{
    private readonly ListViewItem defaultProfile = new();
    private readonly Dictionary<string, Dictionary<string,string>> languages = new(StringComparer.OrdinalIgnoreCase);
    private static Dictionary<string,string> strings = new();
    private static Dictionary<string,string> fallback = new();
    private JsonElement? lastState;
    private static string Preference => Path.Combine(ProfileDir, "language.txt");

    internal static string T(string key, params object[] args)
    {
        var text = strings.GetValueOrDefault(key) ?? fallback.GetValueOrDefault(key) ?? key;
        if (args.Length == 0) return text;
        try { return string.Format(text,args); }
        catch (FormatException) { return string.Format(fallback[key],args); }
    }

    private static string EngineText(string? message)
    {
        if (message == null) return T("engine.gpuError");
        foreach (var key in fallback.Keys.Where(k=>k.StartsWith("engine.",StringComparison.Ordinal)).OrderByDescending(k=>k.Length))
            message = message.Replace(key,T(key));
        return message;
    }

    private string SystemLanguage()
    {
        var culture = CultureInfo.CurrentUICulture;
        if (languages.ContainsKey(culture.Name)) return culture.Name;
        return languages.Keys.FirstOrDefault(k => k.StartsWith(culture.TwoLetterISOLanguageName+"-",StringComparison.OrdinalIgnoreCase))
            ?? "en-US";
    }

    private void InitLanguages()
    {
        var dir = Path.Combine(AppContext.BaseDirectory,"Languages");
        foreach (var path in Directory.GetFiles(dir,"*.json").Order())
        {
            try
            {
                var pack = JsonSerializer.Deserialize<Dictionary<string,string>>(File.ReadAllText(path));
                if (pack != null && pack.ContainsKey("name"))
                    languages[Path.GetFileNameWithoutExtension(path)] = pack;
            }
            catch (JsonException) { }
        }
        fallback = languages["en-US"];
        var saved = "";
        try { if (File.Exists(Preference)) saved = File.ReadAllText(Preference).Trim(); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
        LanguagePicker.Items.Add(new ComboBoxItem { Tag = "" });
        foreach (var (code,pack) in languages)
            LanguagePicker.Items.Add(new ComboBoxItem { Content = pack["name"],Tag = code });
        LanguagePicker.SelectedIndex = languages.ContainsKey(saved) ? languages.Keys.ToList().IndexOf(saved)+1 : 0;
        Translate(saved);
    }

    private void LanguageChanged(object sender,SelectionChangedEventArgs e)
    {
        if (keys == null || LanguagePicker.SelectedItem is not ComboBoxItem {Tag:string code}) return;
        Translate(code);
        BindKeys();
        if (lastState is JsonElement snapshot) Display(snapshot);
        else if (engine is {HasExited:false})
        {
            Status.Text = T("ready",Targets.Items.Count);
            metrics = T("hint");
        }
        UpdateButtons();
        try
        {
            Directory.CreateDirectory(ProfileDir);
            File.WriteAllText(Preference,code);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { Status.Text = ex.Message; }
    }

    // WinUI caches the collapsed selection separately from the item containers.
    private void Choices(ComboBox box, params string[] names)
    {
        var index = Math.Max(box.SelectedIndex, 0);
        box.ItemsSource = names.Select(key => T(key)).ToArray();
        box.SelectedIndex = index;
    }

    private void Translate(string code)
    {
        strings = languages.GetValueOrDefault(code) ?? languages[SystemLanguage()];
        ((ComboBoxItem)LanguagePicker.Items[0]).Content = T("system");
        defaultProfile.Content = T("default");
        var previousApplying = applying;
        applying = true;
        AllPage.Content=T("allSettings");
        AppPage.Content=T("appPage");
        DebugToggle.OnContent=DebugToggle.OffContent=T("debugWindow");
        refreshDiagnostics?.Invoke();
        ErrorLogs.Content=OpenLogs.Content=T("openLogs");
        ClearLogs.Content=T("clearLogs");
        Login.Content=T("login");
        StartMinimized.Content=T("startMinimized");
        CloseToTray.Content=T("closeToTray");
        GpuPriorityLabel.Text = T("gpuPriority");
        Choices(GpuPriorityLevel, "gpuPriorityLevelHigh", "gpuPriorityLevelRealtime");
        GpuPriority.OnContent = GpuPriority.OffContent = string.Empty;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(GpuPriority,T("gpuPriority"));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(GpuPriorityLevel,T("gpuPriorityLevel"));
        ToolTipService.SetToolTip(GpuPriorityLabel,T("gpuPriorityHelp"));
        ToolTipService.SetToolTip(GpuPriorityLevel,T("gpuPriorityHelp"));
        ToolTipService.SetToolTip(GpuPriority,T("gpuPriorityHelp"));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(GpuPriority,T("gpuPriorityHelp"));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetHelpText(GpuPriorityLevel,T("gpuPriorityHelp"));
        ToolTipService.SetToolTip(TrayButton,T("tray"));
        Targets.PlaceholderText = T("window");
        AutoGrabStart.Content = T("autoGrabStart");
        Refresh.Content = T("refresh");
        LabelProfiles.Text = T("profiles");
        AddProfile.Content = T("add");
        SaveProfile.Content = T("save");
        ResetProfile.Content = T("reset");
        LabelGeneration.Text = T("generation");
        Generation.OffContent = T("off");
        Choices(Mode, "fixed2", "adaptive", "fixed3", "fixed4","pacer");
        Mode.Header = T("mode");
        Target.Header = T("target");
        Choices(Pacing, "uniform", "responsive");
        Pacing.Header = T("pacing");
        Fast.Content = T("fast");
        TranslateGeneration();
        LabelScaling.Text = T("scaling");
        LabelOutput.Text = T("outputSettings");
        SuperResolution.OnContent = T("srOn");
        SuperResolution.OffContent = T("off");
        Choices(QualityMode,"srCustom","srQuality","srBalanced","srFast");
        QualityMode.Header = T("qualityMode");
        if(!running && sessionInfo.Length==0) resolutionInfo = T("resolutionHint");
        Choices(Full, "preview", "fullscreen");
        Full.Header = T("outputMode");
        Choices(Ratio, "fit", "one", "half", "two","integer");
        Ratio.Header = T("ratio");
        Choices(Sharp, "sharp", "linear", "nearest","lanczos","fsr","nis","bicubic");
        Sharp.Header = T("filter");
        ShowFps.Content = T("fps");
        LabelRender.Text = T("render");
        Choices(SyncMode, "vsync", "nosync","vrr");
        HdrOutput.Content=T("hdr");
        CaptureApi.Header=T("api");
        CaptureHelp.Text=T("desktopHelp");
        Choices(CaptureApi,"wgc","desktop");
        RenderBackend.Header=T("renderBackend");
        Choices(RenderBackend,"backendDx12","backendVulkan");
        SyncMode.Header = T("sync");
        Latency.Header = T("latency");
        QueueDepth.Header = T("depth");
        LabelGpucursor.Text = T("gpuCursor");
        ShowGpu(Gpu.SelectedIndex,SelectedGpu);
        Choices(CaptureGpu,"auto","sourceCard","renderCard");
        Choices(TransferMode,"auto","compatTransfer","directTransfer");
        Choices(TransferSize,"nativeTransfer","limit1440","limit1080");
        CaptureGpu.Header=T("captureCard");
        TransferMode.Header=T("transferMode");
        TransferSize.Header=T("transferSize");
        GpuFallback.Content=T("gpuFallback");
        UpdateTransfer();
        Gpu.Header = T("gpu");
        Clip.Content = T("clip");
        CursorCapture.Header = T("pointer");
        Choices(CursorCapture,"off","cursor","independent");
        CursorScale.Header=T("cursorScale");
        LabelFocus.Text = T("focus");
        LabelCamera.Text = T("camera");
        Warp.Content = T("warp");
        Fov.Header = T("fov");
        LabelWarphint.Text = T("warpHint");
        LabelKeys.Text = T("keys");
        ToggleEnabled.Content = T("toggle");
        PauseEnabled.Content = T("hold");
        LabelKeyhint.Text = T("keyHint");
        Status.Text = T("connecting");
        PauseButton.Content = T("pause");
        Action.Content = T("start");
        Strength.Header=T("strength");
        WarpStrength.Header=T("warpStrength");
        MonitorTitle.Text=T("monitor");
        StaticHud.Content=T("staticHud");
        RowsPanel.Header=T("rowsPanel");
        foreach(var box in RowPickers)Choices(box,"off","rowFps","rowCapture","rowLow","rowQueue","rowGpu","rowMemory","rowDelay","rowGen");
        BackupProfiles.Content=T("backupAll");RestoreProfiles.Content=T("restoreAll");
        Osd.Header=T("osd");
        Choices(Osd,"off","compact","detail");
        Corner.Header=T("corner");
        Choices(Corner,"tl","tr","bl","br");
        TextColor.Header=T("color");
        Choices(TextColor,"white","mint","amber");
        Alpha.Header=T("opacity");
        FontSizeBox.Header=T("font");
        Csv.Content=T("log");
        OsdHelp.Text=T("osdHelp");
        OsdEnabled.Content=T("osdKey");
        AutoGrabEnabled.Content=T("autoGrabKey");
        ThemePicker.Header=T("theme");
        Choices(ThemePicker,"system","light","dark");
        SettingsLanguage.Header=T("language");
        SettingsLanguage.ItemsSource=new[]{T("system")}.Concat(languages.Values.Select(p=>p["name"])).ToArray();
        SettingsLanguage.SelectedIndex=LanguagePicker.SelectedIndex;
        WindowLabel.Text=T("sourceWindow");
        Personalization.Text=T("personal");
        LabelCrop.Text=T("cropEditorTitle");
        CropSectionHint.Text=T("helpCropControls");
        StartCrop.Content=T("startCrop");
        ResetCrop.Content=T("resetCrop");
        UpdateCropSummary();
        CommunityTitle.Text=T("communityTitle");
        CommunityHint.Text=T("communityHint");
        JoinDiscord.Content=T("joinDiscord");
        JoinQqGroup.Content=T("joinQqGroup");
        CopyQqGroup.Content=T("copyQqGroup");
        ReportIssue.Content=T("reportIssue");
        ThanksTitle.Text=T("thanks");
        AuthorLine.Text=T("author");
        Sponsor.Content=T("sponsor");
        Rights.Text=T("rights");
        PresetHeader.Text=T("quick");
        PresetHint.Text=T("presetHint");
        CompetitiveTitle.Text=T("Competitive"); CompetitiveDetail.Text=T("competitiveDetail");
        BalancedTitle.Text=T("Balanced"); BalancedDetail.Text=T("balancedDetail");
        CasualTitle.Text=T("Casual"); CasualDetail.Text=T("casualDetail");
        VideoTitle.Text=T("Video"); VideoDetail.Text=T("videoDetail");
        About.Header=T("about");
        Credits.Text=T("aboutInfo");
        ScreenPicker.Header=T("screen");
        RefreshScreens();
        AutoStart.Content=T("autoStart");
        Manage.Content=T("manage");
        Menuexe.Text=T("exe");
        Menucopy.Text=T("copy");
        Menurename.Text=T("rename");
        BindCurrent.Text=T("bindCurrent");
        BindExe.Text=T("bindExe");
        Unbind.Text=T("unbind");
        ShowBinding();
        Menuremove.Text=T("remove");
        Menuimport.Text=T("import");
        Menuexport.Text=T("export");
        foreach (var row in helpRows) TranslateHelp(row);
        foreach (var field in new FrameworkElement[] { Targets, AutoGrabStart, AutoStart, SaveProfile, ToggleKey, PauseKey, OsdKey, AutoGrabKey, ThemePicker, SettingsLanguage })
            ToolTipService.SetToolTip(field, T("help" + field.Name));
        if (IsChristmasWeek(DateTime.Now))
        {
            var greeting = T("christmasGreeting");
            ToolTipService.SetToolTip(BrandIcon, greeting);
            ToolTipService.SetToolTip(AboutIcon, greeting);
        }
        applying = previousApplying;
        UpdateScaling();
        UpdateGeneration();
    }
}
