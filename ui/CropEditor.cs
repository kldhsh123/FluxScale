using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.Storage.Streams;
using Windows.UI;

namespace FluxScale;

public sealed partial class MainWindow
{
    private int[]? cropRect;
    private Window? cropWindow;
    private Action? refreshCropTheme;

    private enum CropDragMode
    {
        None,
        Move,
        Create,
        Left,
        Right,
        Top,
        Bottom,
        TopLeft,
        TopRight,
        BottomLeft,
        BottomRight
    }

    private static int[]? NormalizeCrop(int[]? rect) =>
        rect is { Length: 4 }
        && rect[0] >= 0 && rect[1] >= 0 && rect[2] <= 10000 && rect[3] <= 10000
        && rect[0] < rect[2] && rect[1] < rect[3]
        && (rect[0] != 0 || rect[1] != 0 || rect[2] != 10000 || rect[3] != 10000)
            ? [rect[0], rect[1], rect[2], rect[3]]
            : null;

    private void UpdateCropSummary()
    {
        if (CropSummary == null || ResetCrop == null || StartCrop == null) return;
        if (cropRect == null)
        {
            CropSummary.Text = T("cropNone");
        }
        else
        {
            double l = cropRect[0] / 100.0;
            double t = cropRect[1] / 100.0;
            double r = (10000 - cropRect[2]) / 100.0;
            double b = (10000 - cropRect[3]) / 100.0;
            CropSummary.Text = T("cropActive", l, t, r, b);
        }
        StartCrop.IsEnabled = !busy && !running && !editing && Targets.SelectedItem != null;
        ResetCrop.IsEnabled = !busy && !running && !editing && cropRect != null;
    }

    private void PersistCrop()
    {
        try
        {
            Directory.CreateDirectory(ProfileDir);
            var path = ProfileFile;
            Settings baseCfg = File.Exists(path)
                ? (Profiles.SelectedIndex > 0 ? ReadProfile((string)Profiles.SelectedItem) : LoadSafe(path))
                : ReadSettings();
            if (Profiles.SelectedIndex <= 0)
                baseCfg = baseCfg with { ProcessName = "", Executable = null, WindowKey = null, AutoStart = false };
            WriteProfile(path, baseCfg with { Crop = cropRect });
            Status.Text = T("saved");
        }
        catch (Exception ex) { Status.Text = ex.Message; }
    }

    private void ResetCrop_Click(object sender, RoutedEventArgs e)
    {
        if (busy || running || editing) return;
        cropRect = null;
        UpdateCropSummary();
        PersistCrop();
    }

    private async Task<(BitmapImage Bitmap, int Width, int Height)> CaptureCropSnapshotAsync()
    {
        var shot = await Request("snapshot");
        var path = shot.GetProperty("path").GetString() ?? throw new IOException(T("cropNoImage"));
        var width = shot.GetProperty("width").GetInt32();
        var height = shot.GetProperty("height").GetInt32();
        byte[] bytes;
        try
        {
            bytes = await File.ReadAllBytesAsync(path);
        }
        finally
        {
            try { File.Delete(path); } catch { }
        }
        using var stream = new InMemoryRandomAccessStream();
        using (var writer = new DataWriter(stream))
        {
            writer.WriteBytes(bytes);
            await writer.StoreAsync();
            writer.DetachStream();
        }
        stream.Seek(0);
        var bitmap = new BitmapImage();
        await bitmap.SetSourceAsync(stream);
        return (bitmap, Math.Max(width, 1), Math.Max(height, 1));
    }

    private async void StartCrop_Click(object sender, RoutedEventArgs e)
    {
        if (cropWindow != null) { cropWindow.Activate(); return; }
        if (editing || busy || running || closed || Targets.SelectedItem == null) return;
        editing = true;
        UpdateButtons();
        (BitmapImage Bitmap, int Width, int Height) shot;
        try
        {
            Status.Text = T("cropCapturing");
            shot = await CaptureCropSnapshotAsync();
        }
        catch (Exception ex) when (!closed)
        {
            editing = false;
            UpdateButtons();
            Status.Text = T("cropCaptureFailed", ex.Message);
            return;
        }
        if (closed) { editing = false; return; }
        Status.Text = T("ready", Targets.Items.Count);
        OpenCropWindow(shot.Bitmap, shot.Width, shot.Height);
    }

    private void OpenCropWindow(BitmapImage initialBitmap, int imgW, int imgH)
    {
        var window = new Window { Title = "FluxScale · " + T("cropEditorTitle") };
        cropWindow = window;
        window.AppWindow.SetIcon(LogoPath);
        ResizeForDpi(window, 1040, 740);

        int MinW() => Math.Min(imgW, 64);
        int MinH() => Math.Min(imgH, 64);
        int ScaleFromNorm(int v, int dim) => Math.Clamp((int)Math.Round(v * dim / 10000.0), 0, dim);
        int ToNorm(int v, int dim) => Math.Clamp((int)Math.Round(v * 10000.0 / dim), 0, 10000);

        int pxLeft = 0, pxTop = 0, pxRight = imgW, pxBottom = imgH;
        void LoadNorm(int[]? norm)
        {
            if (norm == null)
            {
                pxLeft = 0; pxTop = 0; pxRight = imgW; pxBottom = imgH;
                return;
            }
            pxLeft = ScaleFromNorm(norm[0], imgW);
            pxTop = ScaleFromNorm(norm[1], imgH);
            pxRight = ScaleFromNorm(norm[2], imgW);
            pxBottom = ScaleFromNorm(norm[3], imgH);
            ClampSelection();
        }
        void ClampSelection()
        {
            var minW = MinW();
            var minH = MinH();
            pxLeft = Math.Clamp(pxLeft, 0, imgW - minW);
            pxTop = Math.Clamp(pxTop, 0, imgH - minH);
            pxRight = Math.Clamp(pxRight, pxLeft + minW, imgW);
            pxBottom = Math.Clamp(pxBottom, pxTop + minH, imgH);
        }
        LoadNorm(cropRect);

        var root = new Grid
        {
            Padding = new Thickness(18),
            RowSpacing = 12,
            Background = RootLayout.Background,
            RequestedTheme = RootLayout.RequestedTheme
        };
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        var header = new StackPanel { Spacing = 4 };
        var hint = new TextBlock { Text = T("cropHint"), TextWrapping = TextWrapping.Wrap, Opacity = 0.8 };
        var dimensions = new TextBlock { FontWeight = Microsoft.UI.Text.FontWeights.SemiBold, TextWrapping = TextWrapping.Wrap };
        header.Children.Add(hint);
        header.Children.Add(dimensions);
        Grid.SetRow(header, 0);
        root.Children.Add(header);

        var stageFrame = new Border
        {
            CornerRadius = new CornerRadius(8),
            Background = new SolidColorBrush(Color.FromArgb(255, 18, 22, 30)),
            BorderBrush = new SolidColorBrush(Color.FromArgb(64, 255, 255, 255)),
            BorderThickness = new Thickness(1)
        };
        var canvas = new Canvas
        {
            Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            VerticalAlignment = VerticalAlignment.Stretch
        };
        stageFrame.Child = canvas;
        Grid.SetRow(stageFrame, 1);
        root.Children.Add(stageFrame);

        var previewImage = new Image
        {
            Source = initialBitmap,
            Stretch = Stretch.Fill,
            IsHitTestVisible = false
        };
        var maskBrush = new SolidColorBrush(Color.FromArgb(165, 0, 0, 0));
        var accentBrush = new SolidColorBrush(Color.FromArgb(255, 68, 231, 212));
        var handleStroke = new SolidColorBrush(Color.FromArgb(230, 12, 16, 22));
        Rectangle MakeMask() => new() { Fill = maskBrush, IsHitTestVisible = false };
        var maskTop = MakeMask();
        var maskBottom = MakeMask();
        var maskLeft = MakeMask();
        var maskRight = MakeMask();
        var selectionBox = new Rectangle
        {
            Stroke = accentBrush,
            StrokeThickness = 2,
            Fill = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
            IsHitTestVisible = false
        };
        Rectangle MakeHandle(double w, double h) => new()
        {
            Width = w,
            Height = h,
            Fill = accentBrush,
            Stroke = handleStroke,
            StrokeThickness = 1,
            RadiusX = 2,
            RadiusY = 2,
            IsHitTestVisible = false
        };
        var hTL = MakeHandle(12, 12);
        var hTR = MakeHandle(12, 12);
        var hBL = MakeHandle(12, 12);
        var hBR = MakeHandle(12, 12);
        var hTop = MakeHandle(30, 6);
        var hBottom = MakeHandle(30, 6);
        var hLeft = MakeHandle(6, 30);
        var hRight = MakeHandle(6, 30);

        foreach (UIElement el in new UIElement[]
        {
            previewImage, maskTop, maskBottom, maskLeft, maskRight, selectionBox,
            hTop, hBottom, hLeft, hRight, hTL, hTR, hBL, hBR
        })
        {
            canvas.Children.Add(el);
        }

        // Bottom bar: fine-tune pixel trims + action buttons
        var footer = new StackPanel { Spacing = 10 };
        var trimGrid = new Grid { ColumnSpacing = 10 };
        for (int i = 0; i < 4; i++) trimGrid.ColumnDefinitions.Add(new ColumnDefinition());
        NumberBox MakeTrim(string headerText) => new()
        {
            Header = headerText,
            Minimum = 0,
            SmallChange = 1,
            LargeChange = 10,
            SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact,
            HorizontalAlignment = HorizontalAlignment.Stretch
        };
        var trimLeft = MakeTrim(T("cropLeft"));
        var trimTop = MakeTrim(T("cropTop"));
        var trimRight = MakeTrim(T("cropRight"));
        var trimBottom = MakeTrim(T("cropBottom"));
        Grid.SetColumn(trimLeft, 0);
        Grid.SetColumn(trimTop, 1);
        Grid.SetColumn(trimRight, 2);
        Grid.SetColumn(trimBottom, 3);
        trimGrid.Children.Add(trimLeft);
        trimGrid.Children.Add(trimTop);
        trimGrid.Children.Add(trimRight);
        trimGrid.Children.Add(trimBottom);
        footer.Children.Add(trimGrid);

        var actionGrid = new Grid { ColumnSpacing = 8 };
        actionGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        actionGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        actionGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var leftActions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var recaptureBtn = new Button { Content = T("cropRecapture") };
        var resetBtn = new Button { Content = T("cropReset") };
        leftActions.Children.Add(recaptureBtn);
        leftActions.Children.Add(resetBtn);
        var editorNotice = new TextBlock { VerticalAlignment = VerticalAlignment.Center, Opacity = 0.8, TextTrimming = TextTrimming.CharacterEllipsis };
        var rightActions = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        var cancelBtn = new Button { Content = T("cancel") };
        var applyBtn = new Button
        {
            Content = T("cropApply"),
            Style = (Style)Application.Current.Resources["AccentButtonStyle"]
        };
        rightActions.Children.Add(cancelBtn);
        rightActions.Children.Add(applyBtn);
        Grid.SetColumn(leftActions, 0);
        Grid.SetColumn(editorNotice, 1);
        Grid.SetColumn(rightActions, 2);
        actionGrid.Children.Add(leftActions);
        actionGrid.Children.Add(editorNotice);
        actionGrid.Children.Add(rightActions);
        footer.Children.Add(actionGrid);
        Grid.SetRow(footer, 2);
        root.Children.Add(footer);

        double imgLeft = 0, imgTop = 0, dispW = 0, dispH = 0;
        bool syncingBoxes = false;

        void UpdateVisuals(bool syncBoxes = true)
        {
            var cw = canvas.ActualWidth;
            var ch = canvas.ActualHeight;
            if (cw <= 4 || ch <= 4 || imgW <= 0 || imgH <= 0) return;
            const double pad = 12;
            var availW = Math.Max(1, cw - pad * 2);
            var availH = Math.Max(1, ch - pad * 2);
            var scale = Math.Min(availW / imgW, availH / imgH);
            dispW = Math.Max(1, imgW * scale);
            dispH = Math.Max(1, imgH * scale);
            imgLeft = (cw - dispW) * 0.5;
            imgTop = (ch - dispH) * 0.5;

            Canvas.SetLeft(previewImage, imgLeft);
            Canvas.SetTop(previewImage, imgTop);
            previewImage.Width = dispW;
            previewImage.Height = dispH;

            double selL = imgLeft + pxLeft * scale;
            double selT = imgTop + pxTop * scale;
            double selR = imgLeft + pxRight * scale;
            double selB = imgTop + pxBottom * scale;
            double selW = Math.Max(1, selR - selL);
            double selH = Math.Max(1, selB - selT);

            // Top mask
            Canvas.SetLeft(maskTop, imgLeft);
            Canvas.SetTop(maskTop, imgTop);
            maskTop.Width = dispW;
            maskTop.Height = Math.Max(0, selT - imgTop);
            // Bottom mask
            Canvas.SetLeft(maskBottom, imgLeft);
            Canvas.SetTop(maskBottom, selB);
            maskBottom.Width = dispW;
            maskBottom.Height = Math.Max(0, imgTop + dispH - selB);
            // Left mask
            Canvas.SetLeft(maskLeft, imgLeft);
            Canvas.SetTop(maskLeft, selT);
            maskLeft.Width = Math.Max(0, selL - imgLeft);
            maskLeft.Height = selH;
            // Right mask
            Canvas.SetLeft(maskRight, selR);
            Canvas.SetTop(maskRight, selT);
            maskRight.Width = Math.Max(0, imgLeft + dispW - selR);
            maskRight.Height = selH;

            Canvas.SetLeft(selectionBox, selL);
            Canvas.SetTop(selectionBox, selT);
            selectionBox.Width = selW;
            selectionBox.Height = selH;

            void Place(Rectangle h, double cx, double cy)
            {
                Canvas.SetLeft(h, cx - h.Width * 0.5);
                Canvas.SetTop(h, cy - h.Height * 0.5);
            }
            Place(hTL, selL, selT);
            Place(hTR, selR, selT);
            Place(hBL, selL, selB);
            Place(hBR, selR, selB);
            Place(hTop, (selL + selR) * 0.5, selT);
            Place(hBottom, (selL + selR) * 0.5, selB);
            Place(hLeft, selL, (selT + selB) * 0.5);
            Place(hRight, selR, (selT + selB) * 0.5);

            var outW = pxRight - pxLeft;
            var outH = pxBottom - pxTop;
            dimensions.Text = T("cropDimensions", imgW, imgH, outW, outH, pxLeft, pxTop, imgW - pxRight, imgH - pxBottom);

            if (syncBoxes)
            {
                syncingBoxes = true;
                var maxTrimX = Math.Max(0, imgW - MinW());
                var maxTrimY = Math.Max(0, imgH - MinH());
                trimLeft.Maximum = maxTrimX;
                trimRight.Maximum = maxTrimX;
                trimTop.Maximum = maxTrimY;
                trimBottom.Maximum = maxTrimY;
                trimLeft.Value = pxLeft;
                trimTop.Value = pxTop;
                trimRight.Value = imgW - pxRight;
                trimBottom.Value = imgH - pxBottom;
                syncingBoxes = false;
            }
        }

        void OnTrimChanged(NumberBox sender, NumberBoxValueChangedEventArgs args)
        {
            if (syncingBoxes || !double.IsFinite(args.NewValue)) return;
            var val = Math.Max(0, (int)Math.Round(args.NewValue));
            var minW = MinW();
            var minH = MinH();
            if (ReferenceEquals(sender, trimLeft))
                pxLeft = Math.Clamp(val, 0, pxRight - minW);
            else if (ReferenceEquals(sender, trimTop))
                pxTop = Math.Clamp(val, 0, pxBottom - minH);
            else if (ReferenceEquals(sender, trimRight))
                pxRight = Math.Clamp(imgW - val, pxLeft + minW, imgW);
            else if (ReferenceEquals(sender, trimBottom))
                pxBottom = Math.Clamp(imgH - val, pxTop + minH, imgH);
            UpdateVisuals(syncBoxes: true);
        }
        trimLeft.ValueChanged += OnTrimChanged;
        trimTop.ValueChanged += OnTrimChanged;
        trimRight.ValueChanged += OnTrimChanged;
        trimBottom.ValueChanged += OnTrimChanged;

        CropDragMode dragMode = CropDragMode.None;
        int startPxX = 0, startPxY = 0;
        int origL = 0, origT = 0, origR = 0, origB = 0;

        (int X, int Y) CanvasToPixel(Windows.Foundation.Point pt)
        {
            if (dispW <= 0 || dispH <= 0) return (0, 0);
            int x = Math.Clamp((int)Math.Round((pt.X - imgLeft) * imgW / dispW), 0, imgW);
            int y = Math.Clamp((int)Math.Round((pt.Y - imgTop) * imgH / dispH), 0, imgH);
            return (x, y);
        }

        CropDragMode HitTest(Windows.Foundation.Point pt)
        {
            if (dispW <= 0 || dispH <= 0) return CropDragMode.None;
            double scale = dispW / imgW;
            double selL = imgLeft + pxLeft * scale;
            double selT = imgTop + pxTop * scale;
            double selR = imgLeft + pxRight * scale;
            double selB = imgTop + pxBottom * scale;
            const double hit = 14;
            bool nearL = Math.Abs(pt.X - selL) <= hit;
            bool nearR = Math.Abs(pt.X - selR) <= hit;
            bool nearT = Math.Abs(pt.Y - selT) <= hit;
            bool nearB = Math.Abs(pt.Y - selB) <= hit;
            bool inX = pt.X >= selL - hit && pt.X <= selR + hit;
            bool inY = pt.Y >= selT - hit && pt.Y <= selB + hit;

            if (nearL && nearT) return CropDragMode.TopLeft;
            if (nearR && nearT) return CropDragMode.TopRight;
            if (nearL && nearB) return CropDragMode.BottomLeft;
            if (nearR && nearB) return CropDragMode.BottomRight;
            if (nearL && inY) return CropDragMode.Left;
            if (nearR && inY) return CropDragMode.Right;
            if (nearT && inX) return CropDragMode.Top;
            if (nearB && inX) return CropDragMode.Bottom;
            if (pt.X > selL && pt.X < selR && pt.Y > selT && pt.Y < selB) return CropDragMode.Move;
            if (pt.X >= imgLeft - hit && pt.X <= imgLeft + dispW + hit && pt.Y >= imgTop - hit && pt.Y <= imgTop + dispH + hit)
                return CropDragMode.Create;
            return CropDragMode.None;
        }

        canvas.SizeChanged += (_, _) => UpdateVisuals(syncBoxes: false);
        canvas.PointerPressed += (_, a) =>
        {
            var pt = a.GetCurrentPoint(canvas).Position;
            var mode = HitTest(pt);
            if (mode == CropDragMode.None) return;
            if (!canvas.CapturePointer(a.Pointer)) return;
            dragMode = mode;
            (startPxX, startPxY) = CanvasToPixel(pt);
            (origL, origT, origR, origB) = (pxLeft, pxTop, pxRight, pxBottom);
            editorNotice.Text = "";
            a.Handled = true;
        };
        canvas.PointerMoved += (_, a) =>
        {
            if (dragMode == CropDragMode.None) return;
            var (curX, curY) = CanvasToPixel(a.GetCurrentPoint(canvas).Position);
            int dx = curX - startPxX;
            int dy = curY - startPxY;
            int minW = MinW();
            int minH = MinH();
            switch (dragMode)
            {
                case CropDragMode.Left:
                    pxLeft = Math.Clamp(origL + dx, 0, origR - minW);
                    break;
                case CropDragMode.Right:
                    pxRight = Math.Clamp(origR + dx, origL + minW, imgW);
                    break;
                case CropDragMode.Top:
                    pxTop = Math.Clamp(origT + dy, 0, origB - minH);
                    break;
                case CropDragMode.Bottom:
                    pxBottom = Math.Clamp(origB + dy, origT + minH, imgH);
                    break;
                case CropDragMode.TopLeft:
                    pxLeft = Math.Clamp(origL + dx, 0, origR - minW);
                    pxTop = Math.Clamp(origT + dy, 0, origB - minH);
                    break;
                case CropDragMode.TopRight:
                    pxRight = Math.Clamp(origR + dx, origL + minW, imgW);
                    pxTop = Math.Clamp(origT + dy, 0, origB - minH);
                    break;
                case CropDragMode.BottomLeft:
                    pxLeft = Math.Clamp(origL + dx, 0, origR - minW);
                    pxBottom = Math.Clamp(origB + dy, origT + minH, imgH);
                    break;
                case CropDragMode.BottomRight:
                    pxRight = Math.Clamp(origR + dx, origL + minW, imgW);
                    pxBottom = Math.Clamp(origB + dy, origT + minH, imgH);
                    break;
                case CropDragMode.Move:
                {
                    int w = origR - origL;
                    int h = origB - origT;
                    pxLeft = Math.Clamp(origL + dx, 0, imgW - w);
                    pxTop = Math.Clamp(origT + dy, 0, imgH - h);
                    pxRight = pxLeft + w;
                    pxBottom = pxTop + h;
                    break;
                }
                case CropDragMode.Create:
                {
                    int l = Math.Min(startPxX, curX);
                    int r = Math.Max(startPxX, curX);
                    int t = Math.Min(startPxY, curY);
                    int b = Math.Max(startPxY, curY);
                    if (r - l >= minW) { pxLeft = l; pxRight = r; }
                    if (b - t >= minH) { pxTop = t; pxBottom = b; }
                    break;
                }
            }
            UpdateVisuals(syncBoxes: true);
        };
        void EndDrag(Pointer? pointer)
        {
            if (dragMode == CropDragMode.None) return;
            dragMode = CropDragMode.None;
            if (pointer != null) canvas.ReleasePointerCapture(pointer);
            UpdateVisuals(syncBoxes: true);
        }
        canvas.PointerReleased += (_, a) => EndDrag(a.Pointer);
        canvas.PointerCaptureLost += (_, _) => EndDrag(null);

        resetBtn.Click += (_, _) =>
        {
            pxLeft = 0; pxTop = 0; pxRight = imgW; pxBottom = imgH;
            editorNotice.Text = "";
            UpdateVisuals(syncBoxes: true);
        };
        recaptureBtn.Click += async (_, _) =>
        {
            recaptureBtn.IsEnabled = applyBtn.IsEnabled = resetBtn.IsEnabled = false;
            editorNotice.Text = T("cropCapturing");
            try
            {
                var currentNorm = (pxLeft == 0 && pxTop == 0 && pxRight == imgW && pxBottom == imgH)
                    ? null
                    : NormalizeCrop([ToNorm(pxLeft, imgW), ToNorm(pxTop, imgH), ToNorm(pxRight, imgW), ToNorm(pxBottom, imgH)]);
                var next = await CaptureCropSnapshotAsync();
                if (cropWindow != window) return;
                imgW = next.Width;
                imgH = next.Height;
                previewImage.Source = next.Bitmap;
                LoadNorm(currentNorm);
                editorNotice.Text = "";
                UpdateVisuals(syncBoxes: true);
            }
            catch (Exception ex)
            {
                if (cropWindow == window) editorNotice.Text = T("cropCaptureFailed", ex.Message);
            }
            finally
            {
                if (cropWindow == window) recaptureBtn.IsEnabled = applyBtn.IsEnabled = resetBtn.IsEnabled = true;
            }
        };
        cancelBtn.Click += (_, _) => window.Close();
        applyBtn.Click += (_, _) =>
        {
            if (pxLeft == 0 && pxTop == 0 && pxRight == imgW && pxBottom == imgH)
            {
                cropRect = null;
            }
            else
            {
                int l = ToNorm(pxLeft, imgW);
                int t = ToNorm(pxTop, imgH);
                int r = ToNorm(pxRight, imgW);
                int b = ToNorm(pxBottom, imgH);
                if (r <= l) r = Math.Min(10000, l + 1);
                if (b <= t) b = Math.Min(10000, t + 1);
                cropRect = NormalizeCrop([l, t, r, b]);
            }
            UpdateCropSummary();
            PersistCrop();
            window.Close();
        };

        // Resolve the page brush in the main window's theme scope, including
        // overrides where the application theme differs from the system theme.
        void ApplyTheme()
        {
            root.RequestedTheme = RootLayout.RequestedTheme;
            root.Background = RootLayout.Background;
            if (!Microsoft.UI.Windowing.AppWindowTitleBar.IsCustomizationSupported()) return;
            var bar = window.AppWindow.TitleBar;
            var dark = RootLayout.ActualTheme == ElementTheme.Dark;
            var ink = dark ? Microsoft.UI.Colors.White : Microsoft.UI.Colors.Black;
            var page = (RootLayout.Background as SolidColorBrush)?.Color;
            bar.BackgroundColor = bar.InactiveBackgroundColor = page;
            bar.ButtonBackgroundColor = bar.ButtonInactiveBackgroundColor = page;
            bar.ForegroundColor = bar.ButtonForegroundColor = ink;
            bar.InactiveForegroundColor = bar.ButtonInactiveForegroundColor = Color.FromArgb(150, ink.R, ink.G, ink.B);
            bar.ButtonHoverForegroundColor = bar.ButtonPressedForegroundColor = ink;
            bar.ButtonHoverBackgroundColor = Color.FromArgb(35, ink.R, ink.G, ink.B);
            bar.ButtonPressedBackgroundColor = Color.FromArgb(55, ink.R, ink.G, ink.B);
        }
        void ThemeUpdated(FrameworkElement sender, object args) => ApplyTheme();
        RootLayout.ActualThemeChanged += ThemeUpdated;
        refreshCropTheme = ApplyTheme;
        ApplyTheme();
        window.Closed += (_, _) =>
        {
            RootLayout.ActualThemeChanged -= ThemeUpdated;
            cropWindow = null;
            refreshCropTheme = null;
            editing = false;
            if (!closed) UpdateButtons();
        };
        window.Content = root;
        window.Activate();
        UpdateVisuals(syncBoxes: true);
    }
}
