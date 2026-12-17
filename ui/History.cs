using System.Text.Json;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Polyline=Microsoft.UI.Xaml.Shapes.Polyline;
using Microsoft.UI;
namespace FluxScale;
public sealed partial class MainWindow
{
    private readonly Queue<(DateTime time,double[] values)> samples=new();
    private long lastSample=-1;
    private static readonly string[] columns=["fps","output_fps","interval_ms","delay_ms","adapter_busy","generation_rate"];
    private void Track(JsonElement data){
        long frame=data.GetProperty("frames").GetInt64();
        if(frame==lastSample)return;
        lastSample=frame;
        var now=DateTime.UtcNow;
        samples.Enqueue((now,columns.Select(k=>data.TryGetProperty(k,out var v)&&v.ValueKind==JsonValueKind.Number?v.GetDouble():double.NaN).ToArray()));
        while(samples.Count>60 || (now-samples.Peek().time).TotalSeconds>60)samples.Dequeue();
    }
    private Action HistoryPanel(StackPanel host){
        var row=new StackPanel{Orientation=Orientation.Horizontal,Spacing=8};
        var select=new ComboBox{Width=220};
        var pause=new Button();
        var export=new Button{Content=T("export")};
        var note=new TextBlock{TextWrapping=Microsoft.UI.Xaml.TextWrapping.Wrap,IsTextSelectionEnabled=true};
        var graph=new Canvas{Height=115,Background=new SolidColorBrush(Windows.UI.Color.FromArgb(22,128,128,128))};
        foreach(var name in new[]{"rowFps","timeChart","loadChart"})select.Items.Add(T(name));
        select.SelectedIndex=0;
        row.Children.Add(select);row.Children.Add(pause);row.Children.Add(export);
        host.Children.Add(row);host.Children.Add(graph);host.Children.Add(note);
        var snapshot=samples.ToArray();
        bool frozen=false;
        void Paint(){
            pause.Content=T(frozen?"resume":"pause");
            graph.Children.Clear();
            if(snapshot.Length==0){note.Text=T("chartHint");return;}
            int first=Math.Max(0,select.SelectedIndex)*2;
            double max=first==4?100:Math.Max(1,Math.Ceiling(snapshot.SelectMany(s=>s.values.Skip(first).Take(2)).Where(double.IsFinite).DefaultIfEmpty().Max()));
            var colors=new[]{Colors.DeepSkyBlue,Colors.DarkOrange};
            for(int i=0;i<2;i++){
                Polyline? line=null;
                foreach(var s in snapshot){
                    var value=s.values[first+i];
                    if(!double.IsFinite(value)){line=null;continue;}
                    if(line==null){line=new Polyline{Stroke=new SolidColorBrush(colors[i]),StrokeThickness=2};graph.Children.Add(line);}
                    line.Points.Add(new Windows.Foundation.Point(Math.Max(0,graph.ActualWidth-2)*(1-(snapshot[^1].time-s.time).TotalSeconds/60),112-109*value/max));
                }
            }
            note.Text=T("chartRange",max,snapshot.Length);
        }
        pause.Click+=(_,_)=>{frozen=!frozen;if(!frozen)snapshot=samples.ToArray();Paint();};
        graph.SizeChanged+=(_,_)=>Paint();
        select.SelectionChanged+=(_,_)=>Paint();
        export.Click+=(_,_)=>{
            try{
                Directory.CreateDirectory(LogsDir);
                string path=System.IO.Path.Combine(LogsDir,$"history-{DateTime.Now:yyyyMMdd-HHmmss-fff}.csv");
                File.WriteAllLines(path,new[]{"utc,"+string.Join(",",columns)}.Concat(snapshot.Select(s=>s.time.ToString("O")+","+string.Join(",",s.values.Select(v=>double.IsFinite(v)?v.ToString(System.Globalization.CultureInfo.InvariantCulture):"")))));
                LogNotice.Text=path;
                export.Content=T("saved");
            }catch(Exception ex){note.Text=ex.Message;}
        };
        return ()=>{if(!frozen){snapshot=samples.ToArray();Paint();}};
    }
}
