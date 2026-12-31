using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using System.Diagnostics;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace FluxScale;

public sealed partial class MainWindow
{
    private static readonly HttpClient Releases = CreateHttpClient(TimeSpan.FromSeconds(45), 2 * 1024 * 1024);
    private static readonly HttpClient ReleaseDownloader = CreateHttpClient(Timeout.InfiniteTimeSpan, null);
    private static HttpClient CreateHttpClient(TimeSpan timeout, long? maxBuffer)
    {
        var client = new HttpClient { Timeout = timeout };
        if (maxBuffer.HasValue) client.MaxResponseContentBufferSize = maxBuffer.Value;
        client.DefaultRequestHeaders.UserAgent.ParseAdd("FluxScale/1.0");
        return client;
    }
    private static string UpdatesFile => Path.Combine(ProfileDir, "updates.json");
    private sealed record ReleasePrefs(bool Enabled = true, string? Ignored = null);
    private ReleasePrefs updatePrefs = new();
    private string? updateTag, updateNotes, downloadName, expectedHash;
    private bool checking, updateDialogOpen, pendingUpdateDialog;
    private readonly TextBlock ReleaseTitle = new() { FontSize = 20 };
    private readonly CheckBox AutoUpdate = new();
    private readonly Button CheckUpdate = new();
    private readonly Button GetUpdate = new() { Visibility = Visibility.Collapsed };
    private readonly Button SkipUpdate = new() { Visibility = Visibility.Collapsed };
    private readonly TextBlock UpdateStatus = new() { TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true };

    partial void TranslateReleases()
    {
        AutoUpdate.Content = T("autoUpdate");
        CheckUpdate.Content = T("checkUpdate");
        ReleaseTitle.Text = T("releaseTitle");
        GetUpdate.Content = T("getUpdate");
        SkipUpdate.Content = T("skipUpdate");
    }

    partial void InitReleases()
    {
        if (Packaged) return;
        CleanupUpdateCache();
        _ = Task.Delay(2500).ContinueWith(_ => CleanupUpdateCache());
        ReleaseHost.Visibility = Visibility.Visible;
        ReleaseHost.Children.Add(ReleaseTitle);
        ReleaseHost.Children.Add(AutoUpdate);
        var actions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        actions.Children.Add(CheckUpdate);
        actions.Children.Add(GetUpdate);
        actions.Children.Add(SkipUpdate);
        ReleaseHost.Children.Add(actions);
        ReleaseHost.Children.Add(UpdateStatus);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(AutoUpdate, nameof(AutoUpdate));
        AutoUpdate.Click += UpdatePreference;
        CheckUpdate.Click += CheckRelease;
        GetUpdate.Click += OpenUpdateDialog_Click;
        SkipUpdate.Click += IgnoreRelease;
        try { if (File.Exists(UpdatesFile)) updatePrefs = JsonSerializer.Deserialize<ReleasePrefs>(File.ReadAllText(UpdatesFile)) ?? new(); }
        catch (Exception ex) { LogEngine(ex.Message); }
        AutoUpdate.IsChecked = updatePrefs.Enabled;
        bool hasLoopbackOverride = LocalUpdateBaseUrl() != null;
        if (hasLoopbackOverride || (updatePrefs.Enabled && !Environment.GetCommandLineArgs().Contains("--test-profiles")))
            _ = FindRelease(true);
    }

    partial void OnWindowRestoredFromTray()
    {
        if (pendingUpdateDialog && !closed && !updateDialogOpen && updateTag != null)
        {
            pendingUpdateDialog = false;
            _ = ShowUpdateDialogAsync();
        }
    }

    private static IEnumerable<string> CandidateUpdateCacheDirs()
    {
        var baseDir = AppContext.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        var parentDir = Path.GetDirectoryName(baseDir);
        if (parentDir != null && File.Exists(Path.Combine(parentDir, "Uninstall.exe")))
            yield return Path.Combine(parentDir, "cache");
        yield return Path.Combine(baseDir, "cache");
        yield return Path.Combine(Path.GetDirectoryName(ProfileDir) ?? ProfileDir, "cache");
    }

    private static string ResolveUpdateCacheDir()
    {
        foreach (var dir in CandidateUpdateCacheDirs().Distinct(StringComparer.OrdinalIgnoreCase))
        {
            try
            {
                Directory.CreateDirectory(dir);
                var probe = Path.Combine(dir, $".probe-{Environment.ProcessId}");
                File.WriteAllBytes(probe, []);
                File.Delete(probe);
                return dir;
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { }
        }
        var fallback = Path.Combine(Path.GetTempPath(), "FluxScale", "cache");
        Directory.CreateDirectory(fallback);
        return fallback;
    }

    private static void CleanupUpdateCache()
    {
        foreach (var dir in CandidateUpdateCacheDirs().Distinct(StringComparer.OrdinalIgnoreCase))
        {
            if (!Directory.Exists(dir)) continue;
            try
            {
                foreach (var file in Directory.GetFiles(dir, "FluxScale-*"))
                {
                    if (file.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) || file.EndsWith(".part", StringComparison.OrdinalIgnoreCase))
                        try { File.Delete(file); } catch { }
                }
                if (Directory.GetFileSystemEntries(dir).Length == 0)
                    Directory.Delete(dir);
            }
            catch { }
        }
    }

    private void SaveUpdatePrefs()
    {
        try
        {
            Directory.CreateDirectory(ProfileDir);
            File.WriteAllText(UpdatesFile, JsonSerializer.Serialize(updatePrefs));
        }
        catch (Exception ex) { UpdateStatus.Text = ex.Message; }
    }

    private void UpdatePreference(object sender, RoutedEventArgs e)
    {
        updatePrefs = updatePrefs with { Enabled = AutoUpdate.IsChecked == true };
        SaveUpdatePrefs();
    }

    private void IgnoreCurrentRelease()
    {
        updatePrefs = updatePrefs with { Ignored = updateTag };
        UpdateStatus.Text = T("ignored", updateTag ?? "");
        GetUpdate.Visibility = SkipUpdate.Visibility = Visibility.Collapsed;
        pendingUpdateDialog = false;
        SaveUpdatePrefs();
    }

    private void IgnoreRelease(object sender, RoutedEventArgs e) => IgnoreCurrentRelease();

    private async void CheckRelease(object sender, RoutedEventArgs e) => await FindRelease(false);

    private async void OpenUpdateDialog_Click(object sender, RoutedEventArgs e) => await ShowUpdateDialogAsync();

    private static string? LocalUpdateBaseUrl()
    {
        var raw = Environment.GetEnvironmentVariable("FLUXSCALE_UPDATE_URL")?.Trim();
        if (string.IsNullOrEmpty(raw)) return null;
        return Uri.TryCreate(raw, UriKind.Absolute, out var uri)
            && uri.Scheme == Uri.UriSchemeHttp
            && (uri.Host == "127.0.0.1" || uri.Host.Equals("localhost", StringComparison.OrdinalIgnoreCase))
            ? raw.TrimEnd('/') : null;
    }

    private static string LatestReleaseUrl() =>
        LocalUpdateBaseUrl() is string local ? $"{local}/latest"
        : "https://api.github.com/repos/kldhsh123/FluxScale/releases/latest";

    private static string Asset(string tag, string name) =>
        LocalUpdateBaseUrl() is string local ? $"{local}/download/{tag}/{name}"
        : $"https://github.com/kldhsh123/FluxScale/releases/download/{tag}/{name}";

    private async Task FindRelease(bool automatic)
    {
        if (checking || Packaged) return;
        checking = true;
        CheckUpdate.IsEnabled = false;
        GetUpdate.Visibility = SkipUpdate.Visibility = Visibility.Collapsed;
        if (!automatic) UpdateStatus.Text = T("checking");
        bool foundUpdate = false;
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, LatestReleaseUrl());
            request.Headers.UserAgent.ParseAdd("FluxScale/1.0");
            using var response = await Releases.SendAsync(request);
            response.EnsureSuccessStatusCode();
            var release = JsonSerializer.Deserialize<JsonElement>(await response.Content.ReadAsStringAsync());
            var tag = release.GetProperty("tag_name").GetString() ?? "";
            if (!Regex.IsMatch(tag, @"^v?[0-9]+[.][0-9]+[.][0-9]+$") || !Version.TryParse(tag.TrimStart('v'), out var next))
                throw new InvalidDataException(T("invalidRelease"));
            if (closed || (automatic && !updatePrefs.Enabled)) return;
            if (next <= typeof(MainWindow).Assembly.GetName().Version)
            {
                if (!automatic) UpdateStatus.Text = T("upToDate");
                return;
            }
            if (automatic && updatePrefs.Ignored == tag) return;

            updateTag = tag;
            var notes = (release.TryGetProperty("body", out var bodyProp) ? bodyProp.GetString() : null) ?? "";
            notes = Regex.Replace(notes, @"<!--\s*fluxscale-download-guide:start\s*-->.*?<!--\s*fluxscale-download-guide:end\s*-->", "", RegexOptions.Singleline);
            updateNotes = notes.Trim();
            UpdateStatus.Text = T("available", tag) + (updateNotes.Length > 0 ? "\n" + updateNotes[..Math.Min(updateNotes.Length, 2400)] : "");
            SkipUpdate.Visibility = Visibility.Visible;

            bool isArm64 = RuntimeInformation.ProcessArchitecture == Architecture.Arm64;
            string archSuffix = isArm64 ? "-arm64" : "";
            downloadName = $"FluxScale-{next}{archSuffix}-Setup.exe";
            expectedHash = null;

            var assets = release.GetProperty("assets").EnumerateArray().ToArray();
            var exe = assets.FirstOrDefault(a => a.GetProperty("name").GetString() == downloadName);
            if (exe.ValueKind != JsonValueKind.Object)
            {
                downloadName = null;
                UpdateStatus.Text += "\n" + T("noInstaller");
            }
            else
            {
                expectedHash = exe.TryGetProperty("digest", out var digest) && digest.GetString() is string hash && hash.StartsWith("sha256:")
                    ? hash[7..] : null;
                if (expectedHash == null)
                {
                    var sums = await Releases.GetStringAsync(Asset(tag, $"FluxScale-{next}{archSuffix}-SHA256SUMS.txt"));
                    expectedHash = sums.Split('\n')
                        .FirstOrDefault(l => l.TrimEnd().EndsWith("  " + downloadName, StringComparison.Ordinal))?
                        .Split(' ')[0];
                }
                if (!Regex.IsMatch(expectedHash ?? "", "^[0-9a-fA-F]{64}$"))
                {
                    expectedHash = null;
                    downloadName = null;
                    UpdateStatus.Text += "\n" + T("noInstaller");
                }
                else
                {
                    GetUpdate.Visibility = Visibility.Visible;
                }
            }
            foundUpdate = true;
        }
        catch (Exception ex) when (ex is HttpRequestException or OperationCanceledException or JsonException or InvalidOperationException or InvalidDataException or KeyNotFoundException or IOException)
        {
            if (!automatic && !closed) UpdateStatus.Text = T("updateFailure", ex.Message);
        }
        finally
        {
            checking = false;
            if (!closed) CheckUpdate.IsEnabled = true;
        }

        if (foundUpdate && !closed)
            PromptUpdateWhenReady();
    }

    private void PromptUpdateWhenReady()
    {
        if (closed || updateDialogOpen || updateTag == null) return;
        if (tray.Window != 0)
        {
            pendingUpdateDialog = true;
            return;
        }
        if (RootLayout.XamlRoot == null)
        {
            void OnLoaded(object sender, RoutedEventArgs e)
            {
                RootLayout.Loaded -= OnLoaded;
                if (!closed) PromptUpdateWhenReady();
            }
            RootLayout.Loaded += OnLoaded;
            return;
        }
        _ = ShowUpdateDialogAsync();
    }

    private async Task ShowUpdateDialogAsync()
    {
        if (closed || updateDialogOpen || editing || updateTag == null || RootLayout.XamlRoot == null) return;
        updateDialogOpen = true;
        try
        {
            bool hasInstaller = downloadName != null && expectedHash != null;
            var notesBlock = new TextBlock
            {
                Text = string.IsNullOrWhiteSpace(updateNotes) ? T("updateNoNotes") : updateNotes,
                TextWrapping = TextWrapping.Wrap,
                IsTextSelectionEnabled = true,
                Padding = new Thickness(0, 0, 12, 0)
            };
            var scroll = new ScrollViewer
            {
                MaxHeight = 280,
                VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                Content = notesBlock
            };
            var progressBar = new ProgressBar
            {
                Minimum = 0,
                Maximum = 100,
                Value = 0,
                Visibility = Visibility.Collapsed
            };
            var progressText = new TextBlock
            {
                TextWrapping = TextWrapping.Wrap,
                Opacity = 0.85,
                Visibility = Visibility.Collapsed
            };
            if (!hasInstaller)
            {
                progressText.Text = T("noInstaller");
                progressText.Visibility = Visibility.Visible;
            }
            var body = new StackPanel { Spacing = 10, MinWidth = 420 };
            body.Children.Add(scroll);
            body.Children.Add(progressBar);
            body.Children.Add(progressText);

            var dialog = new ContentDialog
            {
                XamlRoot = RootLayout.XamlRoot,
                Title = T("updateDialogTitle", updateTag),
                Content = body,
                PrimaryButtonText = hasInstaller ? T("installUpdate") : "",
                IsPrimaryButtonEnabled = hasInstaller,
                SecondaryButtonText = T("skipUpdate"),
                CloseButtonText = T("updateLater"),
                DefaultButton = hasInstaller ? ContentDialogButton.Primary : ContentDialogButton.Close
            };

            string? readyInstaller = null;
            string? readyCacheDir = null;

            dialog.PrimaryButtonClick += async (sender, args) =>
            {
                if (running || busy || countdownCancel != null)
                {
                    args.Cancel = true;
                    progressText.Text = T("stopFirst");
                    progressText.Visibility = Visibility.Visible;
                    return;
                }
                var deferral = args.GetDeferral();
                try
                {
                    sender.IsPrimaryButtonEnabled = false;
                    sender.IsSecondaryButtonEnabled = false;
                    progressBar.Visibility = Visibility.Visible;
                    progressBar.IsIndeterminate = true;
                    progressText.Visibility = Visibility.Visible;
                    progressText.Text = T("downloading");

                    var (installerPath, cacheDir) = await DownloadVerifiedInstallerAsync(percent =>
                    {
                        DispatcherQueue.TryEnqueue(() =>
                        {
                            if (closed) return;
                            if (percent >= 0)
                            {
                                progressBar.IsIndeterminate = false;
                                progressBar.Value = percent;
                                progressText.Text = T("updateProgress", percent);
                            }
                            else
                            {
                                progressBar.IsIndeterminate = true;
                                progressText.Text = T("downloading");
                            }
                        });
                    });

                    progressBar.IsIndeterminate = true;
                    progressText.Text = T("updateLaunching");
                    UpdateStatus.Text = T("updateLaunching");
                    readyInstaller = installerPath;
                    readyCacheDir = cacheDir;
                }
                catch (Exception ex)
                {
                    args.Cancel = true;
                    progressBar.Visibility = Visibility.Collapsed;
                    progressText.Text = T("updateFailure", ex.Message);
                    progressText.Visibility = Visibility.Visible;
                    UpdateStatus.Text = T("updateFailure", ex.Message);
                    sender.IsPrimaryButtonEnabled = downloadName != null && expectedHash != null;
                    sender.IsSecondaryButtonEnabled = true;
                }
                finally
                {
                    deferral.Complete();
                }
            };

            var result = await dialog.ShowAsync();
            if (result == ContentDialogResult.Secondary)
                IgnoreCurrentRelease();
            else if (result == ContentDialogResult.Primary && readyInstaller != null && readyCacheDir != null)
                LaunchCachedInstallerAndExit(readyInstaller, readyCacheDir);
        }
        catch (Exception ex) when (!closed)
        {
            LogEngine(ex.ToString());
        }
        finally
        {
            updateDialogOpen = false;
        }
    }

    private async Task<(string InstallerPath, string CacheDir)> DownloadVerifiedInstallerAsync(Action<int> reportProgress)
    {
        if (downloadName == null || updateTag == null || expectedHash == null)
            throw new InvalidOperationException(T("noInstaller"));

        checking = true;
        CheckUpdate.IsEnabled = GetUpdate.IsEnabled = SkipUpdate.IsEnabled = false;
        string? temp = null;
        try
        {
            var cacheDir = ResolveUpdateCacheDir();
            var finalPath = Path.Combine(cacheDir, downloadName);
            temp = finalPath + "." + Guid.NewGuid().ToString("N") + ".part";
            UpdateStatus.Text = T("downloading");

            using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(10));
            using var response = await ReleaseDownloader.GetAsync(Asset(updateTag, downloadName), HttpCompletionOption.ResponseHeadersRead, timeout.Token);
            response.EnsureSuccessStatusCode();

            long? total = response.Content.Headers.ContentLength;
            await using var input = await response.Content.ReadAsStreamAsync(timeout.Token);
            await using (var output = new FileStream(temp, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None, 81920, true))
            {
                var buffer = new byte[81920];
                long received = 0;
                int lastPercent = -1;
                while (true)
                {
                    int read = await input.ReadAsync(buffer, timeout.Token);
                    if (read == 0) break;
                    await output.WriteAsync(buffer.AsMemory(0, read), timeout.Token);
                    received += read;
                    if (total is > 0)
                    {
                        int pct = (int)Math.Clamp(received * 100 / total.Value, 0, 100);
                        if (pct != lastPercent)
                        {
                            lastPercent = pct;
                            reportProgress(pct);
                        }
                    }
                }
                reportProgress(-1);
                output.Position = 0;
                var actual = Convert.ToHexString(await SHA256.HashDataAsync(output, timeout.Token));
                if (!actual.Equals(expectedHash, StringComparison.OrdinalIgnoreCase))
                    throw new InvalidDataException(T("badHash"));
            }

            File.Move(temp, finalPath, true);
            temp = null;
            return (finalPath, cacheDir);
        }
        finally
        {
            if (temp != null)
                try { File.Delete(temp); } catch (Exception ex) { LogEngine(ex.Message); }
            checking = false;
            if (!closed) CheckUpdate.IsEnabled = GetUpdate.IsEnabled = SkipUpdate.IsEnabled = true;
        }
    }

    private void LaunchCachedInstallerAndExit(string installerPath, string cacheDir)
    {
        Disconnect();
        Process.Start(new ProcessStartInfo(installerPath)
        {
            UseShellExecute = true,
            WorkingDirectory = Path.GetDirectoryName(cacheDir) ?? AppContext.BaseDirectory
        });
        ExitApp();
    }
}
