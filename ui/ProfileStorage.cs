using Microsoft.UI.Xaml;
using System.Text.Json;
using Windows.Storage.Pickers;
namespace FluxScale;

public sealed partial class MainWindow
{
    private sealed record Archive(int Schema,Dictionary<string,Settings> Profiles);
    private static Settings Shared(Settings s)=>s with{
        AutoStart=false,Executable=null,WindowKey=null,ProcessName="",Screen=null,Dxgi=false,Backend=0,GpuId=null,CaptureCard=0,Transfer=0,TransferLimit=0,FallbackEnabled=true,
        PauseEnabled=false,ToggleEnabled=false,OsdEnabled=false,AutoGrabEnabled=false,Csv=false,GpuPriorityLevel=1
    };
    private static Settings Validate(Settings? s){
        if(s==null || s.Schema!=1 || s.FrameEngine is <0 or >4 || s.FluxModel<0 || s.FluxModel>=FluxModels.Length || s.RifeModel<0 || s.RifeModel>=RifeModels.Length || s.FxMode is <0 or >5 || s.FxVersion is <0 or >3 || s.FxBackend is <0 or >2 || s.Mode is <0 or >4 || s.FrameModel is <0 or >2 ||
            s.MotionSize is <0 or >9 || s.Filter is < -1 or >6 || s.Target is <24 or >360 ||
            s.Depth is <1 or >3 || s.Latency is <1 or >3 || s.Osd is <0 or >2 ||
            s.Font is <12 or >36 || s.Alpha is <0 or >100 || s.Fov is <10 or >170 ||
            s.Countdown is <0 or >15 || s.Ratio is <0 or >4 || s.Sync is <0 or >2 ||
            s.AnchorMode is <0 or >3 || s.MotionPasses is <0 or >4 || s.RepairMode is <0 or >3 || s.Trajectory is <0 or >2 ||
            s.RenderPath is <0 or >2 || s.LinearTime is <0 or >2 || s.BlendMode is <0 or >2 ||
            s.Strength is <0 or >100 || s.WarpStrength is <0 or >100 || s.PointerScale is <50 or >300 ||
            s.CaptureCard is <0 or >2 || s.Transfer is <0 or >2 || s.TransferLimit is <0 or >2 || s.Backend is <0 or >1 || s.GpuPriorityLevel is <0 or >1 ||
            s.GpuId!=null && !System.Text.RegularExpressions.Regex.IsMatch(s.GpuId,@"\A(?:[0-9a-f]{4,8}:[0-9a-f]{4,8}(?:#[1-9][0-9]*)?|luid:[0-9a-f]{16})\z") ||
            s.Gpu is <0 or >2 || s.Corner is <0 or >3 || s.Color is <0 or >2 ||
            s.Rows is {Length:>4} || s.Rows?.Any(x=>x<0||x>7)==true ||
            s.Regions is {Length:>16} || s.Regions?.Any(r=>r is not {Length:4} || r[0]<0||r[1]<0||r[2]>10000||r[3]>10000||r[0]>=r[2]||r[1]>=r[3])==true ||
            s.Crop!=null && (s.Crop is not {Length:4} || s.Crop[0]<0||s.Crop[1]<0||s.Crop[2]>10000||s.Crop[3]>10000||s.Crop[0]>=s.Crop[2]||s.Crop[1]>=s.Crop[3]))
            throw new InvalidDataException(T("badProfile"));
        return s;
    }
    private static Settings ImportSettings(string path){
        if(new FileInfo(path).Length>262144)throw new InvalidDataException(T("badProfile"));
        var data=JsonSerializer.Deserialize<JsonElement>(File.ReadAllText(path));
        if(data.ValueKind!=JsonValueKind.Object || !data.TryGetProperty("Generate",out _))throw new InvalidDataException(T("badProfile"));
        return Validate(data.Deserialize<Settings>());
    }
    private static Settings LoadSafe(string path){
        try{return ImportSettings(path);}
        catch(Exception ex) when((ex is JsonException or InvalidDataException or IOException)&&File.Exists(path+".bak")){
            var valid=ImportSettings(path+".bak");
            var tmp=path+"."+Guid.NewGuid();
            File.Copy(path+".bak",tmp);
            File.Replace(tmp,path,path+".corrupt-"+Guid.NewGuid());
            return valid;
        }
    }
    private static void WriteProfile(string path,Settings s){
        var temp=path+"."+Guid.NewGuid();
        try{
            File.WriteAllText(temp,JsonSerializer.Serialize(Validate(s)));
            if(File.Exists(path))File.Replace(temp,path,path+".bak");
            else {File.Move(temp,path);File.Copy(path,path+".bak",true);}
        }finally{File.Delete(temp);}
    }
    private async void ArchiveProfiles(object sender,RoutedEventArgs e){
        if(editing||busy||running){Status.Text=T("stopFirst");return;}
        editing=true;
        try{
            var hwnd=WinRT.Interop.WindowNative.GetWindowHandle(this);
            Directory.CreateDirectory(ProfileDir);
            if(ReferenceEquals(sender,BackupProfiles)){
                var picker=new FileSavePicker{SuggestedFileName="FluxScale-"+DateTime.Now.ToString("yyyyMMdd-HHmmss")};
                picker.FileTypeChoices.Add("JSON",new List<string>{".json"});
                WinRT.Interop.InitializeWithWindow.Initialize(picker,hwnd);
                var file=await picker.PickSaveFileAsync();
                if(file==null)return;
                var profiles=Profiles.Items.OfType<string>().ToDictionary(n=>n,ReadProfile);
                var path=Path.Combine(ProfileDir,"default.json");
                profiles[""]=File.Exists(path)?LoadSafe(path):new Settings();
                await File.WriteAllTextAsync(file.Path,JsonSerializer.Serialize(new Archive(1,profiles)));
            }else{
                var picker=new FileOpenPicker();
                picker.FileTypeFilter.Add(".json");
                WinRT.Interop.InitializeWithWindow.Initialize(picker,hwnd);
                var file=await picker.PickSingleFileAsync();
                if(file==null)return;
                if(new FileInfo(file.Path).Length>16777216)throw new InvalidDataException(T("badProfile"));
                var a=JsonSerializer.Deserialize<Archive>(await File.ReadAllTextAsync(file.Path));
                if(a is not {Schema:1,Profiles.Count:>0 and <=1000})throw new InvalidDataException(T("badProfile"));
                foreach(var (name,s) in a.Profiles){
                    if(name.Length>150||name.IndexOfAny(Path.GetInvalidFileNameChars())>=0||name.EndsWith('.')||name!=name.Trim())throw new InvalidDataException(T("badProfile"));
                    Validate(s);
                }
                foreach(var (name,s) in a.Profiles){
                    var stem=name.Length>0?name:"Default";
                    string next=stem;
                    for(int i=2;File.Exists(Path.Combine(ProfileDir,$"game-{next}.json"));i++)next=$"{stem} ({i})";
                    WriteProfile(Path.Combine(ProfileDir,$"game-{next}.json"),s with{AutoStart=false,PauseEnabled=false,ToggleEnabled=false,OsdEnabled=false,AutoGrabEnabled=false});
                    Profiles.Items.Add(next);
                }
            }
            Status.Text=T("saved");
        }catch(Exception ex){Status.Text=ex.Message;}
        finally{editing=false;}
    }
}
