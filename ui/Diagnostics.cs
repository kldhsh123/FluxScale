using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation;
using Windows.ApplicationModel.DataTransfer;

namespace FluxScale;

public sealed partial class MainWindow
{
    private Window? diagnostics;
    private string sessionInfo="", resolutionInfo="", metrics="", liveData="";
    private Action? refreshDiagnostics;

    private void ToggleDiagnostics(object sender, RoutedEventArgs args)
    {
        if (!DebugToggle.IsOn) { diagnostics?.Close(); return; }
        if (diagnostics != null) { diagnostics.Activate(); return; }

        var window = new Window();
        diagnostics = window;
        window.AppWindow.SetIcon(LogoPath);
        ResizeForDpi(window, 840, 680);
        var stack = new StackPanel { Padding=new Thickness(22), Spacing=12 };
        var scroll = new ScrollViewer { Content=stack };
        window.Content=scroll;
        TextBlock Add(string id, double size=14)
        {
            var text=new TextBlock { FontSize=size, TextWrapping=TextWrapping.Wrap, IsTextSelectionEnabled=true };
            AutomationProperties.SetAutomationId(text,id);
            stack.Children.Add(text);
            return text;
        }
        var title=Add("DebugSession",20);
        var resolution=Add("ResolutionInfo");
        var timing=Add("Metrics",15);
        var detail=Add("LiveData");
        var chart=HistoryPanel(stack);
        var row=new StackPanel { Orientation=Orientation.Horizontal, Spacing=10 };
        var copy=new Button();
        var logs=new Button();
        row.Children.Add(copy);
        row.Children.Add(logs);
        stack.Children.Add(row);
        var notice=Add("CopyStatus");
        logs.Click+=OpenLogs_Click;
        copy.Click+=(_,_)=>{
            try {
                var package=new DataPackage();
                package.SetText(string.Join("\n",title.Text,resolution.Text,timing.Text,detail.Text));
                Clipboard.SetContent(package);
                Clipboard.Flush();
                notice.Text=T("debugCopied");
            } catch(Exception ex){notice.Text=ex.Message;}
        };
        refreshDiagnostics=()=>{
            scroll.RequestedTheme=RootLayout.RequestedTheme;
            window.Title="FluxScale · "+T("debugWindow");
            var state = lastState is { } snapshot ? snapshot.GetProperty("state").GetString() : null;
            var showStatus = state is "paused" or "resuming" or "idle" or "error";
            var session = sessionInfo;
            if (session.Length > 0 && GpuPrioritySummary() is { } priority) session += "  ·  " + priority;
            title.Text = session.Length == 0 ? Status.Text : showStatus ? Status.Text + "\n" + session : session;
            resolution.Text=resolutionInfo;
            timing.Text=metrics;
            detail.Text=liveData;
            chart();
            copy.Content=T("debugCopy");
            logs.Content=T("openLogs");
        };
        window.Closed+=(_,_)=>{
            diagnostics=null;
            refreshDiagnostics=null;
            if(!closed) DebugToggle.IsOn=false;
        };
        refreshDiagnostics();
        window.Activate();
    }
}
