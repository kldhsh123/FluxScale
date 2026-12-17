using System.Diagnostics;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private static bool? OverrideFlag(int i) => i switch {1=>true,2=>false,_=>null};
    private CancellationTokenSource? countdownCancel,benchCancel;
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
        SceneGuard.Content=T("sceneGuard");Smart.Content=T("smart");
        FollowRefresh.Content=T("followRefresh");Countdown.Header=T("countdown");
        GameLoad.Header=T("gameLoad");SampleGame.Content=T("sampleGame");
        BenchPanel.Header=T("benchmark");BenchHint.Text=T("benchHint");
        BenchStart.Content=T(benchCancel==null?"benchmark":"cancel");
        BenchApply.Content=T("applyBench");BenchSource.Header=T("benchSource");
        TranslateReleases();
        UpdateRegionTitle();
    }

    private async Task<bool> WaitToStart(int seconds)
    {
        using var c=new CancellationTokenSource();
        countdownCancel=c;UpdateButtons();
        try{
            for(int i=seconds;i>0;i--){
                Status.Text=T("startingIn",i);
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
        double Cap(int factor)=>Math.Floor(Math.Min(limit/factor,900/(Cost("gpu_pair_ms")+(factor-1)*Cost("gpu_mid_ms"))));
        bool measured=Cost("gpu_pair_ms")>0 && Cost("gpu_mid_ms")>0;
        bool High(string key)=>data.TryGetProperty(key,out var value)&&value.ValueKind==JsonValueKind.True;
        string breakdown="";
        if(data.TryGetProperty("bypass_reasons",out var reasons)){
            int R(string key)=>reasons.GetProperty(key).GetInt32();
            if(data.TryGetProperty("generation_rate",out var rateValue)&&rateValue.ValueKind==JsonValueKind.Number)
                breakdown="\n"+T("generationRate",N("generation_rate"),data.GetProperty("interpolated_inputs"),R("target"),R("drain"),R("cooldown"),R("late"),R("deadline"),R("cut"),R("shed"),R("no_pair"));
            else if(R("pacer")>0) breakdown="\n"+T("pacerSkips",R("pacer"));
        }
        liveData=T("adapterStats",N("adapter_busy"),N("dedicated_mib"),N("capacity_mib"))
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

    private sealed record Case(string Name,int Index,int Height,double Pair,double Mid,double P95);
    private readonly List<Case> cases=new();
    private Case? recommendation;
    private int multiplier;
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern nint GetForegroundWindow();
    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(nint window,out int pid);

    private async void SampleGameLoad(object sender,RoutedEventArgs e)
    {
        if(busy||running)return;
        if(Targets.SelectedItem is not ComboBoxItem {Tag:JsonElement item}){
            LoadStatus.Text=T("needGame");return;
        }
        int pid=item.GetProperty("pid").GetInt32();
        busy=true;UpdateButtons();
        SampleGame.IsEnabled=BenchStart.IsEnabled=GameLoad.IsEnabled=false;
        GameLoad.Value=double.NaN;
        LoadStatus.Text=T("switchGame");
        try{
            bool Foreground(){
                GetWindowThreadProcessId(GetForegroundWindow(),out int active);
                return active==pid;
            }
            using var counter=new GpuLoad(pid);
            List<double> samples=new();
            bool previous=false;
            for(int i=0;i<24 && samples.Count<10;i++){
                await Task.Delay(500);
                if(closed)return;
                bool active=Foreground();
                var usage=counter.Read();
                if(previous && active && usage is double value)samples.Add(value);
                previous=active;
            }
            if(samples.Count<6 || samples.Max()<1){LoadStatus.Text=T("noSample");return;}
            samples.Sort();
            GameLoad.Value=Math.Ceiling(samples[(int)Math.Ceiling(samples.Count*0.9)-1]);
            LoadStatus.Text=T("sampled",GameLoad.Value,samples.Count);
        }catch(Exception ex){LoadStatus.Text=ex.Message;}
        finally{
            busy=false;
            if(!closed){SampleGame.IsEnabled=BenchStart.IsEnabled=GameLoad.IsEnabled=true;UpdateButtons();}
        }
    }

    private void BudgetChanged(NumberBox sender,NumberBoxValueChangedEventArgs e)
    {
        if(BudgetInfo==null||BenchApply==null)return;
        if(sender==GameLoad)LoadStatus.Text="";
        Recommend();
    }

    private void Recommend()
    {
        BenchApply.IsEnabled=false;
        recommendation=null;
        if(!double.IsFinite(GameLoad.Value)||!double.IsFinite(BenchSource.Value)){
            BudgetInfo.Text=T("needLoad");return;
        }
        var fps=Integer(BenchSource,42);
        // Preserve 35% of the estimated idle slice for capture, rendering and workload spikes.
        var budget=650.0*Math.Clamp(1-GameLoad.Value/100.0,0,1)/fps;
        BudgetInfo.Text=T("budgetMs",budget);
        if(cases.Count!=4)return;
        int target=Integer(Target,120);
        recommendation=cases.LastOrDefault(c=>c.P95<=budget && fps*2<=target);
        if(recommendation is not { } c){
            BudgetInfo.Text+=" "+T(fps*2>target?"targetTooLow":"benchOver");return;
        }
        multiplier=2;
        while(multiplier<4 && c.P95+c.Mid*(multiplier-1)<=budget && (multiplier+1)*fps<=target)multiplier++;
        BudgetInfo.Text+=" "+T("benchChoice",c.Name,c.Height,multiplier);
        BenchApply.IsEnabled=true;
    }

    private async void RunBenchmark(object sender,RoutedEventArgs e)
    {
        if(benchCancel!=null){benchCancel.Cancel();return;}
        if(busy||running)return;
        using var cancel=new CancellationTokenSource();
        benchCancel=cancel;busy=true;UpdateButtons();

        SampleGame.IsEnabled=GameLoad.IsEnabled=BenchApply.IsEnabled=BenchSource.IsEnabled=false;BenchStart.Content=T("cancel");
        cases.Clear();Recommend();BenchResult.Text=T("testing");
        try{
            var info=new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory,"fluxscale-engine.exe")){
                WorkingDirectory=AppContext.BaseDirectory,UseShellExecute=false,CreateNoWindow=true,
                RedirectStandardOutput=true,RedirectStandardError=true
            };
            info.ArgumentList.Add("--benchmark");
            if(Gpu.SelectedIndex>0)info.ArgumentList.Add(Gpu.SelectedIndex==1?"high-performance":"low-power");
            using var process=Process.Start(info)??throw new IOException(T("launch"));
            using var timeout=new CancellationTokenSource(TimeSpan.FromMinutes(3));
            using var linked=CancellationTokenSource.CreateLinkedTokenSource(cancel.Token,timeout.Token);
            using var registration=linked.Token.Register(()=>{try{process.Kill();}catch(Exception ex){Debug.WriteLine(ex);}});
            var errors=process.StandardError.ReadToEndAsync();
            while(await process.StandardOutput.ReadLineAsync(linked.Token) is string line){
                var v=JsonSerializer.Deserialize<JsonElement>(line);
                var c=new Case(v.GetProperty("model").GetString()!,v.GetProperty("index").GetInt32(),
                    v.GetProperty("height").GetInt32(),v.GetProperty("pair").GetDouble(),v.GetProperty("mid").GetDouble(),v.GetProperty("p95").GetDouble());
                if(cases.Count==0)BenchResult.Text=v.GetProperty("gpu").GetString()+" · 1920 × 1080";
                cases.Add(c);
                BenchResult.Text+="\n"+T("benchRow",c.Name,c.Height,c.Pair,c.Mid,c.P95,v.GetProperty("memory").ToString());
            }
            await process.WaitForExitAsync(linked.Token);
            if(process.ExitCode!=0||cases.Count!=4){LogEngine(await errors);throw new IOException(T("benchFailed"));}
            Recommend();
        }catch(OperationCanceledException){if(!closed)BenchResult.Text=T(cancel.IsCancellationRequested?"cancelled":"benchFailed");}
        catch(Exception ex){if(!closed)BenchResult.Text=ex.Message;}
        finally{
            benchCancel=null;busy=false;
            if(!closed){
                SampleGame.IsEnabled=GameLoad.IsEnabled=BenchSource.IsEnabled=true;BenchStart.Content=T("benchmark");UpdateButtons();
            }
        }
    }
    private void UseBenchmark(object sender,RoutedEventArgs e)
    {
        if(recommendation is not {} c || running || busy)return;
        Apply(ReadSettings() with{Generate=true,Fast=true,FrameModel=c.Index,MotionSize=c.Height==360?2:3,
            Mode=multiplier==2?0:multiplier-1,RenderPath=0,LinearTime=0,MotionPasses=0,RepairMode=0,Smart=false});
        PresetHint.Text=T("presetApplied",T("benchmark"));
    }
}
