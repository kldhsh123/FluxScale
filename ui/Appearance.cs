using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Windowing;
using System.Text.Json;

namespace FluxScale;

public sealed partial class MainWindow
{
    private static string AppearancePath=>Path.Combine(ProfileDir,"theme.txt");
    private static readonly (string Title, string File)[] Notices =
    [
        ("FluxScale · GPL v3", "LICENSE-FluxScale.txt"),
        ("FluxScale Models (FSFG) · CC BY-NC 4.0", "LICENSE-FluxScale-Models.txt"),
        ("FlyHigh Engine · NOTICE", "NOTICE"),
        ("FlyHigh Engine · Apache 2.0", "LICENSE"),
        ("FlyHighFG · CC BY-NC 4.0", "models/WEIGHTS_LICENSE.md"),
        ("Frayxel · NOTICE", "NOTICE-Frayxel.txt"),
        ("Frayxel · MIT", "LICENSE-Frayxel.txt"),
        ("Practical-RIFE · MIT", "models/rife-v4.22-lite/LICENSE-RIFE.txt"),
        ("AMD FSR 1 / NVIDIA NIS · MIT", "LICENSE-Scaling.txt"),
        ("DirectX Shader Compiler", "LICENSE-dxcompiler.txt"),
        ("DXIL", "LICENSE-dxil.txt")
    ];
    private static bool IsChristmasWeek(DateTime now) =>
        (now.Month == 12 && now.Day >= 24) || (now.Month == 1 && now.Day <= 2);
    private static string BrandLogoUri() =>
        IsChristmasWeek(DateTime.Now) && File.Exists(Path.Combine(AppContext.BaseDirectory, "Assets", "FluxScale-Christmas.png"))
            ? "ms-appx:///Assets/FluxScale-Christmas.png"
            : "ms-appx:///Assets/FluxScale.png";
    private void InitAppearance()
    {
        var version=typeof(MainWindow).Assembly.GetName().Version?.ToString(3);
        VersionLabel.Text="v"+version;
        AboutTitle.Text="FluxScale  "+version;
        BrandIcon.Source=AboutIcon.Source=new BitmapImage(new Uri(BrandLogoUri()));
        if(AppWindowTitleBar.IsCustomizationSupported())
        {
            ExtendsContentIntoTitleBar=true;
            SetTitleBar(FluxTitleBar);
            AppWindow.TitleBar.PreferredHeightOption=TitleBarHeightOption.Tall;
            RootLayout.ActualThemeChanged+=(_,_)=>TintTitleBar();
            RootLayout.Loaded+=(_,_)=>TintTitleBar();
        }
        else FluxTitleBar.Visibility=Visibility.Collapsed;
        LicensePicker.ItemsSource=Notices.Select(n=>n.Title).ToArray();
        LicensePicker.SelectedIndex=0;
        try
        {
            int theme=0;
            if(File.Exists(AppearancePath)) int.TryParse(File.ReadAllText(AppearancePath),out theme);
            else if(File.Exists(Path.Combine(ProfileDir,"default.json")))
                theme=JsonSerializer.Deserialize<Settings>(File.ReadAllText(Path.Combine(ProfileDir,"default.json")))?.Theme??0;
            ThemePicker.SelectedIndex=Math.Clamp(theme,0,2);
        }
        catch(Exception ex){Status.Text=ex.Message;}
    }

    private void TintTitleBar()
    {
        bool dark=RootLayout.ActualTheme==ElementTheme.Dark;
        var bar=AppWindow.TitleBar;
        var ink=dark?Microsoft.UI.Colors.White:Microsoft.UI.Colors.Black;
        bar.ButtonForegroundColor=ink;
        bar.ButtonInactiveForegroundColor=Windows.UI.Color.FromArgb(140,ink.R,ink.G,ink.B);
        bar.ButtonBackgroundColor=bar.ButtonInactiveBackgroundColor=Microsoft.UI.Colors.Transparent;
        bar.ButtonHoverBackgroundColor=Windows.UI.Color.FromArgb(48,30,185,151);
        bar.ButtonPressedBackgroundColor=Windows.UI.Color.FromArgb(85,30,185,151);
        bar.ButtonHoverForegroundColor=bar.ButtonPressedForegroundColor=ink;
    }

    private void SaveAppearance()
    {
        try{
            Directory.CreateDirectory(ProfileDir);
            File.WriteAllText(AppearancePath,ThemePicker.SelectedIndex.ToString());
        }catch(Exception ex){Status.Text=ex.Message;}
    }

    private void SettingsLanguageChanged(object sender,SelectionChangedEventArgs e)
    {
        if(!applying && SettingsLanguage.SelectedIndex>=0)
            LanguagePicker.SelectedIndex=SettingsLanguage.SelectedIndex;
    }

    private void ReadLicense(object sender,SelectionChangedEventArgs e)
    {
        int index=LicensePicker.SelectedIndex;
        if(index<0)return;
        try{LicenseText.Text=File.ReadAllText(Path.Combine(AppContext.BaseDirectory,Notices[index].File));}
        catch(Exception ex){LicenseText.Text=ex.Message;}
    }

    private void LoadPreset(object sender,RoutedEventArgs e)
    {
        var settings = ReadSettings() with
        {
            Cursor=false, Independent=true, FrameEngine=0,
            Full=true, SuperResolutionEnabled=true, Generate=true, Nearest=false, Sharp=false,
            RenderPath=0, LinearTime=0, MotionPasses=0, RepairMode=0, Smart=false, FollowRefresh=false, SceneGuard=true,
            AnchorMode=0,Crosswind=false,Vernier=false,NativeHdr=false,Ladder=false,Warmup=false,SlicePair=false,EvenSource=false,HalfFast=false,AutoSpread=false,Arrival=false,
            Warp=false, MiddleWarp=false, Ratio=0, BlendMode=0, HudPin=true, Trajectory=0
        };
        var preset=(string)((Button)sender).Tag;
        Apply(preset switch {
            "Competitive"=>settings with {FrameEngine=1,FxVersion=3,FxMode=0,FrameModel=1,MotionSize=2,Mode=0,Target=144,Fast=true,Responsive=true,Latency=1,Depth=2,Sync=1,Filter=1,Strength=0},
            "Balanced"=>settings with {FrameModel=1,MotionSize=3,Mode=0,Target=120,Fast=true,Responsive=false,Latency=1,Depth=3,Sync=0,Filter=0,Sharp=true,Strength=85},
            "Casual"=>settings with {FrameModel=1,MotionSize=1,Mode=1,Target=120,Fast=false,Responsive=false,Latency=2,Depth=3,Sync=0,Filter=4,Strength=60},
            "Video"=>settings with {FrameEngine=4,RifeModel=0,FrameModel=1,MotionSize=0,Trajectory=1,HudPin=false,Mode=1,Target=60,Fast=true,Responsive=false,Latency=3,Depth=3,Sync=0,Filter=3,Strength=0},
            _=>throw new ArgumentException(nameof(preset))
        });
        PresetHint.Text=T("presetApplied",T(preset));
    }
}
