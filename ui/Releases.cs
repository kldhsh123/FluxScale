using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
using Windows.Storage.Pickers;
namespace FluxScale;

public sealed partial class MainWindow
{
    private static readonly HttpClient Releases=new(){Timeout=TimeSpan.FromSeconds(45),MaxResponseContentBufferSize=2*1024*1024};
    private static string UpdatesFile=>Path.Combine(ProfileDir,"updates.json");
    private sealed record ReleasePrefs(bool Enabled=true,string? Ignored=null);
    private ReleasePrefs updatePrefs=new();
    private string? updateTag,downloadName,expectedHash;
    private bool checking;
    private readonly TextBlock ReleaseTitle=new(){FontSize=20};
    private readonly CheckBox AutoUpdate=new();
    private readonly Button CheckUpdate=new();
    private readonly Button GetUpdate=new(){Visibility=Visibility.Collapsed};
    private readonly Button SkipUpdate=new(){Visibility=Visibility.Collapsed};
    private readonly TextBlock UpdateStatus=new(){TextWrapping=TextWrapping.Wrap,IsTextSelectionEnabled=true};
    partial void TranslateReleases()
    {
        AutoUpdate.Content=T("autoUpdate");CheckUpdate.Content=T("checkUpdate");
        ReleaseTitle.Text=T("releaseTitle");GetUpdate.Content=T("getUpdate");SkipUpdate.Content=T("skipUpdate");
    }
    partial void InitReleases()
    {
        if(Packaged)return;
        ReleaseHost.Visibility=Visibility.Visible;
        ReleaseHost.Children.Add(ReleaseTitle);
        ReleaseHost.Children.Add(AutoUpdate);
        var actions=new StackPanel{Orientation=Orientation.Horizontal,Spacing=8};
        actions.Children.Add(CheckUpdate);
        actions.Children.Add(GetUpdate);
        actions.Children.Add(SkipUpdate);
        ReleaseHost.Children.Add(actions);
        ReleaseHost.Children.Add(UpdateStatus);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(AutoUpdate,nameof(AutoUpdate));
        AutoUpdate.Click+=UpdatePreference;
        CheckUpdate.Click+=CheckRelease;
        GetUpdate.Click+=DownloadRelease;
        SkipUpdate.Click+=IgnoreRelease;
        try{if(File.Exists(UpdatesFile))updatePrefs=JsonSerializer.Deserialize<ReleasePrefs>(File.ReadAllText(UpdatesFile))??new();}
        catch(Exception ex){LogEngine(ex.Message);}
        AutoUpdate.IsChecked=updatePrefs.Enabled;
        if(updatePrefs.Enabled && !Environment.GetCommandLineArgs().Contains("--test-profiles"))
            _=FindRelease(true);
    }
    private void UpdatePreference(object sender,RoutedEventArgs e)
    {
        updatePrefs=updatePrefs with{Enabled=AutoUpdate.IsChecked==true};
        try{Directory.CreateDirectory(ProfileDir);File.WriteAllText(UpdatesFile,JsonSerializer.Serialize(updatePrefs));}
        catch(Exception ex){UpdateStatus.Text=ex.Message;}
    }
    private void IgnoreRelease(object sender,RoutedEventArgs e)
    {
        if(LogNotice.Text==T("available",updateTag??""))LogNotice.Text="";
        updatePrefs=updatePrefs with{Ignored=updateTag};
        UpdateStatus.Text=T("ignored",updateTag??"");
        GetUpdate.Visibility=SkipUpdate.Visibility=Visibility.Collapsed;
        UpdatePreference(sender,e);
    }
    private async void CheckRelease(object sender,RoutedEventArgs e)=>await FindRelease(false);
    private static string Asset(string tag,string name)=>$"https://github.com/kldhsh123/FluxScale/releases/download/{tag}/{name}";
    private async Task FindRelease(bool automatic)
    {
        if(checking||Packaged)return;
        checking=true;CheckUpdate.IsEnabled=false;
        GetUpdate.Visibility=SkipUpdate.Visibility=Visibility.Collapsed;
        if(!automatic)UpdateStatus.Text="";
        try{
            using var request=new HttpRequestMessage(HttpMethod.Get,"https://api.github.com/repos/kldhsh123/FluxScale/releases/latest");
            request.Headers.UserAgent.ParseAdd("FluxScale/1.0");
            using var response=await Releases.SendAsync(request);
            response.EnsureSuccessStatusCode();
            var release=JsonSerializer.Deserialize<JsonElement>(await response.Content.ReadAsStringAsync());
            var tag=release.GetProperty("tag_name").GetString()??"";
            if(!Regex.IsMatch(tag,@"^v?[0-9]+[.][0-9]+[.][0-9]+$")||!Version.TryParse(tag.TrimStart('v'),out var next))
                throw new InvalidDataException(T("invalidRelease"));
            if(closed || (automatic && !updatePrefs.Enabled))return;
            if(next<=typeof(MainWindow).Assembly.GetName().Version){if(!automatic)UpdateStatus.Text=T("upToDate");return;}
            if(automatic&&updatePrefs.Ignored==tag)return;
            updateTag=tag;
            var notes=release.GetProperty("body").GetString()??"";
            UpdateStatus.Text=T("available",tag)+"\n"+notes[..Math.Min(notes.Length,2400)];
            SkipUpdate.Visibility=Visibility.Visible;
            LogNotice.Text=T("available",tag);
            downloadName=$"FluxScale-{next}-Setup.exe";
            var assets=release.GetProperty("assets").EnumerateArray().ToArray();
            var exe=assets.FirstOrDefault(a=>a.GetProperty("name").GetString()==downloadName);
            if(exe.ValueKind!=JsonValueKind.Object){UpdateStatus.Text+="\n"+T("noInstaller");return;}
            expectedHash=exe.TryGetProperty("digest",out var digest)&&digest.GetString() is string hash&&hash.StartsWith("sha256:")?hash[7..]:null;
            if(expectedHash==null){
                var sums=await Releases.GetStringAsync(Asset(tag,$"FluxScale-{next}-SHA256SUMS.txt"));
                expectedHash=sums.Split('\n').FirstOrDefault(l=>l.TrimEnd().EndsWith("  "+downloadName,StringComparison.Ordinal))?.Split(' ')[0];
            }
            if(!Regex.IsMatch(expectedHash??"","^[0-9a-fA-F]{64}$")){UpdateStatus.Text+="\n"+T("noInstaller");return;}
            GetUpdate.Visibility=Visibility.Visible;
        }catch(Exception ex) when(ex is HttpRequestException or OperationCanceledException or JsonException or InvalidOperationException or InvalidDataException or KeyNotFoundException or IOException){ /* Checks are silent when offline or given an invalid release. */ }
        finally{checking=false;CheckUpdate.IsEnabled=true;}
    }
    private async void DownloadRelease(object sender,RoutedEventArgs e)
    {
        if(checking||Packaged||downloadName==null||updateTag==null||expectedHash==null)return;
        checking=true;CheckUpdate.IsEnabled=GetUpdate.IsEnabled=SkipUpdate.IsEnabled=false;
        string? temp=null;
        try{
            var picker=new FileSavePicker{SuggestedFileName=Path.GetFileNameWithoutExtension(downloadName)};
            picker.FileTypeChoices.Add("FluxScale",new List<string>{".exe"});
            WinRT.Interop.InitializeWithWindow.Initialize(picker,WinRT.Interop.WindowNative.GetWindowHandle(this));
            var file=await picker.PickSaveFileAsync();
            if(file==null)return;
            UpdateStatus.Text=T("downloading");
            temp=file.Path+"."+Guid.NewGuid()+".part";
            using var timeout=new CancellationTokenSource(TimeSpan.FromMinutes(10));
            await using var input=await Releases.GetStreamAsync(Asset(updateTag,downloadName),timeout.Token);
            await using(var output=new FileStream(temp,FileMode.CreateNew,FileAccess.ReadWrite,FileShare.None,81920,true)){
                await input.CopyToAsync(output,timeout.Token);
                output.Position=0;
                var actual=Convert.ToHexString(await SHA256.HashDataAsync(output,timeout.Token));
                if(!actual.Equals(expectedHash,StringComparison.OrdinalIgnoreCase))throw new InvalidDataException(T("badHash"));
            }
            File.Move(temp,file.Path,true);temp=null;
            UpdateStatus.Text=T("verified",file.Path);
        }catch(Exception ex){UpdateStatus.Text=T("updateFailure",ex.Message);}
        finally{
            if(temp!=null)try{File.Delete(temp);}catch(Exception ex){LogEngine(ex.Message);}
            checking=false;CheckUpdate.IsEnabled=GetUpdate.IsEnabled=SkipUpdate.IsEnabled=true;
        }
    }
}
