using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace FluxScale;

public sealed partial class MainWindow
{
    private (string Id,string Name)[] devices = [];
    private string? missingGpu;
    private string? SelectedGpu => Gpu.SelectedIndex >= 3
        ? (Gpu.SelectedIndex-3 < devices.Length ? devices[Gpu.SelectedIndex-3].Id : missingGpu) : null;

    private void ShowGpu(int preference,string? id)
    {
        var index = Array.FindIndex(devices,d=>d.Id==id);
        missingGpu = index<0 ? id : null;
        var names = new List<string>{T("auto"),T("high"),T("low")};
        names.AddRange(devices.Select(d=>d.Name));
        if(missingGpu!=null) names.Add(T("missingGpu",missingGpu));
        Gpu.ItemsSource=names.ToArray();
        Gpu.SelectedIndex=id==null ? Math.Clamp(preference,0,2) : index>=0 ? index+3 : names.Count-1;
        MultiGpu.Visibility=devices.Length>1 ? Visibility.Visible : Visibility.Collapsed;
        GpuFallback.Visibility=devices.Length>1||missingGpu!=null ? Visibility.Visible : Visibility.Collapsed;
        UpdateTransfer();
    }

    private void UpdateTransfer()
    {
        if (TransferSize==null || TransferMode==null || CaptureApi==null || TransferHint==null) return;
        bool dxgi=CaptureApi.SelectedIndex==1;
        CaptureGpu.IsEnabled=!dxgi;
        TransferMode.IsEnabled=TransferSize.IsEnabled=dxgi||CaptureGpu.SelectedIndex!=2;
        TransferHint.Text=T(dxgi?"dxgiRoute":CaptureGpu.SelectedIndex==2?"wgcRoute":"autoRoute");
    }
    private void RouteChanged(object sender,SelectionChangedEventArgs e)=>UpdateTransfer();
    private async Task RefreshAdapters()
    {
        var response=await Request("adapters");
        if(!response.TryGetProperty("adapters",out var list))return;
        var id=SelectedGpu;
        devices=list.EnumerateArray().Select(d=>(d.GetProperty("id").GetString()!,d.GetProperty("name").GetString()!)).ToArray();
        ShowGpu(Gpu.SelectedIndex,id);
    }
    private static string? Selector(Settings cfg)=>cfg.GpuId??(cfg.Gpu switch {1=>"high-performance",2=>"low-power",_=>null});
    private static string RouteInfo(JsonElement data)
    {
        if(!data.TryGetProperty("adapters",out var cards))return "";
        string Text(string key)=>data.GetProperty(key).GetString()??"—";
        var raw=data.GetProperty("raw_size");
        var lines=new List<string>{
            T("gpuRoles",Text("game_gpu"),Text("capture_gpu"),Text("gpu"),Text("display_gpu")),
            T("routeStats",Text("transfer_path"),data.GetProperty("hdr").GetBoolean()?"scRGB FP16":"BGRA8",
              raw[0],raw[1],data.GetProperty("width"),data.GetProperty("height"),data.GetProperty("input_gbps").GetDouble())
        };
        foreach(var card in cards.EnumerateArray()){
            string Value(string key)=>card.GetProperty(key) is {ValueKind:JsonValueKind.Number} n?n.GetDouble().ToString("0.#"):"—";
            lines.Add(card.GetProperty("name").GetString()+" · "+T("adapterStats",Value("busy"),Value("used"),Value("capacity")));
        }
        if(data.GetProperty("gpu_fallback").GetBoolean())lines.Add(T("gpuRetried"));
        return string.Join("\n",lines);
    }
}
