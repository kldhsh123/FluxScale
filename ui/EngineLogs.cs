using System.Diagnostics;
using System.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private static string LogsDir => Path.Combine(
        Environment.GetCommandLineArgs().Contains("--test-profiles") ? ProfileDir : Path.GetDirectoryName(ProfileDir)!, "Logs");
    private static readonly object LogLock = new();
    private static string EngineFile(int n) => Path.Combine(LogsDir, n == 0 ? "engine.log" : $"engine.log.{n}");
    private const int Backups = 3;

    private void LogEngine(string message)
    {
        lock (LogLock)
        {
            try
            {
                Directory.CreateDirectory(LogsDir);
                var file = new FileInfo(EngineFile(0));
                if (message.Length > 32768) message = message[..32768] + "…";
                var line = $"{DateTimeOffset.Now:O} [{Environment.ProcessId}] {message}{Environment.NewLine}";
                if (file.Exists && file.Length + Encoding.UTF8.GetByteCount(line) > 2 * 1024 * 1024)
                {
                    for (int i = Backups; i > 0; i--)
                        if (File.Exists(EngineFile(i-1))) File.Move(EngineFile(i-1), EngineFile(i), true);
                }
                File.AppendAllText(file.FullName, line);
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                DispatcherQueue.TryEnqueue(() => LogNotice.Text = ex.Message);
            }
        }
    }

    private void OpenLogs_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            Directory.CreateDirectory(LogsDir);
            Process.Start(new ProcessStartInfo(LogsDir) { UseShellExecute = true });
        }
        catch (Exception ex) { LogNotice.Text = ex.Message; }
    }

    private async void ClearLogs_Click(object sender, RoutedEventArgs e)
    {
        var dialog = new ContentDialog {
            XamlRoot = RootLayout.XamlRoot, Title = T("clearLogs"), Content = T("confirmLogs"),
            PrimaryButtonText = T("clearLogs"), CloseButtonText = T("cancel"),
            DefaultButton = ContentDialogButton.Close
        };
        try
        {
            if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
            lock (LogLock)
            {
                for (int i = 0; i <= Backups; i++) File.Delete(EngineFile(i));
            }
            LogNotice.Text = T("logsCleared");
        }
        catch (Exception ex) { LogNotice.Text = ex.Message; }
    }
}
