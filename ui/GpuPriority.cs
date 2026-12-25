using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;
using Microsoft.Win32.SafeHandles;

namespace FluxScale;

public static class Program
{
    [DllImport("user32.dll")]
    private static extern bool SetProcessDpiAwarenessContext(nint value);

    [STAThread]
    private static int Main(string[] args)
    {
        if (args.Length > 0 && args[0] == GpuScheduling.Switch)
            return GpuScheduling.BoostRenderer(args);
        try { SetProcessDpiAwarenessContext(new nint(-4)); } catch { }
        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(_ =>
        {
            var context = new Microsoft.UI.Dispatching.DispatcherQueueSynchronizationContext(
                Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread());
            SynchronizationContext.SetSynchronizationContext(context);
            new App();
        });
        return 0;
    }
}

internal static class GpuScheduling
{
    public const int Idle = 0;
    public const int Normal = 2;
    public const int High = 4;
    public const int Realtime = 5;
    public const string Switch = "--boost-renderer";
    private const int StatusPrivilegeNotHeld = unchecked((int)0xC0000061);
    private const int StatusAccessDenied = unchecked((int)0xC0000022);
    public static string EnginePath => Path.Combine(AppContext.BaseDirectory, "fluxscale-engine.exe");
    public static string AppExePath => Environment.ProcessPath ?? Path.Combine(AppContext.BaseDirectory, "FluxScale.exe");

    [DllImport("gdi32.dll")]
    private static extern int D3DKMTGetProcessSchedulingPriorityClass(SafeProcessHandle process, out int priority);
    [DllImport("gdi32.dll")]
    private static extern int D3DKMTSetProcessSchedulingPriorityClass(SafeProcessHandle process, int priority);

    public static bool NeedsElevation(ExternalException ex) =>
        ex.ErrorCode is StatusPrivilegeNotHeld or StatusAccessDenied;

    public static int Read(Process process)
    {
        int status = D3DKMTGetProcessSchedulingPriorityClass(process.SafeHandle, out int priority);
        if (status < 0) throw new ExternalException($"GPU NTSTATUS 0x{status:X8}", status);
        return priority;
    }

    public static void Apply(Process process, int priority)
    {
        int status = D3DKMTSetProcessSchedulingPriorityClass(process.SafeHandle, priority);
        if (status < 0) throw new ExternalException($"GPU NTSTATUS 0x{status:X8}", status);
        if (Read(process) != priority) throw new InvalidOperationException("GPU priority readback mismatch");
    }

    // The elevated instance exits before WinUI initializes and never launches a renderer.
    public static int BoostRenderer(string[] args)
    {
        try
        {
            if (args.Length is not (3 or 4) || args[0] != Switch ||
                !int.TryParse(args[1], out var pid) ||
                !long.TryParse(args[2], out var created)) return 1;
            int priority = Realtime;
            if (args.Length == 4 && (!int.TryParse(args[3], out priority) || priority is < Idle or > Realtime))
                return 1;
            using var process = Process.GetProcessById(pid);
            _ = process.SafeHandle;
            var modulePath = process.MainModule?.FileName;
            if (process.StartTime.ToFileTimeUtc() != created ||
                modulePath == null ||
                !string.Equals(Path.GetFullPath(modulePath), Path.GetFullPath(EnginePath), StringComparison.OrdinalIgnoreCase))
                return 2;
            Apply(process, priority);
            return 0;
        }
        catch (Exception ex) { return ex.HResult == 0 ? 3 : ex.HResult; }
    }
}

public sealed partial class MainWindow
{
    private int? originalGpuPriority;
    private int appliedGpuPriority = GpuScheduling.Realtime;
    private bool changingGpuPriority;
    private bool syncingGpuSwitch;

    private int SelectedGpuPriority() => GpuPriorityLevel.SelectedIndex == 1 ? GpuScheduling.Realtime : GpuScheduling.High;

    private string GpuPriorityName(int level) => level switch
    {
        0 => T("gpuPriorityIdle"),
        1 => T("gpuPriorityBelowNormal"),
        2 => T("gpuPriorityNormal"),
        3 => T("gpuPriorityAboveNormal"),
        4 => T("gpuPriorityHigh"),
        5 => T("gpuPriorityRealtime"),
        _ => level.ToString()
    };

    private void SyncGpuSwitch()
    {
        syncingGpuSwitch = true;
        try
        {
            GpuPriority.IsOn = originalGpuPriority.HasValue;
            if (originalGpuPriority.HasValue)
                GpuPriorityLevel.SelectedIndex = appliedGpuPriority == GpuScheduling.Realtime ? 1 : 0;
        }
        finally { syncingGpuSwitch = false; }
    }

    private string? GpuPrioritySummary()
    {
        var process = engine;
        if (process == null || process.HasExited) return null;
        try
        {
            return T("gpuPriorityBadge", GpuPriorityName(GpuScheduling.Read(process)));
        }
        catch { return null; }
    }

    private async Task<bool> SetGpuPriorityAsync(Process process, int target)
    {
        try
        {
            GpuScheduling.Apply(process, target);
            return true;
        }
        catch (ExternalException ex) when (GpuScheduling.NeedsElevation(ex)) { }

        var info = new ProcessStartInfo(GpuScheduling.AppExePath)
        {
            UseShellExecute = true,
            Verb = "runas",
            WorkingDirectory = AppContext.BaseDirectory,
            Arguments = $"{GpuScheduling.Switch} {process.Id} {process.StartTime.ToFileTimeUtc()} {target}"
        };
        using var helper = Process.Start(info) ?? throw new IOException(T("launch"));
        await helper.WaitForExitAsync();
        if (closed || engine != process) return false;
        if (helper.ExitCode != 0 || GpuScheduling.Read(process) != target)
            throw new InvalidOperationException($"0x{helper.ExitCode:X8}");
        return true;
    }

    private async void GpuPriority_Toggled(object sender, RoutedEventArgs e)
    {
        if (syncingGpuSwitch) return;
        var process = engine;
        bool enable = GpuPriority.IsOn;
        SyncGpuSwitch();
        if (changingGpuPriority || process == null || process.HasExited) return;
        changingGpuPriority = true;
        GpuPriority.IsEnabled = GpuPriorityLevel.IsEnabled = false;
        try
        {
            if (enable)
            {
                int target = SelectedGpuPriority();
                int previous = GpuScheduling.Read(process);
                if (previous >= target)
                {
                    Status.Text = T("gpuAlreadyHigh", GpuPriorityName(target));
                    return;
                }
                if (!await SetGpuPriorityAsync(process, target)) return;
                originalGpuPriority = previous;
                appliedGpuPriority = target;
                if (!running) Status.Text = T("gpuPriorityEnabled", GpuPriorityName(target));
            }
            else if (originalGpuPriority is int restore)
            {
                if (!await SetGpuPriorityAsync(process, restore)) return;
                originalGpuPriority = null;
                if (!running) Status.Text = T("gpuPriorityRestored");
            }
            LogEngine($"GPU scheduling class: {GpuScheduling.Read(process)}");
            refreshDiagnostics?.Invoke();
        }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 1223)
        {
            Status.Text = T("gpuPriorityCancelled");
        }
        catch (Exception ex)
        {
            LogEngine(ex.ToString());
            if (!closed) Status.Text = T("gpuPriorityFailed", ex.Message);
        }
        finally
        {
            changingGpuPriority = false;
            if (!closed)
            {
                SyncGpuSwitch();
                UpdateButtons();
            }
        }
    }

    private void PersistGpuPriorityLevel()
    {
        if (closed || keys == null || Profiles.SelectedIndex < 0) return;
        try
        {
            Directory.CreateDirectory(ProfileDir);
            var path = ProfileFile;
            Settings baseCfg = File.Exists(path)
                ? (Profiles.SelectedIndex > 0 ? ReadProfile((string)Profiles.SelectedItem) : LoadSafe(path))
                : ReadSettings();
            if (Profiles.SelectedIndex <= 0)
                baseCfg = baseCfg with { ProcessName = "", Executable = null, WindowKey = null, AutoStart = false };
            int level = GpuPriorityLevel.SelectedIndex == 1 ? 1 : 0;
            WriteProfile(path, baseCfg with { GpuPriorityLevel = level });
        }
        catch (Exception ex) { Status.Text = ex.Message; }
    }

    private async void GpuPriorityLevel_Changed(object sender, Microsoft.UI.Xaml.Controls.SelectionChangedEventArgs e)
    {
        if (applying || syncingGpuSwitch || closed || keys == null || Profiles.SelectedIndex < 0) return;
        if (!originalGpuPriority.HasValue)
        {
            PersistGpuPriorityLevel();
            return;
        }
        var process = engine;
        int target = SelectedGpuPriority();
        if (changingGpuPriority || process == null || process.HasExited || target == appliedGpuPriority) return;
        changingGpuPriority = true;
        GpuPriority.IsEnabled = GpuPriorityLevel.IsEnabled = false;
        try
        {
            if (!await SetGpuPriorityAsync(process, target)) return;
            appliedGpuPriority = target;
            PersistGpuPriorityLevel();
            if (!running) Status.Text = T("gpuPriorityEnabled", GpuPriorityName(target));
            LogEngine($"GPU scheduling class: {GpuScheduling.Read(process)}");
            refreshDiagnostics?.Invoke();
        }
        catch (Win32Exception ex) when (ex.NativeErrorCode == 1223)
        {
            Status.Text = T("gpuPriorityCancelled");
        }
        catch (Exception ex)
        {
            LogEngine(ex.ToString());
            if (!closed) Status.Text = T("gpuPriorityFailed", ex.Message);
        }
        finally
        {
            changingGpuPriority = false;
            if (!closed)
            {
                SyncGpuSwitch();
                UpdateButtons();
            }
        }
    }
}
