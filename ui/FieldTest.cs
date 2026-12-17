using System.Diagnostics;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
namespace FluxScale;
public sealed partial class MainWindow
{
    private ComboBox[] RowPickers=>[RowA,RowB,RowC,RowD];
    private CancellationTokenSource? trialCancel;
    private Settings? trialPlan;
    private string? trialTarget;
    private async void StartTrial(object sender,RoutedEventArgs e)
    {
        if(busy||running||Targets.SelectedItem is not ComboBoxItem {Tag:JsonElement item}){
            TrialResult.Text=T("needGame");return;
        }
        var cfg=ReadSettings() with {Countdown=0,Smart=false};
        trialTarget=item.GetProperty("hwnd").GetString();
        trialPlan=null;TrialApply.IsEnabled=false;
        using var cancel=new CancellationTokenSource();
        trialCancel=cancel;busy=true;UpdateButtons();
        var runs=new List<(Settings cfg,double fps,double input,double delay,double wait,double capture,double gpu,double vram,double hz,double cost)>();
        try{
            // Compare the user's profile and two alternatives against a no-FG baseline.
            var variants=new[]{cfg with{Generate=false},cfg with{Generate=true}}
                .Concat(Enumerable.Range(0,3).Where(m=>m!=cfg.FrameModel).Select(m=>cfg with{Generate=true,FrameModel=m,MotionSize=2,Fast=true}));
            foreach(var variant in variants){
                cancel.Token.ThrowIfCancellationRequested();
                var reply=await Request("start",variant);
                if(reply.GetProperty("state").GetString()=="error")throw new IOException(EngineText(reply.GetProperty("message").GetString()));
                var clock=Stopwatch.StartNew();
                var data=new List<JsonElement>();
                long seen=-1;
                int target=variant.Generate?8:6;
                while(data.Count<target){
                    await Task.Delay(250,cancel.Token);
                    if(clock.Elapsed.TotalSeconds>50)throw new TimeoutException(T("trialTimeout"));
                    var status=await Request("status");
                    var phase=status.GetProperty("state").GetString();
                    if(phase=="error")throw new IOException(EngineText(status.GetProperty("message").GetString()));
                    if(phase=="idle")throw new IOException(T("needGame"));
                    if(phase!="running")continue;
                    long frame=status.GetProperty("frames").GetInt64();
                    if(frame<=0||frame==seen)continue;
                    if(seen>=0)data.Add(status);
                    seen=frame;
                    Track(status);
                    TrialResult.Text=Status.Text=T("trialProgress",runs.Count+1,data.Count,target);
                }
                await Request("stop");
                double Avg(string key)=>data.Where(d=>d.TryGetProperty(key,out var v)&&v.ValueKind==JsonValueKind.Number).Select(d=>d.GetProperty(key).GetDouble()).DefaultIfEmpty(double.NaN).Average();
                runs.Add((variant,Avg("output_fps"),Avg("fps"),Avg("delay_ms"),Avg("surface_p95_ms"),Avg("capture_ms"),Avg("adapter_busy"),Avg("capacity_mib")-Avg("dedicated_mib"),Avg("monitor_hz"),Avg("gpu_pair_ms")+Avg("gpu_mid_ms")));
            }
            if(!runs.Any(r=>r.fps>0))throw new IOException(T("trialTimeout"));
            var baseline=runs[0];
            var best=runs.Where(r=>r.fps>0).MaxBy(r=>Math.Min(r.fps,r.hz>0?r.hz:360)/(1+(r.delay+r.wait*0.25)/100));
            var latency=best.wait>1000/Math.Max(1,best.input)?2:1;
            var cap=Math.Min(baseline.input,(best.hz>0?best.hz:cfg.Target)/(best.cfg.Generate?2:1));
            if(best.cost>0 && best.cfg.Generate)cap=Math.Min(cap,900/best.cost);
            trialPlan=best.cfg with{Latency=latency,Countdown=ReadSettings().Countdown};
            string Name(Settings s)=>s.Generate?new[]{"FlyHighFG","FlyHighFG2","FlyHighFG2s"}[s.FrameModel]+" · "+((string[])MotionSize.ItemsSource)[s.MotionSize]:T("off");
            TrialResult.Text=string.Join("\n",runs.Select(r=>T("trialLine",Name(r.cfg),r.input,r.fps,r.delay,r.capture,r.wait)))+
                "\n"+T("trialBest",Name(best.cfg),latency,Math.Floor(cap),best.gpu,best.vram);
            TrialApply.IsEnabled=true;
        }catch(OperationCanceledException){TrialResult.Text=T("cancelled");}
        catch(Exception ex){TrialResult.Text=ex.Message;}
        finally{
            if(!closed && engine!=null)try{await Request("stop");}catch(Exception ex){LogEngine(ex.Message);Disconnect();}
            busy=false;trialCancel=null;
            if(!closed){Status.Text=T("idle");UpdateButtons();}
        }
    }
    private void ApplyTrial(object sender,RoutedEventArgs e)
    {
        if(busy||running||trialPlan==null||Targets.SelectedItem is not ComboBoxItem {Tag:JsonElement item}||item.GetProperty("hwnd").GetString()!=trialTarget){TrialResult.Text=T("needGame");return;}
        var plan=trialPlan;
        Apply(ReadSettings() with{Generate=plan.Generate,FrameModel=plan.FrameModel,Smart=false,Fast=plan.Fast,MotionSize=plan.MotionSize,Latency=plan.Latency});
        TrialApply.IsEnabled=false;
        Status.Text=T("presetApplied",T("trialStart"));
    }
}
