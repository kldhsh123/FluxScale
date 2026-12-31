using System.Text.Json;
using Windows.ApplicationModel;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using System.Runtime.InteropServices;

namespace FluxScale;

public sealed partial class MainWindow
{
    private sealed record AppBehavior(bool CloseToTray = false, bool StartMinimized = false);
    private static string BehaviorPath => Path.Combine(ProfileDir, "behavior.json");
    private bool allowExit;

    private void InitBehavior()
    {
        var prev = applying;
        applying = true;
        try
        {
            AppBehavior b = File.Exists(BehaviorPath)
                ? JsonSerializer.Deserialize<AppBehavior>(File.ReadAllText(BehaviorPath)) ?? new()
                : new();
            CloseToTray.IsChecked = b.CloseToTray;
            StartMinimized.IsChecked = b.StartMinimized;
        }
        catch
        {
            CloseToTray.IsChecked = false;
            StartMinimized.IsChecked = false;
        }
        finally { applying = prev; }
    }

    private void SaveBehavior()
    {
        try
        {
            Directory.CreateDirectory(ProfileDir);
            File.WriteAllText(BehaviorPath, JsonSerializer.Serialize(new AppBehavior(
                CloseToTray.IsChecked == true,
                StartMinimized.IsChecked == true)));
        }
        catch (Exception ex) { Status.Text = ex.Message; }
    }

    private void WriteStartupShortcut()
    {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell", true)!)!;
        dynamic shortcut = shell.CreateShortcut(StartupFile);
        shortcut.TargetPath = Environment.ProcessPath!;
        shortcut.Arguments = StartMinimized.IsChecked == true ? "--tray" : "";
        shortcut.WorkingDirectory = AppContext.BaseDirectory;
        shortcut.Save();
    }

    private void BehaviorChanged(object sender, RoutedEventArgs e)
    {
        if (applying) return;
        SaveBehavior();
        if (!Packaged && Login.IsChecked == true && File.Exists(StartupFile))
        {
            try { WriteStartupShortcut(); }
            catch (Exception ex) { Status.Text = ex.Message; }
        }
    }

    internal bool ShouldLaunchInTray(bool startupTask) =>
        Environment.GetCommandLineArgs().Contains("--tray")
        || (startupTask && StartMinimized.IsChecked == true);

    internal void StartInTray()
    {
        if (!HideToTrayCore()) Activate();
    }

    private void Navigate(object sender,RoutedEventArgs e)
    {
        var button = (Button)sender;
        string page = (string)button.Tag;
        GameOptions.Visibility = page == "all" ? Visibility.Visible : Visibility.Collapsed;
        AppSection.Visibility = page == "app" ? Visibility.Visible : Visibility.Collapsed;
        foreach(var item in Sections.Children.OfType<Button>())
            item.Style=(Style)Application.Current.Resources[ReferenceEquals(item,sender)?"AccentButtonStyle":"DefaultButtonStyle"];
        Options.ChangeView(null,0,null,true);
    }

    private static string StartupFile=>Path.Combine(Environment.GetCommandLineArgs().Contains("--test-profiles") ? ProfileDir : Environment.GetFolderPath(Environment.SpecialFolder.Startup),"FluxScale.lnk");
    [DllImport("kernel32.dll")]
    private static extern int GetCurrentPackageFullName(ref uint length, nint buffer);

    private static bool HasPackageIdentity()
    {
        uint length = 0;
        return GetCurrentPackageFullName(ref length, 0) == 122; // ERROR_INSUFFICIENT_BUFFER
    }

    private static bool Packaged => HasPackageIdentity();
    private async Task UpdateStartup(bool? enable = null)
    {
        if (!Packaged)
        {
            Login.IsChecked = File.Exists(StartupFile);
            return;
        }
        Login.IsEnabled = false;
        try
        {
            var task = await StartupTask.GetAsync("FluxScaleStartup");
            if (enable == true && task.State == StartupTaskState.Disabled)
                await task.RequestEnableAsync();
            else if (enable == false && task.State == StartupTaskState.Enabled)
                task.Disable();
            Login.IsChecked = task.State is StartupTaskState.Enabled or StartupTaskState.EnabledByPolicy;
            Login.IsEnabled = task.State is StartupTaskState.Disabled or StartupTaskState.Enabled;
        }
        catch (Exception ex) { Status.Text = ex.Message; }
    }

    private async void LoginChanged(object sender,RoutedEventArgs e)
    {
        if (Packaged)
        {
            await UpdateStartup(Login.IsChecked);
            return;
        }
        try
        {
            if(Login.IsChecked==true) WriteStartupShortcut();
            else File.Delete(StartupFile);
        }
        catch(Exception ex){Status.Text=ex.Message;}
        Login.IsChecked=File.Exists(StartupFile);
    }

    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    private struct NotifyData
    {
        public uint Size;
        public nint Window;
        public uint Id,Flags,Message;
        public nint Icon;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=128)] public string Tip;
        public uint State,Mask;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=256)] public string Info;
        public uint Version;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=64)] public string Title;
        public uint InfoFlags;
        public Guid Guid;
        public nint Balloon;
    }
    [StructLayout(LayoutKind.Sequential)]
    private struct CursorPoint { public int X, Y; }
    [DllImport("shell32.dll",CharSet=CharSet.Unicode)]
    private static extern bool Shell_NotifyIconW(uint command,ref NotifyData data);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    private static extern nint LoadImageW(nint module,string path,uint type,int width,int height,uint flags);
    [DllImport("user32.dll")] private static extern bool DestroyIcon(nint icon);
    [DllImport("user32.dll")] private static extern nint CreatePopupMenu();
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern bool AppendMenuW(nint menu,uint flags,nuint id,string text);
    [DllImport("user32.dll")] private static extern int TrackPopupMenuEx(nint menu,uint flags,int x,int y,nint hwnd,nint tpmParams);
    [DllImport("user32.dll")] private static extern bool DestroyMenu(nint menu);
    [DllImport("user32.dll")] private static extern bool GetCursorPos(out CursorPoint pt);
    [DllImport("user32.dll")] private static extern bool PostMessageW(nint hwnd,uint msg,nint wParam,nint lParam);
    private static string LogoPath=>Path.Combine(AppContext.BaseDirectory,"Assets","FluxScale.ico");
    private NotifyData tray;

    private bool HideToTrayCore()
    {
        if (tray.Window != 0)
        {
            AppWindow.Hide();
            return true;
        }
        tray=new NotifyData{Size=(uint)Marshal.SizeOf<NotifyData>(),Window=WinRT.Interop.WindowNative.GetWindowHandle(this),
            Id=1,Flags=7,Message=Hotkeys.TrayMessage,Icon=LoadImageW(0,LogoPath,1,0,0,0x50),Tip="FluxScale · "+T("restoreTray"),Info="",Title=""};
        if(Shell_NotifyIconW(0,ref tray)) { AppWindow.Hide(); return true; }
        RemoveTray();
        Status.Text=T("trayError");
        return false;
    }

    private void HideToTray(object sender,RoutedEventArgs e) => HideToTrayCore();

    private void RemoveTray()
    {
        if(tray.Window!=0)Shell_NotifyIconW(2,ref tray);
        if(tray.Icon!=0)DestroyIcon(tray.Icon);
        tray=default;
    }
    private void RestoreTray()
    {
        if(closed)return;
        RemoveTray();
        AppWindow.Show();
        Activate();
        OnWindowRestoredFromTray();
    }
    private void ExitApp()
    {
        if(closed)return;
        allowExit=true;
        RemoveTray();
        Disconnect();
        Close();
        Application.Current.Exit();
    }
    private void ShowTrayMenu()
    {
        if(closed || tray.Window==0)return;
        var menu=CreatePopupMenu();
        if(menu==0){RestoreTray();return;}
        try
        {
            AppendMenuW(menu,0,1,T("trayOpen"));
            AppendMenuW(menu,0x0800,0,"");
            AppendMenuW(menu,0,2,T("trayExit"));
            GetCursorPos(out var pt);
            SetForegroundWindow(tray.Window);
            int cmd=TrackPopupMenuEx(menu,0x0102,pt.X,pt.Y,tray.Window,0);
            PostMessageW(tray.Window,0,0,0);
            if(cmd==1)RestoreTray();
            else if(cmd==2)ExitApp();
        }
        finally{DestroyMenu(menu);}
    }

    private const string QqGroupNumber = "330316577";
    private async void OpenCommunityLink(object sender, RoutedEventArgs e)
    {
        var url = ((sender as FrameworkElement)?.Tag as string) switch
        {
            "discord" => "https://discord.gg/CKrvgCyK4y",
            "qq" => "https://qm.qq.com/cgi-bin/qm/qr?k=7rvmrvR100Is9aAp0ZsjmfiG7e0Cv6ZB&jump_from=webapi&authKey=mEN/epjvPHcT+Sb61/XO0Mi5egs2xJBhZm9Wm5MmgEWrpNa0ZOY3fzUf+pvqfijD",
            "issues" => "https://github.com/kldhsh123/FluxScale/issues",
            _ => null
        };
        if (url == null) return;
        try
        {
            CommunityStatus.Visibility = Visibility.Collapsed;
            CommunityStatus.Text = "";
            await Launcher.LaunchUriAsync(new Uri(url));
        }
        catch (Exception ex) when (!closed)
        {
            CommunityStatus.Text = ex.Message;
            CommunityStatus.Visibility = Visibility.Visible;
        }
    }

    private void CopyQqGroup_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var package = new DataPackage();
            package.SetText(QqGroupNumber);
            Clipboard.SetContent(package);
            Clipboard.Flush();
            CommunityStatus.Text = T("qqGroupCopied", QqGroupNumber);
            CommunityStatus.Visibility = Visibility.Visible;
        }
        catch (Exception ex)
        {
            CommunityStatus.Text = ex.Message;
            CommunityStatus.Visibility = Visibility.Visible;
        }
    }
}
