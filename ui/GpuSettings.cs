using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private sealed record AdapterDevice(string Id, string Name, string Pci, string Luid, long VramMiB, int Outputs, bool Primary, string? Display);

    private AdapterDevice[] devices = [];
    private string? missingGpu;
    private string? SelectedGpu => Gpu.SelectedIndex >= 3
        ? (Gpu.SelectedIndex - 3 < devices.Length ? devices[Gpu.SelectedIndex - 3].Id : missingGpu) : null;

    private int FindGpuIndex(string? id)
    {
        if (string.IsNullOrEmpty(id)) return -1;
        var index = Array.FindIndex(devices, d => string.Equals(d.Id, id, StringComparison.OrdinalIgnoreCase));
        if (index >= 0) return index;
        if (!id.Contains('#'))
            index = Array.FindIndex(devices, d => string.Equals(d.Pci, id, StringComparison.OrdinalIgnoreCase));
        else if (id.EndsWith("#1", StringComparison.Ordinal))
            index = Array.FindIndex(devices, d => string.Equals(d.Id, id[..^2], StringComparison.OrdinalIgnoreCase));
        return index;
    }

    private string FormatGpuLabel(AdapterDevice device)
    {
        var sameName = devices.Where(d => string.Equals(d.Name, device.Name, StringComparison.OrdinalIgnoreCase)).ToArray();
        if (sameName.Length <= 1) return device.Name;
        int ordinal = Array.IndexOf(sameName, device) + 1;
        var tags = new List<string> { $"#{ordinal}" };
        if (device.Primary) tags.Add(T("gpuPrimaryDisplay"));
        else if (device.Outputs == 1) tags.Add(T("gpuOneDisplay"));
        else if (device.Outputs > 1) tags.Add(T("gpuMultiDisplay", device.Outputs));
        else tags.Add(T("gpuNoDisplay"));
        if (!string.IsNullOrEmpty(device.Display)) tags.Add(device.Display);
        if (device.VramMiB > 0 && sameName.Select(d => d.VramMiB).Distinct().Count() > 1)
            tags.Add(device.VramMiB >= 1024 ? $"{device.VramMiB / 1024.0:0.#} GB" : $"{device.VramMiB} MiB");
        if (!string.IsNullOrEmpty(device.Pci) && sameName.Select(d => d.Pci).Distinct(StringComparer.OrdinalIgnoreCase).Count() > 1)
            tags.Add(device.Pci);
        bool stillAmbiguous = sameName.Count(d =>
            d.Primary == device.Primary &&
            d.Outputs == device.Outputs &&
            d.Display == device.Display &&
            d.VramMiB == device.VramMiB &&
            string.Equals(d.Pci, device.Pci, StringComparison.OrdinalIgnoreCase)) > 1;
        if (stillAmbiguous && !string.IsNullOrEmpty(device.Luid))
        {
            var shortLuid = device.Luid.TrimStart('0');
            if (shortLuid.Length == 0) shortLuid = "0";
            tags.Add($"LUID {shortLuid}");
        }
        return $"{device.Name} ({string.Join(" · ", tags)})";
    }

    private void ShowGpu(int preference, string? id)
    {
        var index = FindGpuIndex(id);
        missingGpu = index < 0 ? id : null;
        var names = new List<string> { T("auto"), T("high"), T("low") };
        names.AddRange(devices.Select(FormatGpuLabel));
        if (missingGpu != null) names.Add(T("missingGpu", missingGpu));
        Gpu.ItemsSource = names.ToArray();
        Gpu.SelectedIndex = id == null ? Math.Clamp(preference, 0, 2) : index >= 0 ? index + 3 : names.Count - 1;
        MultiGpu.Visibility = devices.Length > 1 ? Visibility.Visible : Visibility.Collapsed;
        GpuFallback.Visibility = devices.Length > 1 || missingGpu != null ? Visibility.Visible : Visibility.Collapsed;
        UpdateTransfer();
    }

    private void UpdateTransfer()
    {
        if (TransferSize == null || TransferMode == null || CaptureApi == null || TransferHint == null) return;
        bool dxgi = CaptureApi.SelectedIndex == 1;
        CaptureGpu.IsEnabled = !dxgi;
        TransferMode.IsEnabled = TransferSize.IsEnabled = dxgi || CaptureGpu.SelectedIndex != 2;
        TransferHint.Text = T(dxgi ? "dxgiRoute" : CaptureGpu.SelectedIndex == 2 ? "wgcRoute" : "autoRoute");
    }
    private void RouteChanged(object sender, SelectionChangedEventArgs e) => UpdateTransfer();
    private async Task RefreshAdapters()
    {
        var response = await Request("adapters");
        if (!response.TryGetProperty("adapters", out var list)) return;
        var id = SelectedGpu;
        devices = list.EnumerateArray().Select(d =>
        {
            string devId = d.GetProperty("id").GetString()!;
            string devName = d.GetProperty("name").GetString()!;
            string pci = d.TryGetProperty("pci", out var p) && p.ValueKind == JsonValueKind.String ? p.GetString()! : devId;
            string luid = d.TryGetProperty("luid", out var l) && l.ValueKind == JsonValueKind.String ? l.GetString()! : "";
            long vram = d.TryGetProperty("vram_mib", out var v) && v.ValueKind == JsonValueKind.Number ? v.GetInt64() : 0;
            int outputs = d.TryGetProperty("outputs", out var o) && o.ValueKind == JsonValueKind.Number ? o.GetInt32() : 0;
            bool primary = d.TryGetProperty("primary", out var pr) && pr.ValueKind == JsonValueKind.True;
            string? display = d.TryGetProperty("display", out var dp) && dp.ValueKind == JsonValueKind.String ? dp.GetString() : null;
            return new AdapterDevice(devId, devName, pci, luid, vram, outputs, primary, display);
        }).ToArray();
        ShowGpu(Gpu.SelectedIndex, id);
    }
    private static string? Selector(Settings cfg) => cfg.GpuId ?? (cfg.Gpu switch { 1 => "high-performance", 2 => "low-power", _ => null });
    private static string RouteInfo(JsonElement data)
    {
        if (!data.TryGetProperty("adapters", out var cards)) return "";
        string Text(string key) => data.GetProperty(key).GetString() ?? "—";
        var raw = data.GetProperty("raw_size");
        var lines = new List<string>{
            T("gpuRoles",Text("game_gpu"),Text("capture_gpu"),Text("gpu"),Text("display_gpu")),
            T("routeStats",Text("transfer_path"),data.GetProperty("hdr").GetBoolean()?"scRGB FP16":"BGRA8",
              raw[0],raw[1],data.GetProperty("width"),data.GetProperty("height"),data.GetProperty("input_gbps").GetDouble())
        };
        foreach (var card in cards.EnumerateArray())
        {
            string Value(string key) => card.GetProperty(key) is { ValueKind: JsonValueKind.Number } n ? n.GetDouble().ToString("0.#") : "—";
            lines.Add(card.GetProperty("name").GetString() + " · " + T("adapterStats", Value("busy"), Value("used"), Value("capacity")));
        }
        if (data.GetProperty("gpu_fallback").GetBoolean()) lines.Add(T("gpuRetried"));
        return string.Join("\n", lines);
    }
}
