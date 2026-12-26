using System.Runtime.InteropServices;

using static FluxScale.MainWindow;
namespace FluxScale;

internal sealed class Hotkeys : IDisposable
{
    private delegate nint Subclass(nint hwnd, uint msg, nuint w, nint l, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool SetWindowSubclass(nint h, Subclass callback, nuint id, nuint data);
    [DllImport("comctl32.dll")] private static extern bool RemoveWindowSubclass(nint h, Subclass callback, nuint id);
    [DllImport("comctl32.dll")] private static extern nint DefSubclassProc(nint h, uint m, nuint w, nint l);
    [DllImport("user32.dll")] private static extern bool RegisterHotKey(nint h, int id, uint mods, uint key);
    [DllImport("user32.dll")] private static extern bool UnregisterHotKey(nint h, int id);

    private readonly nint hwnd;
    private readonly Subclass callback;
    private readonly HashSet<int> registered = new();
    private const int Toggle = 0x4651, Pause = 0x4652, Monitor = 0x4653, AutoGrab = 0x4654;

    internal const uint TrayMessage=0x8000+109;
    [DllImport("user32.dll",CharSet=CharSet.Unicode)]
    private static extern uint RegisterWindowMessageW(string message);
    public Hotkeys(nint hwnd, Action<string> post)
    {
        this.hwnd = hwnd;
        var restart=RegisterWindowMessageW("TaskbarCreated");
        callback = (h, msg, w, l, _, _) =>
        {
            if((msg==TrayMessage && (int)l==0x202) || (restart!=0 && msg==restart)){
                post("restore");return 0;
            }
            if(msg==TrayMessage && (int)l==0x205){
                post("tray_menu");return 0;
            }
            if (msg != 0x312 || !registered.Contains((int)w)) return DefSubclassProc(h,msg,w,l);
            post((int)w switch { Pause => "toggle_pause", Monitor => "toggle_osd", AutoGrab => "auto_grab", _ => "toggle" });
            return 0;
        };
        if (!SetWindowSubclass(hwnd, callback, 1, 0)) throw new InvalidOperationException(T("initKeys"));
    }

    private static (uint mods,uint key) Parse(string text)
    {
        var parts = text.ToUpperInvariant().Split('+',StringSplitOptions.TrimEntries);
        uint mods = 0;
        foreach(var token in parts.SkipLast(1))
        {
            uint flag = token switch { "CTRL" => 2, "ALT" => 1, "SHIFT" => 4, _ => 0 };
            if (flag == 0 || (flag & mods) != 0) return default;
            mods |= flag;
        }
        string key = parts[^1];
        if (key.StartsWith('F') && int.TryParse(key[1..],out int f) && f is >= 1 and <= 24 and not 12)
            return (mods,(uint)(111+f));
        if (mods != 0 && key.Length==1 && char.IsAsciiLetterOrDigit(key[0])) return (mods,key[0]);
        return default;
    }

    public string Bind(bool toggle,string first,bool pause,string second,bool monitor,string third,bool autoGrab,string fourth)
    {
        Clear();
        var warnings = new List<string>();
        void Add(int id, string text)
        {
            var (mods,key)=Parse(text);
            if (key==0) warnings.Add(T("invalid", text));
            else if (!RegisterHotKey(hwnd,id,mods|0x4000,key)) warnings.Add(T("taken", text));
            else registered.Add(id);
        }
        if (toggle) Add(Toggle,first);
        if (pause) Add(Pause,second);
        if (monitor) Add(Monitor,third);
        if (autoGrab) Add(AutoGrab,fourth);
        if (warnings.Count>0) { Clear(); return string.Join(" · ",warnings)+" · "+T("disabled"); }
        return registered.Count==0 ? T("disabled") : T("registered", registered.Count);
    }

    private void Clear()
    {
        foreach (var id in registered) UnregisterHotKey(hwnd,id);
        registered.Clear();
    }

    public void Dispose()
    {
        Clear();
        RemoveWindowSubclass(hwnd,callback,1);
    }
}
