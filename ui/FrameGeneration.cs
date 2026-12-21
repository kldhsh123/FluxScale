using Microsoft.UI.Xaml;
using System.Text.Json;

namespace FluxScale;

public sealed partial class MainWindow
{
    private void TranslateGeneration()
    {
        FrameEngine.Header = T("frameEngine");
        Choices(FrameEngine,"flyhighEngine","frayxelEngine","fluxEngine","rifeEngine");
        FxVersion.Header = T("frameModel");
        Choices(FxVersion,"frayxelStandard","frayxelPerformance","frayxelAi");
        FxBackend.Header = T("fxBackend");
        Choices(FxBackend,"backendDx12","fxDx11","backendVulkan");
        FxWide.Content=T("fxWide");
        FxPixel.Content=T("fxPixel");
        FxAiHint.Text=T("fxAiHint");
        FxMode.Header = T("mode");
        Choices(FxMode,"fixed2","fixed3","fixed4","fixed5","fixed6","fxAdaptive");
        FrayxelHint.Text = T("frayxelHint");
        FrameModel.Header = T("frameModel");
        Choices(FrameModel,"classicModel","fullModel","lightModel");
        FluxModel.Header = T("fluxModelLabel");
        Choices(FluxModel,"fsfgBaseModel","fsfgLiteModel","fsfgProModel");
        RifeModel.Header = T("frameModel");
        Choices(RifeModel,"rifeLiteModel","rifeFullModel");
        AdvancedFrames.Header = T("advancedFrames");
        MotionSize.Header = T("motionSize");
        Choices(MotionSize,"followFast","motionAuto","height360","height480","height600","height800","motionNative","height288","height240","height192");
        BlendMode.Header = T("blendMode");
        Choices(BlendMode,"blendDefault","blendSoft","blendDecisive");
        HudPin.Content = T("hudPin");
        Trajectory.Header = T("trajectory");
        Choices(Trajectory,"mouseOnly","motionOn","motionOff");
        GenerationHint.Text = T("generationHint");
        MiddleWarp.Content = T("middleWarp");
        AnchorMode.Header=T("anchorMode");
        Choices(AnchorMode,"motionAuto","anchorHold","anchorContours","off");
        PacerTools.Header=T("pacerTools");
        Crosswind.Content=T("crosswind");
        Vernier.Content=T("vernier");
        NativeHdr.Content=T("nativeHdr");
        Ladder.Content=T("ladder");
        Warmup.Content=T("warmup");
        SlicePair.Content=T("slicePair");
        EvenSource.Content=T("evenSource");
        HalfFast.Content=T("halfFast");
        AutoSpread.Content=T("autoSpread");
        Arrival.Content=T("arrival");
        TranslateTools();
        UpdateGeneration();
    }

    private void RefreshGeneration(object sender, object args) => UpdateGeneration();

    private void SyncModeChoices(bool allowPacer)
    {
        int want = allowPacer ? 5 : 4;
        if (Mode.ItemsSource is string[] current && current.Length == want) return;
        int index = Math.Max(Mode.SelectedIndex, 0);
        if (!allowPacer && index >= 4) index = 1;
        var prev = applying;
        applying = true;
        try
        {
            Mode.ItemsSource = allowPacer
                ? new[] { T("fixed2"), T("adaptive"), T("fixed3"), T("fixed4"), T("pacer") }
                : new[] { T("fixed2"), T("adaptive"), T("fixed3"), T("fixed4") };
            Mode.SelectedIndex = Math.Clamp(index, 0, want - 1);
        }
        finally { applying = prev; }
    }

    private void UpdateGeneration()
    {
        if (MiddleWarp == null || RenderPath==null || applying) return;
        if (Fov == null || Autotune == null) return;
        bool fx = Generation.IsOn && FrameEngine.SelectedIndex == 1;
        bool fsfg = FrameEngine.SelectedIndex == 2;
        bool rife = Generation.IsOn && FrameEngine.SelectedIndex == 3;
        SyncModeChoices(!rife);
        Generation.OnContent = fx ? "Frayxel" : rife ? "RIFE" : fsfg ? "FluxScale" : "FlyHigh";
        GenerationHint.Text = T(rife ? "rifeHint" : fsfg ? "fsfgHint" : "generationHint");
        FrameEngine.IsEnabled = Generation.IsOn;
        bool ai = fx && FxVersion.SelectedIndex == 2;
        bool fxDx11 = fx && !ai && FxBackend.SelectedIndex == 1;
        bool fxAdaptive = fx && !ai && FxMode.SelectedIndex == 5;
        bool fxHdrAllowed = fx && !ai && FxBackend.SelectedIndex != 2;
        FxSettings.Visibility = FrayxelHint.Visibility = fx ? Visibility.Visible : Visibility.Collapsed;
        FxBackendRow.Visibility = FxModeRow.Visibility = fx && !ai ? Visibility.Visible : Visibility.Collapsed;
        FxFlowTools.Visibility = fx && !ai ? Visibility.Visible : Visibility.Collapsed;
        FxPixel.Visibility = fxDx11 ? Visibility.Visible : Visibility.Collapsed;
        FxAiHint.Visibility = ai ? Visibility.Visible : Visibility.Collapsed;
        FrameModelRow.Visibility = fx || fsfg || rife ? Visibility.Collapsed : Visibility.Visible;
        FluxModelRow.Visibility = fsfg ? Visibility.Visible : Visibility.Collapsed;
        RifeModelRow.Visibility = rife ? Visibility.Visible : Visibility.Collapsed;
        ModeRow.Visibility = FastRow.Visibility = fx ? Visibility.Collapsed : Visibility.Visible;
        TargetRow.Visibility = FollowRefreshRow.Visibility = !fx || fxAdaptive ? Visibility.Visible : Visibility.Collapsed;
        SmartRow.Visibility = fx || rife ? Visibility.Collapsed : Visibility.Visible;
        AdvancedFrames.Visibility = fx ? Visibility.Collapsed : Visibility.Visible;
        Warp.IsEnabled = WarpStrength.IsEnabled = Fov.IsEnabled = Autotune.IsEnabled = !fx && !rife;
        RenderBackend.IsEnabled = !fx;
        HdrOutput.IsEnabled = !rife && CaptureApi.SelectedIndex != 1 && (fx ? fxHdrAllowed : RenderBackend.SelectedIndex != 1);
        FxPixel.IsEnabled = fxDx11 && !fxAdaptive && !(HdrOutput.IsEnabled && HdrOutput.IsChecked == true);
        RifeModel.IsEnabled = FluxModel.IsEnabled = FrameModel.IsEnabled = AdvancedFrames.IsEnabled = Generation.IsOn;
        Trajectory.IsEnabled = !fsfg && !rife && FrameModel.SelectedIndex is 1 or 2;
        RenderPath.IsEnabled = RepairMode.IsEnabled = BlendMode.IsEnabled = !fsfg && !rife;
        bool quick=fsfg || (!rife && (OverrideFlag(RenderPath.SelectedIndex)??Fast.IsChecked==true));
        Crosswind.IsEnabled=Vernier.IsEnabled=!fsfg && !rife && quick && (OverrideFlag(LinearTime.SelectedIndex)??Fast.IsChecked==true);
        NativeHdr.IsEnabled=!rife && quick && HdrOutput.IsEnabled && HdrOutput.IsChecked==true && Warp.IsChecked!=true;
        AnchorMode.IsEnabled=!rife && quick && StaticHud.IsChecked==true;
        Ladder.IsEnabled=!fsfg && !rife && FrameModel.SelectedIndex==1;
        Warmup.IsEnabled=!rife && !(Ladder.IsEnabled && Ladder.IsChecked==true);
        MotionPasses.IsEnabled=!fsfg && !rife && Warmup.IsEnabled;
        PacerTools.IsEnabled=!rife && Mode.SelectedIndex==4;
        HudPin.IsEnabled = !rife && quick;
        LinearTime.IsEnabled = !rife && quick;
        Smart.IsEnabled=Generation.IsOn && !rife;
        MotionSize.IsEnabled=rife || Smart.IsChecked!=true;
        FollowRefresh.IsEnabled=fx ? fxAdaptive : Mode.SelectedIndex is 1 or 4;
        Target.IsEnabled=FollowRefresh.IsEnabled && FollowRefresh.IsChecked!=true;
        MiddleWarp.IsEnabled = !fx && !rife && Generation.IsOn && quick && Warp.IsChecked == true;
    }

    private string PacerSummary(JsonElement p)
    {
        string Number(string key, string unit) =>
            p.TryGetProperty(key,out var v) && v.ValueKind == JsonValueKind.Number
                ? v.GetDouble().ToString("0.#") + unit : "—";
        return T("pacerStats", p.GetProperty("factor"), Number("monitor_hz"," Hz"),
            Number("display_ms"," ms"), Number("capacity_hz"," Hz"),
            Number("policy_source_hz"," FPS"), T("reason_" + p.GetProperty("reason").GetString()));
    }
}
