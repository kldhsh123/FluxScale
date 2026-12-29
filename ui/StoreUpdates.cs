using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Services.Store;
using Windows.System;

namespace FluxScale;

public sealed partial class MainWindow
{
    private StoreContext? storeContext;
    private bool checking, storeDialogOpen, pendingStoreDialog;
    private string? storeStatusKey;
    private object[] storeStatusArgs = [];

    private readonly TextBlock ReleaseTitle = new() { FontSize = 20 };
    private readonly TextBlock StoreUpdateNote = new() { Opacity = 0.78, TextWrapping = TextWrapping.Wrap };
    private readonly Button CheckUpdate = new();
    private readonly Button OpenStore = new();
    private readonly TextBlock UpdateStatus = new() { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    private void SetStoreStatus(string? key, params object[] args)
    {
        storeStatusKey = key;
        storeStatusArgs = args;
        UpdateStatus.Text = key == null ? "" : T(key, args);
    }

    partial void TranslateReleases()
    {
        ReleaseTitle.Text = T("releaseTitle");
        StoreUpdateNote.Text = T("storeUpdates");
        CheckUpdate.Content = T("checkUpdate");
        OpenStore.Content = T("openStoreUpdates");
        if (storeStatusKey != null) UpdateStatus.Text = T(storeStatusKey, storeStatusArgs);
    }

    partial void InitReleases()
    {
        ReleaseHost.Visibility = Visibility.Visible;
        ReleaseHost.Children.Add(ReleaseTitle);
        ReleaseHost.Children.Add(StoreUpdateNote);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        actions.Children.Add(CheckUpdate);
        actions.Children.Add(OpenStore);
        ReleaseHost.Children.Add(actions);
        ReleaseHost.Children.Add(UpdateStatus);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(CheckUpdate, nameof(CheckUpdate));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(OpenStore, nameof(OpenStore));
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(UpdateStatus, nameof(UpdateStatus));
        CheckUpdate.Click += CheckStoreUpdates;
        OpenStore.Click += OpenStoreUpdates;
        if (Packaged && !Environment.GetCommandLineArgs().Contains("--test-profiles"))
            _ = CheckStoreUpdatesAsync(true);
    }

    partial void OnWindowRestoredFromTray()
    {
        if (pendingStoreDialog && !closed && !storeDialogOpen)
        {
            pendingStoreDialog = false;
            _ = ShowStoreUpdateDialogAsync();
        }
    }

    private StoreContext GetStoreContext()
    {
        if (storeContext != null) return storeContext;
        var context = StoreContext.GetDefault();
        WinRT.Interop.InitializeWithWindow.Initialize(context, WinRT.Interop.WindowNative.GetWindowHandle(this));
        storeContext = context;
        return context;
    }

    private async void CheckStoreUpdates(object sender, RoutedEventArgs e) => await CheckStoreUpdatesAsync(false);

    private async Task CheckStoreUpdatesAsync(bool automatic)
    {
        if (checking || closed) return;
        if (!Packaged)
        {
            if (!automatic) SetStoreStatus("storePackageRequired");
            return;
        }
        checking = true;
        CheckUpdate.IsEnabled = false;
        if (!automatic) SetStoreStatus("checking");
        bool hasUpdates = false;
        try
        {
            var updates = await GetStoreContext().GetAppAndOptionalStorePackageUpdatesAsync();
            if (closed) return;
            if (updates.Count == 0)
            {
                if (!automatic) SetStoreStatus("upToDate");
                return;
            }
            SetStoreStatus("storeUpdateAvailable");
            hasUpdates = true;
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
            if (!automatic) SetStoreStatus("updateFailure", ex.Message);
        }
        finally
        {
            checking = false;
            if (!closed) CheckUpdate.IsEnabled = true;
        }

        if (hasUpdates && !closed)
            PromptStoreUpdateWhenReady();
    }

    private void PromptStoreUpdateWhenReady()
    {
        if (closed || storeDialogOpen) return;
        if (tray.Window != 0)
        {
            pendingStoreDialog = true;
            return;
        }
        if (RootLayout.XamlRoot == null)
        {
            void OnLoaded(object sender, RoutedEventArgs e)
            {
                RootLayout.Loaded -= OnLoaded;
                if (!closed) PromptStoreUpdateWhenReady();
            }
            RootLayout.Loaded += OnLoaded;
            return;
        }
        _ = ShowStoreUpdateDialogAsync();
    }

    private async Task ShowStoreUpdateDialogAsync()
    {
        if (closed || storeDialogOpen || editing || RootLayout.XamlRoot == null) return;
        storeDialogOpen = true;
        try
        {
            var dialog = new ContentDialog
            {
                XamlRoot = RootLayout.XamlRoot,
                Title = T("storeUpdateDialogTitle"),
                Content = new TextBlock { Text = T("storeUpdateDialogBody"), TextWrapping = TextWrapping.Wrap },
                PrimaryButtonText = T("openStoreUpdates"),
                CloseButtonText = T("updateLater"),
                DefaultButton = ContentDialogButton.Primary
            };
            if (await dialog.ShowAsync() == ContentDialogResult.Primary)
                await LaunchStoreUpdatesAsync();
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
        }
        finally
        {
            storeDialogOpen = false;
        }
    }

    private async Task LaunchStoreUpdatesAsync()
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

    private async void OpenStoreUpdates(object sender, RoutedEventArgs e) => await LaunchStoreUpdatesAsync();
}
