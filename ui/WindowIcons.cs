using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;

namespace FluxScale;

internal static class WindowIcons
{
    private const int IconPixels = 32;
    private const int ByteCount = IconPixels * IconPixels * 4;

    private const uint WmGetIcon = 0x007F;
    private const nuint IconSmall = 0;
    private const nuint IconBig = 1;
    private const nuint IconSmall2 = 2;
    private const uint SmtoAbortIfHung = 0x0002;
    private const int GclpHicon = -14;
    private const int GclpHiconSm = -34;
    private const uint ProcessQueryLimitedInformation = 0x1000;
    private const uint ShgfiIcon = 0x000000100;
    private const uint ShgfiLargeIcon = 0x000000000;
    private const uint DiNormal = 0x0003;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct ShFileInfoW
    {
        public nint hIcon;
        public int iIcon;
        public uint dwAttributes;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)]
        public string szDisplayName;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)]
        public string szTypeName;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfoHeader
    {
        public uint biSize;
        public int biWidth;
        public int biHeight;
        public ushort biPlanes;
        public ushort biBitCount;
        public uint biCompression;
        public uint biSizeImage;
        public int biXPelsPerMeter;
        public int biYPelsPerMeter;
        public uint biClrUsed;
        public uint biClrImportant;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint SendMessageTimeoutW(
        nint hWnd, uint msg, nuint wParam, nint lParam,
        uint fuFlags, uint uTimeout, out nint lpdwResult);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern nint GetClassLongPtrW(nint hWnd, int nIndex);

    [DllImport("user32.dll")]
    private static extern bool DrawIconEx(
        nint hdc, int xLeft, int yTop, nint hIcon, int cxWidth, int cyWidth,
        uint istepIfAniCur, nint hbrFlickerFreeDraw, uint diFlags);

    [DllImport("user32.dll")]
    private static extern bool DestroyIcon(nint hIcon);

    [DllImport("gdi32.dll")]
    private static extern nint CreateCompatibleDC(nint hdc);

    [DllImport("gdi32.dll")]
    private static extern bool DeleteDC(nint hdc);

    [DllImport("gdi32.dll")]
    private static extern nint CreateDIBSection(
        nint hdc, ref BitmapInfoHeader pbmi, uint usage, out nint ppvBits, nint hSection, uint offset);

    [DllImport("gdi32.dll")]
    private static extern nint SelectObject(nint hdc, nint h);

    [DllImport("gdi32.dll")]
    private static extern bool DeleteObject(nint ho);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern nint OpenProcess(uint dwDesiredAccess, bool bInheritHandle, uint dwProcessId);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool QueryFullProcessImageNameW(
        nint hProcess, uint dwFlags, char[] lpExeName, ref uint lpdwSize);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(nint hObject);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern uint ExtractIconExW(
        string lpszFile, int nIconIndex, out nint phiconLarge, out nint phiconSmall, uint nIcons);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern nuint SHGetFileInfoW(
        string pszPath, uint dwFileAttributes, ref ShFileInfoW psfi, uint cbFileInfo, uint uFlags);

    private static readonly byte[] BlackFill = new byte[ByteCount];
    private static readonly byte[] WhiteFill = Enumerable.Repeat((byte)0xFF, ByteCount).ToArray();

    /// <summary>
    /// Extracts a 32x32 premultiplied BGRA8 icon for the window/process. Safe to call off the UI thread.
    /// Returns the resolved exe path if shell fallback on the UI STA thread is still needed.
    /// </summary>
    internal static (byte[]? Pixels, string? FallbackExe) CapturePixels(nint hwnd, int pid)
    {
        nint hIcon = 0;
        bool owned = false;
        string? exe = null;
        try
        {
            if (hwnd != 0)
            {
                hIcon = QueryWindowIcon(hwnd);
            }
            if (hIcon == 0 && pid > 0)
            {
                exe = TryGetProcessPath(pid);
                if (!string.IsNullOrEmpty(exe))
                {
                    if (ExtractIconExW(exe, 0, out var large, out var small, 1) > 0)
                    {
                        if (large != 0)
                        {
                            hIcon = large;
                            owned = true;
                            if (small != 0) DestroyIcon(small);
                        }
                        else if (small != 0)
                        {
                            hIcon = small;
                            owned = true;
                        }
                    }
                }
            }
            if (hIcon == 0) return (null, exe);
            var pixels = RenderIconToPremulBgra(hIcon);
            return (pixels, pixels == null ? exe : null);
        }
        catch
        {
            return (null, exe);
        }
        finally
        {
            if (owned && hIcon != 0) DestroyIcon(hIcon);
        }
    }

    /// <summary>
    /// Shell fallback that must be called on the STA UI thread (COM initialized).
    /// </summary>
    internal static byte[]? CaptureShellPixels(string? exePath)
    {
        if (string.IsNullOrEmpty(exePath)) return null;
        nint hIcon = 0;
        try
        {
            var shfi = new ShFileInfoW();
            if (SHGetFileInfoW(exePath, 0, ref shfi, (uint)Marshal.SizeOf<ShFileInfoW>(), ShgfiIcon | ShgfiLargeIcon) != 0
                && shfi.hIcon != 0)
            {
                hIcon = shfi.hIcon;
                return RenderIconToPremulBgra(hIcon);
            }
            return null;
        }
        catch
        {
            return null;
        }
        finally
        {
            if (hIcon != 0) DestroyIcon(hIcon);
        }
    }

    internal static FrameworkElement CreateRow(byte[]? pixels, string label)
    {
        var grid = new Grid { ColumnSpacing = 8, VerticalAlignment = VerticalAlignment.Center };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

        UIElement iconElement;
        if (pixels is { Length: ByteCount })
        {
            var wb = new WriteableBitmap(IconPixels, IconPixels);
            using (var stream = wb.PixelBuffer.AsStream())
            {
                stream.Write(pixels, 0, pixels.Length);
            }
            wb.Invalidate();
            iconElement = new Image
            {
                Source = wb,
                Width = 16,
                Height = 16,
                Stretch = Stretch.Uniform,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }
        else
        {
            iconElement = new FontIcon
            {
                Glyph = "\uE737",
                FontSize = 14,
                Width = 16,
                Height = 16,
                Opacity = 0.72,
                VerticalAlignment = VerticalAlignment.Center,
            };
        }

        var text = new TextBlock
        {
            Text = label,
            TextTrimming = TextTrimming.CharacterEllipsis,
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(text, 1);

        grid.Children.Add(iconElement);
        grid.Children.Add(text);
        return grid;
    }

    private static nint QueryWindowIcon(nint hwnd)
    {
        foreach (var kind in new[] { IconBig, IconSmall2, IconSmall })
        {
            if (SendMessageTimeoutW(hwnd, WmGetIcon, kind, 0, SmtoAbortIfHung, 50, out var result) != 0 && result != 0)
                return result;
        }
        var cls = GetClassLongPtrW(hwnd, GclpHicon);
        if (cls != 0) return cls;
        return GetClassLongPtrW(hwnd, GclpHiconSm);
    }

    private static string? TryGetProcessPath(int pid)
    {
        nint proc = OpenProcess(ProcessQueryLimitedInformation, false, (uint)pid);
        if (proc == 0) return null;
        try
        {
            var buf = new char[1024];
            uint len = (uint)buf.Length;
            return QueryFullProcessImageNameW(proc, 0, buf, ref len) && len > 0
                ? new string(buf, 0, (int)len)
                : null;
        }
        finally
        {
            CloseHandle(proc);
        }
    }

    private static byte[]? RenderIconToPremulBgra(nint hIcon)
    {
        nint hdc = CreateCompatibleDC(0);
        if (hdc == 0) return null;
        nint hbmp = 0;
        nint oldBmp = 0;
        try
        {
            var bmi = new BitmapInfoHeader
            {
                biSize = (uint)Marshal.SizeOf<BitmapInfoHeader>(),
                biWidth = IconPixels,
                biHeight = -IconPixels, // top-down
                biPlanes = 1,
                biBitCount = 32,
                biCompression = 0, // BI_RGB
            };
            hbmp = CreateDIBSection(hdc, ref bmi, 0, out var bits, 0, 0);
            if (hbmp == 0 || bits == 0) return null;
            oldBmp = SelectObject(hdc, hbmp);

            // First pass on transparent black background.
            Marshal.Copy(BlackFill, 0, bits, ByteCount);
            if (!DrawIconEx(hdc, 0, 0, hIcon, IconPixels, IconPixels, 0, 0, DiNormal))
                return null;

            var black = new byte[ByteCount];
            Marshal.Copy(bits, black, 0, ByteCount);

            bool hasAlpha = false;
            for (int i = 3; i < ByteCount; i += 4)
            {
                if (black[i] != 0)
                {
                    hasAlpha = true;
                    break;
                }
            }

            if (hasAlpha)
            {
                // Clamp RGB <= A for valid premultiplied BGRA8.
                for (int i = 0; i < ByteCount; i += 4)
                {
                    byte a = black[i + 3];
                    if (black[i] > a) black[i] = a;
                    if (black[i + 1] > a) black[i + 1] = a;
                    if (black[i + 2] > a) black[i + 2] = a;
                }
                return black;
            }

            // Legacy 1-bit masked icon: alpha channel stays 0 on black; draw on white to recover exact alpha.
            Marshal.Copy(WhiteFill, 0, bits, ByteCount);
            if (!DrawIconEx(hdc, 0, 0, hIcon, IconPixels, IconPixels, 0, 0, DiNormal))
                return null;

            var white = new byte[ByteCount];
            Marshal.Copy(bits, white, 0, ByteCount);

            bool anyOpaque = false;
            for (int i = 0; i < ByteCount; i += 4)
            {
                int aB = 255 - (white[i] - black[i]);
                int aG = 255 - (white[i + 1] - black[i + 1]);
                int aR = 255 - (white[i + 2] - black[i + 2]);
                byte a = (byte)Math.Clamp((aR + aG + aB + 1) / 3, 0, 255);
                if (a != 0) anyOpaque = true;
                black[i + 3] = a;
                if (black[i] > a) black[i] = a;
                if (black[i + 1] > a) black[i + 1] = a;
                if (black[i + 2] > a) black[i + 2] = a;
            }
            return anyOpaque ? black : null;
        }
        finally
        {
            if (oldBmp != 0) SelectObject(hdc, oldBmp);
            if (hbmp != 0) DeleteObject(hbmp);
            DeleteDC(hdc);
        }
    }
}
