using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Storage.Pickers;
using Windows.UI;
namespace FluxScale;

public sealed partial class MainWindow
{
    private int[][] hudRegions=[];
    private void UpdateRegionTitle()=>EditHud.Content=T("regions",hudRegions.Length);
    private async void EditRegions(object sender,RoutedEventArgs e)
    {
        if(editing || running || busy)return;
        editing=true;
        try{
            var areas=hudRegions.ToList();
            var canvas=new Canvas{Width=480,Height=270,Background=new SolidColorBrush(Color.FromArgb(255,28,38,55))};
            var panel=new StackPanel{Spacing=10};
            panel.Children.Add(new TextBlock{Text=T("regionHint"),TextWrapping=TextWrapping.Wrap,MaxWidth=480});
            panel.Children.Add(canvas);
            var tools=new StackPanel{Spacing=6,Orientation=Orientation.Horizontal};
            var image=new Button{Content=T("referenceImage")};
            var undo=new Button{Content=T("undo")};
            var clear=new Button{Content=T("clearAreas")};
            tools.Children.Add(image);tools.Children.Add(undo);tools.Children.Add(clear);panel.Children.Add(tools);
            var info=new TextBlock{TextWrapping=TextWrapping.Wrap,MaxWidth=480};
            panel.Children.Add(info);
            void Draw(int[]? preview=null)
            {
                canvas.Children.Clear();
                foreach(var r in preview==null?areas:areas.Append(preview)){
                    var shape=new Rectangle{Width=(r[2]-r[0])*0.048,Height=(r[3]-r[1])*0.027,
                        IsHitTestVisible=false,StrokeThickness=1.5,Stroke=new SolidColorBrush(Color.FromArgb(255,68,231,212)),
                        Fill=new SolidColorBrush(Color.FromArgb(70,68,231,212))};
                    Canvas.SetLeft(shape,r[0]*0.048);Canvas.SetTop(shape,r[1]*0.027);
                    canvas.Children.Add(shape);
                }
                info.Text=T("regions",areas.Count);
            }
            int[]? start=null;
            int[] Point(Microsoft.UI.Xaml.Input.PointerRoutedEventArgs a){
                var p=a.GetCurrentPoint(canvas).Position;
                return [Math.Clamp((int)Math.Round(p.X/0.048),0,10000),Math.Clamp((int)Math.Round(p.Y/0.027),0,10000)];
            }
            int[] Bounds(int[] p)=>[Math.Min(start![0],p[0]),Math.Min(start[1],p[1]),Math.Max(start[0],p[0]),Math.Max(start[1],p[1])];
            canvas.PointerPressed+=(_,a)=>{if(areas.Count<16 && canvas.CapturePointer(a.Pointer)){start=Point(a);a.Handled=true;}};
            canvas.PointerMoved+=(_,a)=>{if(start!=null)Draw(Bounds(Point(a)));};
            canvas.PointerReleased+=(_,a)=>{
                if(start==null)return;
                var r=Bounds(Point(a));start=null;
                if(r[2]-r[0]>20 && r[3]-r[1]>20)areas.Add(r);
                canvas.ReleasePointerCapture(a.Pointer);Draw();
            };
            canvas.PointerCaptureLost+=(_,_)=>{start=null;Draw();};
            clear.Click+=(_,_)=>{areas.Clear();Draw();};
            undo.Click+=(_,_)=>{if(areas.Count>0)areas.RemoveAt(areas.Count-1);Draw();};
            image.Click+=async (_,_)=>{
                try{
                    var picker=new FileOpenPicker();
                    foreach(var ext in new[]{".png",".jpg",".jpeg",".bmp"})picker.FileTypeFilter.Add(ext);
                    WinRT.Interop.InitializeWithWindow.Initialize(picker,WinRT.Interop.WindowNative.GetWindowHandle(this));
                    if(await picker.PickSingleFileAsync() is not {} file)return;
                    using var stream=await file.OpenReadAsync();
                    var bitmap=new BitmapImage{DecodePixelWidth=960};
                    await bitmap.SetSourceAsync(stream);
                    canvas.Background=new ImageBrush{ImageSource=bitmap,Stretch=Stretch.Fill};
                }catch(Exception ex){info.Text=ex.Message;}
            };
            Draw();
            var dialog=new ContentDialog{XamlRoot=RootLayout.XamlRoot,Title=T("hudEditor"),Content=panel,
                PrimaryButtonText=T("applyRegions"),CloseButtonText=T("cancel")};
            if(await dialog.ShowAsync()==ContentDialogResult.Primary){
                hudRegions=areas.ToArray();UpdateRegionTitle();
            }
        }finally{editing=false;}
    }
}
