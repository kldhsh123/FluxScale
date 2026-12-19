using Microsoft.UI.Xaml;
using System.Text.Json;

namespace FluxScale;

public sealed partial class MainWindow
{
    private void TranslateGeneration()
    {
        FrameModel.Header = T("frameModel");
        Choices(FrameModel,"classicModel","fullModel","lightModel");
        AdvancedFrames.Header = T("advancedFrames");
        MotionSize.Header = T("motionSize");
        Choices(MotionSize,"followFast","motionAuto","height360","height480","height600","height800","motionNative");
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

    private void UpdateGeneration()
    {
        if (MiddleWarp == null || RenderPath==null || applying) return;
        FrameModel.IsEnabled = AdvancedFrames.IsEnabled = Generation.IsOn;
        Trajectory.IsEnabled = FrameModel.SelectedIndex > 0;
        bool quick=OverrideFlag(RenderPath.SelectedIndex)??Fast.IsChecked==true;
        Crosswind.IsEnabled=Vernier.IsEnabled=quick && (OverrideFlag(LinearTime.SelectedIndex)??Fast.IsChecked==true);
        NativeHdr.IsEnabled=quick && HdrOutput.IsEnabled && HdrOutput.IsChecked==true && Warp.IsChecked!=true;
        AnchorMode.IsEnabled=quick && StaticHud.IsChecked==true;
        Ladder.IsEnabled=FrameModel.SelectedIndex==1;
        MotionPasses.IsEnabled=Warmup.IsEnabled=!(Ladder.IsEnabled && Ladder.IsChecked==true);
        PacerTools.IsEnabled=Mode.SelectedIndex==4;
        HudPin.IsEnabled = LinearTime.IsEnabled = quick;
        Smart.IsEnabled=Generation.IsOn;
        MotionSize.IsEnabled=Smart.IsChecked!=true;
        FollowRefresh.IsEnabled=Mode.SelectedIndex is 1 or 4;
        Target.IsEnabled=FollowRefresh.IsEnabled && FollowRefresh.IsChecked!=true;
        MiddleWarp.IsEnabled = Generation.IsOn && quick && Warp.IsChecked == true;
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
