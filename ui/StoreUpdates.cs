using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Services.Store;
using Windows.System;

namespace FluxScale;

public sealed partial class MainWindow
{
    private StoreContext? storeContext;
    private IReadOnlyList<StorePackageUpdate>? pendingUpdates;
    private bool checking;
    private bool storeUpdateNotice;
    private string? storeStatusKey;
    private object[] storeStatusArgs = [];

    private readonly TextBlock ReleaseTitle = new() { FontSize = 20 };
    private readonly TextBlock StoreUpdateNote = new() { Opacity = 0.78, TextWrapping = TextWrapping.Wrap };
    private readonly Button CheckUpdate = new();
    private readonly Button InstallUpdate = new() { Visibility = Visibility.Collapsed };
    private readonly Button OpenStore = new();
    private readonly TextBlock UpdateStatus = new() { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    private void SetStoreStatus(string? key, params object[] args)
    {
        storeStatusKey = key;
        storeStatusArgs = args;
        UpdateStatus.Text = key == null ? "" : T(key, args);
    }

    private void SetStoreNotice(bool active)
    {
        if (active)
        {
            storeUpdateNotice = true;
            LogNotice.Text = T("storeUpdateAvailable");
        }
        else if (storeUpdateNotice)
        {
            storeUpdateNotice = false;
            LogNotice.Text = "";
        }
    }

    partial void TranslateReleases()
    {
        ReleaseTitle.Text = T("releaseTitle");
        StoreUpdateNote.Text = T("storeUpdates");
        CheckUpdate.Content = T("checkUpdate");
        InstallUpdate.Content = T("installUpdate");
        OpenStore.Content = T("openStoreUpdates");
        if (storeStatusKey != null) UpdateStatus.Text = T(storeStatusKey, storeStatusArgs);
        if (storeUpdateNotice) LogNotice.Text = T("storeUpdateAvailable");
    }

    partial void InitReleases()
    {
        ReleaseHost.Visibility = Visibility.Visible;
        ReleaseHost.Children.Add(ReleaseTitle);
        ReleaseHost.Children.Add(StoreUpdateNote);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        actions.Children.Add(CheckUpdate);
        actions.Children.Add(InstallUpdate);
        actions.Children.Add(OpenStore);
        ReleaseHost.Children.Add(actions);
        ReleaseHost.Children.Add(UpdateStatus);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(CheckUpdate, nameof(CheckUpdate));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(InstallUpdate, nameof(InstallUpdate));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(OpenStore, nameof(OpenStore));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(UpdateStatus, nameof(UpdateStatus));
        CheckUpdate.Click += CheckStoreUpdates;
        InstallUpdate.Click += InstallStoreUpdates;
        OpenStore.Click += OpenStoreUpdates;
    }

    private StoreContext GetStoreContext()
    {
        if (storeContext != null) return storeContext;
        var context = StoreContext.GetDefault();
        WinRT.Interop.InitializeWithWindow.Initialize(context, WinRT.Interop.WindowNative.GetWindowHandle(this));
        storeContext = context;
        return context;
    }

    private async void CheckStoreUpdates(object sender, RoutedEventArgs e)
    {
        if (checking || closed) return;
        if (!Packaged)
        {
            SetStoreStatus("storePackageRequired");
            return;
        }
        checking = true;
        CheckUpdate.IsEnabled = InstallUpdate.IsEnabled = false;
        InstallUpdate.Visibility = Visibility.Collapsed;
        pendingUpdates = null;
        SetStoreNotice(false);
        SetStoreStatus("checking");
        try
        {
            var updates = await GetStoreContext().GetAppAndOptionalStorePackageUpdatesAsync();
            if (closed) return;
            if (updates.Count == 0)
            {
                SetStoreStatus("upToDate");
                return;
            }
            pendingUpdates = updates;
            SetStoreStatus("storeUpdateAvailable");
            InstallUpdate.Visibility = Visibility.Visible;
            SetStoreNotice(true);
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
            SetStoreStatus("updateFailure", ex.Message);
        }
        finally
        {
            checking = false;
            if (!closed) CheckUpdate.IsEnabled = InstallUpdate.IsEnabled = true;
        }
    }

    private async void InstallStoreUpdates(object sender, RoutedEventArgs e)
    {
        if (checking || !Packaged || closed || pendingUpdates is not { Count: > 0 } updates) return;
        if (editing || busy || running || countdownCancel != null)
        {
            SetStoreStatus("stopFirst");
            return;
        }
        checking = true;
        CheckUpdate.IsEnabled = InstallUpdate.IsEnabled = false;
        SetStoreStatus("storeUpdating");
        try
        {
            var operation = GetStoreContext().RequestDownloadAndInstallStorePackageUpdatesAsync(updates);
            operation.Progress = (_, progress) => DispatcherQueue.TryEnqueue(() =>
            {
                if (closed || !checking) return;
                if (progress.PackageUpdateState == StorePackageUpdateState.Deploying)
                {
                    SetStoreStatus("storeUpdateDeploying");
                    return;
                }
                if (progress.PackageUpdateState == StorePackageUpdateState.Downloading)
                {
                    var percent = (int)Math.Clamp(Math.Round(progress.TotalDownloadProgress * 100), 0, 100);
                    if (percent > 0) SetStoreStatus("storeUpdateProgress", percent);
                }
            });
            var result = await operation;
            if (closed) return;
            switch (result.OverallState)
            {
                case StorePackageUpdateState.Completed:
                    pendingUpdates = null;
                    InstallUpdate.Visibility = Visibility.Collapsed;
                    SetStoreNotice(false);
                    SetStoreStatus("storeUpdateComplete");
                    break;
                case StorePackageUpdateState.Canceled:
                    SetStoreStatus("storeUpdateCanceled");
                    break;
                case StorePackageUpdateState.ErrorLowBattery:
                    SetStoreStatus("storeUpdateLowBattery");
                    break;
                case StorePackageUpdateState.ErrorWiFiRecommended:
                case StorePackageUpdateState.ErrorWiFiRequired:
                    SetStoreStatus("storeUpdateWifi");
                    break;
                default:
                    SetStoreStatus("storeUpdateRetry");
                    break;
            }
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
            SetStoreStatus("updateFailure", ex.Message);
        }
        finally
        {
            checking = false;
            if (!closed) CheckUpdate.IsEnabled = InstallUpdate.IsEnabled = true;
        }
    }

    private async void OpenStoreUpdates(object sender, RoutedEventArgs e)
    {
        try
        {
            if (!await Launcher.LaunchUriAsync(new Uri("ms-windows-store://downloadsandupdates")) && !closed)
                SetStoreStatus("updateFailure", "Microsoft Store");
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
            SetStoreStatus("updateFailure", ex.Message);
        }
    }
}
