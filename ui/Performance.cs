using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private static bool? OverrideFlag(int i) => i switch {1=>true,2=>false,_=>null};
    private CancellationTokenSource? countdownCancel;
    private GpuLoad? loadCounter;
    private double? gpuBusy;
    private long lastReading=-1;
    private void TranslateTools()
    {
        RenderPath.Header=T("renderPath");LinearTime.Header=T("linearTime");
        MotionPasses.Header=T("motionPasses");RepairMode.Header=T("repairMode");
        Choices(RenderPath,"inherit","motionOn","off");
        Choices(LinearTime,"inherit","motionOn","off");
        Choices(MotionPasses,"inherit","motionAuto","passOne","passTwo","passThree");
        Choices(RepairMode,"inherit","off","safeRepair","strongRepair");
        SceneGuard.Content=T("sceneGuard");Autotune.Content=T("autotune");Smart.Content=T("smart");
        FollowRefresh.Content=T("followRefresh");Countdown.Header=T("countdown");
        TranslateReleases();
        UpdateRegionTitle();
    }

    private async Task<bool> WaitToStart(int seconds, string statusKey = "startingIn")
    {
        using var c=new CancellationTokenSource();
        countdownCancel=c;UpdateButtons();
        try{
            for(int i=seconds;i>0;i--){
                Status.Text=T(statusKey,i);
                await Task.Delay(1000,c.Token);
            }
            return !closed;
        }catch(OperationCanceledException){return false;}
        finally{countdownCancel=null;if(!closed)UpdateButtons();}
    }

    private void ReportLive(JsonElement data)
    {
        string N(string key)=>data.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number?v.GetDouble().ToString("0.0"):"—";
        if(engine!=null && (loadCounter==null || lastReading!=data.GetProperty("frames").GetInt64())){
            lastReading=data.GetProperty("frames").GetInt64();
            loadCounter??=new GpuLoad(engine.Id);
            gpuBusy=loadCounter.Read();
        }
        var target=data.GetProperty("target_fps").GetDouble();
        var rate=data.GetProperty("monitor_hz");
        var limit=rate.ValueKind==JsonValueKind.Number?rate.GetDouble():0;
        if(FollowRefresh.IsChecked==true && FollowRefresh.IsEnabled)limit=limit>0?Math.Min(target,limit):target;
        double Cost(string key)=>data.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number&&v.TryGetDouble(out var ms)?ms:0;
        double extra=Cost("gpu_extra_ms");
        if(extra<=0)extra=Cost("gpu_mid_ms");
        double Cap(int factor)=>Math.Floor(Math.Min(limit/factor,900/(Cost("gpu_pair_ms")+Cost("gpu_mid_ms")+(factor-2)*extra)));
        bool measured=Cost("gpu_pair_ms")>0 && Cost("gpu_mid_ms")>0;
        bool High(string key)=>data.TryGetProperty(key,out var value)&&value.ValueKind==JsonValueKind.True;
        string breakdown="";
        if(data.TryGetProperty("bypass_reasons",out var reasons)){
            int R(string key)=>reasons.GetProperty(key).GetInt32();
            if(data.TryGetProperty("generation_rate",out var rateValue)&&rateValue.ValueKind==JsonValueKind.Number)
                breakdown="\n"+T("generationRate",N("generation_rate"),data.GetProperty("interpolated_inputs"),R("target"),R("drain"),R("cooldown"),R("late"),R("deadline"),R("cut"),R("shed"),R("no_pair"));
            else if(R("pacer")>0) breakdown="\n"+T("pacerSkips",R("pacer"));
        }
        liveData=RouteInfo(data)
            +(High("gpu_pressure")?"\n"+T("gpuPressure"):"")
            +(High("memory_pressure")?"\n"+T("memoryPressure"):"")
            +"\n"+T("liveData",N("received_fps"),N("fps"),N("generated_fps"),N("output_fps"),N("interval_ms"),N("low_fps"),
            N("gpu_pair_ms"),N("gpu_mid_ms"),gpuBusy?.ToString("0")??"—",N("memory_mib"),N("budget_mib"),
            data.GetProperty("cuts"),data.GetProperty("adjustments"),N("monitor_hz"))
            +"\n"+T("pipelineStats",data.TryGetProperty("gpu_copy_ms",out var copy)&&copy.ValueKind==JsonValueKind.Number?copy.GetDouble().ToString("0.00"):"—",N("scene_wait_ms"),N("scene_missed"),N("overload"))
            +breakdown
            +(limit>0?"\n"+T("rates",limit/2,limit/3,limit/4):"")
            +(limit>0 && measured?"\n"+T("costRates",Cap(2),Cap(3),Cap(4)):"")
            +(data.GetProperty("shed").GetBoolean()?"\n"+T("shedding"):"");
    }
}
