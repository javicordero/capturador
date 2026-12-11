# Captures a visible Capturador window with PrintWindow (no input injection).
# Usage: powershell -File docs\capturas\capture-panel.ps1 -Title "Capturador" -Out docs\capturas\real\panel.png
param(
    [string]$Title = "Capturador",
    [Parameter(Mandatory = $true)][string]$Out
)

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public class CapturadorShot
{
    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    public static bool Take(string title, string path)
    {
        SetProcessDpiAwarenessContext(new IntPtr(-4));
        IntPtr hwnd = FindWindow(null, title);
        if (hwnd == IntPtr.Zero) { Console.WriteLine("no window: " + title); return false; }
        RECT rect;
        if (!GetWindowRect(hwnd, out rect)) { return false; }
        int width = rect.Right - rect.Left;
        int height = rect.Bottom - rect.Top;
        if (width <= 0 || height <= 0) { return false; }
        using (var bitmap = new Bitmap(width, height))
        {
            using (var graphics = Graphics.FromImage(bitmap))
            {
                IntPtr hdc = graphics.GetHdc();
                bool ok = PrintWindow(hwnd, hdc, 2);
                graphics.ReleaseHdc(hdc);
                if (!ok) { Console.WriteLine("PrintWindow returned false"); }
            }
            bitmap.Save(path, ImageFormat.Png);
        }
        Console.WriteLine(title + " " + width.ToString() + "x" + height.ToString());
        return true;
    }
}
'@

$directory = Split-Path -Parent $Out
if ($directory) { New-Item -ItemType Directory -Force $directory | Out-Null }
[CapturadorShot]::Take($Title, $Out) | Out-Null
