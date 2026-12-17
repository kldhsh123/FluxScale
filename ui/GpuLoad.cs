using System.Runtime.InteropServices;
namespace FluxScale;

// Windows publishes one utilization counter per process, adapter and engine.
// Report the busiest engine of our render process, never sum parallel queues.
internal sealed class GpuLoad : IDisposable
{
    private nint query,counter;
    private readonly string prefix;
    [DllImport("pdh.dll")] private static extern uint PdhOpenQueryW(nint source,nuint data,out nint query);
    [DllImport("pdh.dll",CharSet=CharSet.Unicode)] private static extern uint PdhAddEnglishCounterW(nint query,string path,nuint data,out nint counter);
    [DllImport("pdh.dll")] private static extern uint PdhCollectQueryData(nint query);
    [DllImport("pdh.dll")] private static extern uint PdhGetFormattedCounterArrayW(nint counter,uint format,ref uint size,out uint count,nint items);
    [DllImport("pdh.dll")] private static extern uint PdhCloseQuery(nint query);
    [StructLayout(LayoutKind.Sequential)]
    private struct Item { public nint Name; public uint Status; public double Value; }
    public GpuLoad(int pid)
    {
        prefix=$"pid_{pid}_";
        if(PdhOpenQueryW(0,0,out query)==0 && PdhAddEnglishCounterW(query,@"\GPU Engine(*)\Utilization Percentage",0,out counter)==0)
            PdhCollectQueryData(query);
    }
    public double? Read()
    {
        if(counter==0 || PdhCollectQueryData(query)!=0)return null;
        uint size=0;
        PdhGetFormattedCounterArrayW(counter,0x200,ref size,out _,0);
        if(size==0||size>16777216)return null;
        var block=Marshal.AllocHGlobal((int)size);
        try{
            if(PdhGetFormattedCounterArrayW(counter,0x200,ref size,out var count,block)!=0)return null;
            double? best=null;
            for(int i=0;i<count;i++){
                var item=Marshal.PtrToStructure<Item>(block+i*Marshal.SizeOf<Item>());
                if(item.Status<=1 && double.IsFinite(item.Value) && Marshal.PtrToStringUni(item.Name)?.StartsWith(prefix,StringComparison.OrdinalIgnoreCase)==true)
                    best=Math.Clamp(Math.Max(best??0,item.Value),0,100);
            }
            return best;
        }finally{Marshal.FreeHGlobal(block);}
    }
    public void Dispose(){if(query!=0)PdhCloseQuery(query);query=counter=0;}
}
