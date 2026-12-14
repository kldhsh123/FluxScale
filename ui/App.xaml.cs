using Microsoft.UI.Xaml;

namespace FluxScale;

public partial class App : Application
{
    private Window? _window;

    public App() => InitializeComponent();

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try { _window = new MainWindow(); }
        catch (Exception ex)
        {
            if (Environment.GetCommandLineArgs().Contains("--test-profiles"))
                File.WriteAllText(Path.Combine(AppContext.BaseDirectory,"startup-error.txt"),ex.ToString());
            throw;
        }
        _window.Activate();
    }
}
