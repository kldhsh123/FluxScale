using System.Diagnostics;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Windowing;
using Windows.Storage.Pickers;

namespace FluxScale;

public sealed partial class MainWindow
{
    private readonly DispatcherTimer watcher=new(){Interval=TimeSpan.FromSeconds(3)};
    private readonly HashSet<int> observed=new();
    private bool watching;
    private void RefreshScreens()
    {
        var selected=ScreenPicker.SelectedItem as ComboBoxItem;
        var key=selected?.Tag as string;
        ScreenPicker.Items.Clear();
        ScreenPicker.Items.Add(new ComboBoxItem{Content=T("gameDisplay"),Tag=""});
        var areas=DisplayArea.FindAll();
        for(int i=0;i<areas.Count;i++)
        {
            var area=areas[i];
            var r=area.OuterBounds;
            ScreenPicker.Items.Add(new ComboBoxItem{Content=$"{area.DisplayId.Value} · {r.Width} × {r.Height}",Tag=$"{r.X},{r.Y}"});
        }
        SelectScreen(key);
    }

    private void SelectScreen(string? key)
    {
        ScreenPicker.SelectedIndex=Enumerable.Range(0,ScreenPicker.Items.Count)
            .FirstOrDefault(i=>((ComboBoxItem)ScreenPicker.Items[i]).Tag as string==key);
    }

    private async void DetectGame(object? sender,object e)
    {
        if(editing || watching || busy || running || closed || Profiles.Items.Count<=1)return;
        watching=true;
        try
        {
            var active=new HashSet<int>();
            foreach(var name in Profiles.Items.OfType<string>().ToList())
            {
                var path=Path.Combine(ProfileDir,$"game-{name}.json");
                if(!File.Exists(path))continue;
                var cfg=ReadProfile(name);
                if(!cfg.AutoStart || string.IsNullOrEmpty(cfg.ProcessName))continue;
                foreach(var process in Process.GetProcessesByName(cfg.ProcessName))
                using(process)
                {
                    var id=process.Id;
                    if(process.MainWindowHandle==0)continue;
                    if(cfg.Executable!=null && !string.Equals(process.MainModule?.FileName,cfg.Executable,StringComparison.OrdinalIgnoreCase))continue;
                    active.Add(id);
                    if(observed.Contains(id))continue;
                    observed.Add(id);
                    await Execute(async ()=>{
                        await LoadWindows();
                        var match=Targets.Items.OfType<ComboBoxItem>().FirstOrDefault(x=>x.Tag is JsonElement item && item.GetProperty("pid").GetInt32()==id);
                        if(match==null){observed.Remove(id);return;}
                        Profiles.SelectedItem=name;
                        if(Targets.SelectedItem is not ComboBoxItem {Tag:JsonElement chosen} || chosen.GetProperty("pid").GetInt32()!=id)Targets.SelectedItem=match;
                        Display(await Request("start"));
                    });
                    return;
                }
            }
            observed.IntersectWith(active);
        }
        catch(Exception ex){Status.Text=ex.Message;}
        finally{watching=false;}
    }

    private bool editing;
    private string? executable;

    private static Settings ReadProfile(string name)
    {
        var path=Path.Combine(ProfileDir,$"game-{name}.json");
        var cfg=JsonSerializer.Deserialize<Settings>(File.ReadAllText(path))??new();
        // Older profiles used the filename as the process name. Empty means explicitly detached.
        return cfg with {ProcessName=cfg.ProcessName??Path.GetFileNameWithoutExtension(cfg.Executable)??name};
    }

    private void ShowBinding()
    {
        BindingLabel.Visibility=Profiles.SelectedIndex>0?Visibility.Visible:Visibility.Collapsed;
        BindingLabel.Text=processName.Length==0?T("unbound"):processName+".exe";
        ToolTipService.SetToolTip(BindingLabel,executable??BindingLabel.Text);
    }

    private void ProfileRightTapped(object sender,Microsoft.UI.Xaml.Input.RightTappedRoutedEventArgs e)
    {
        if(busy || running || editing || e.OriginalSource is not DependencyObject source)return;
        DependencyObject? element=source;
        while(element!=null && element!=Profiles && element is not ListViewItem)
            element=Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(element);
        if(element is not ListViewItem row)return;
        int index=Profiles.IndexFromContainer(row);
        if(index<=0)return;
        Profiles.SelectedIndex=index;
        var menu=new MenuFlyout();
        foreach(var key in new[]{"rename","bindCurrent","bindExe","unbind","copy","remove"}){
            var item=new MenuFlyoutItem{Text=T(key),Tag=key,IsEnabled=key switch{
                "bindCurrent"=>gameName!=null,"unbind"=>processName.Length>0,_=>true}};
            item.Click+=ManageProfile;
            menu.Items.Add(item);
        }
        menu.ShowAt(Profiles,e.GetPosition(Profiles));
        e.Handled=true;
    }
    private async void ManageProfile(object sender,RoutedEventArgs e)
    {
        if(editing || busy || running)return;
        editing=true;
        var action=(string)((MenuFlyoutItem)sender).Tag;
        try{
            var cfg=ReadSettings();
            var name=Profiles.SelectedItem as string;
            var hwnd=WinRT.Interop.WindowNative.GetWindowHandle(this);
            if(action is "bindCurrent" or "bindExe" or "unbind"){
                if(name==null)return;
                string? selectedPath=null;
                string selectedName="";
                if(action=="bindCurrent"){
                    if(gameName==null)return;
                    selectedName=gameName;
                    selectedPath=gamePath;
                }else if(action=="bindExe"){
                    var picker=new FileOpenPicker();
                    picker.FileTypeFilter.Add(".exe");
                    WinRT.Interop.InitializeWithWindow.Initialize(picker,hwnd);
                    var file=await picker.PickSingleFileAsync();
                    if(file==null)return;
                    selectedPath=file.Path;
                    selectedName=Path.GetFileNameWithoutExtension(file.Name);
                }
                var key=action=="bindCurrent" && Targets.SelectedItem is ComboBoxItem {Tag:JsonElement target}?TitleKey(target):null;
                var saved=ReadProfile(name) with {Executable=selectedPath,ProcessName=selectedName,WindowKey=key,AutoStart=false};
                File.WriteAllText(ProfileFile,JsonSerializer.Serialize(saved));
                windowKey=key;
                executable=selectedPath;
                processName=selectedName;
                AutoStart.IsChecked=false;
                ShowBinding();
                SelectProgram();
                UpdateButtons();
                Status.Text=T("saved");
                return;
            }
            if(action=="export"){
                var save=new FileSavePicker{SuggestedFileName=name??"FluxScale"};
                save.FileTypeChoices.Add("JSON",new List<string>{".json"});
                WinRT.Interop.InitializeWithWindow.Initialize(save,hwnd);
                var dest=await save.PickSaveFileAsync();
                if(dest!=null)await File.WriteAllTextAsync(dest.Path,JsonSerializer.Serialize(cfg));
                return;
            }
            if(action=="remove"){
                if(name==null)return;
                var confirm=new ContentDialog{XamlRoot=RootLayout.XamlRoot,Title=T(action),Content=name,PrimaryButtonText=T(action),CloseButtonText=T("cancel")};
                if(await confirm.ShowAsync()!=ContentDialogResult.Primary)return;
                File.Delete(ProfileFile);
                Profiles.SelectedIndex=0;
                Profiles.Items.Remove(name);
                return;
            }
            string? next;
            if(action=="import"||action=="exe"){
                var picker=new FileOpenPicker();
                picker.FileTypeFilter.Add(action=="exe"?".exe":".json");
                WinRT.Interop.InitializeWithWindow.Initialize(picker,hwnd);
                var file=await picker.PickSingleFileAsync();
                if(file==null)return;
                next=Path.GetFileNameWithoutExtension(file.Name);
                if(action=="exe")cfg=cfg with {Executable=file.Path,WindowKey=null,ProcessName=next,AutoStart=false};
                else cfg=(JsonSerializer.Deserialize<Settings>(await File.ReadAllTextAsync(file.Path))??new()) with {Dxgi=false,AutoStart=false,Executable=null,WindowKey=null,ProcessName="",PauseEnabled=false,ToggleEnabled=false,OsdEnabled=false};
            }else{
                if(action=="rename" && name==null)return;
                var input=new TextBox{Text=name??"",PlaceholderText=T("profileName")};
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(input,"ProfileNameInput");
                var dialog=new ContentDialog{XamlRoot=RootLayout.XamlRoot,Content=input,Title=T(action),PrimaryButtonText=T("save"),CloseButtonText=T("cancel")};
                if(await dialog.ShowAsync()!=ContentDialogResult.Primary)return;
                next=input.Text.Trim();
                if(action=="copy")cfg=cfg with {AutoStart=false,Executable=null,WindowKey=null,ProcessName=""};
            }
            if(string.IsNullOrWhiteSpace(next)||next.IndexOfAny(Path.GetInvalidFileNameChars())>=0 || next.EndsWith('.'))throw new IOException(T("profileName"));
            Directory.CreateDirectory(ProfileDir);
            var path=Path.Combine(ProfileDir,$"game-{next}.json");
            if(action=="rename" && name!=null){
                if(next==name)return;
                var old=ProfileFile;
                if(File.Exists(path) && !string.Equals(next,name,StringComparison.OrdinalIgnoreCase))throw new IOException(T("exists"));
                var saved=ReadProfile(name);
                File.WriteAllText(old,JsonSerializer.Serialize(saved));
                File.Move(old,path);
                Profiles.Items.Add(next);
                Profiles.SelectedItem=next;
                Profiles.Items.Remove(name);
                Apply(cfg);
                UpdateButtons();
                return;
            }
            if(File.Exists(path))throw new IOException(T("exists"));
            File.WriteAllText(path,JsonSerializer.Serialize(cfg));

            Profiles.Items.Add(next);
            Profiles.SelectedItem=next;
        }catch(Exception ex){Status.Text=ex.Message;}
        finally{editing=false;}
    }
}
