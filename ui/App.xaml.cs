using Microsoft.UI.Xaml;

namespace FluxScale;

public partial class App : Application
{
    private Window? _window;

    public App() => InitializeComponent();

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        MainWindow window;
        try { window = new MainWindow(); _window = window; }
        catch (Exception ex)
        {
            if (Environment.GetCommandLineArgs().Contains("--test-profiles"))
                File.WriteAllText(Path.Combine(AppContext.BaseDirectory,"startup-error.txt"),ex.ToString());
            throw;
        }
        bool startupTask = false;
        try
        {
            startupTask = args.UWPLaunchActivatedEventArgs?.Kind == Windows.ApplicationModel.Activation.ActivationKind.StartupTask
                || Windows.ApplicationModel.AppInstance.GetActivatedEventArgs()?.Kind == Windows.ApplicationModel.Activation.ActivationKind.StartupTask;
        }
        catch { }
        if (window.ShouldLaunchInTray(startupTask))
            window.StartInTray();
        else
            window.Activate();
    }
}
