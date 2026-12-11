# Captures a Capturador window by PID + exact title with PrintWindow.
# No input injection and no process management: the caller starts and closes
# only its own process. Usage:
#   powershell -NoProfile -File docs\capturas\capture-by-pid.ps1 -ProcessId 1234 -Title "Capturador" -Out docs\capturas\real\panel.png
param(
    [Parameter(Mandatory = $true)][int]$ProcessId,
    [Parameter(Mandatory = $true)][string]$Title,
    [Parameter(Mandatory = $true)][string]$Out
)

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class CapturadorShotByPid
{
    [DllImport("user32.dll")]
    public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc callback, IntPtr lParam);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder text, int count);
    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")]
    public static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);

    // Exact title, or a simple '*' wildcard: ASCII patterns avoid the console
    // code page mangling non-ASCII titles such as "Capturador \u00b7 Aviso".
    static bool Matches(string text, string pattern)
    {
        if (pattern.IndexOf('*') < 0) { return text == pattern; }
        int index = 0;
        foreach (string part in pattern.Split('*'))
        {
            if (part.Length == 0) { continue; }
            int found = text.IndexOf(part, index, StringComparison.Ordinal);
            if (found < 0) { return false; }
            index = found + part.Length;
        }
        return true;
    }

    static IntPtr Find(uint pid, string title, out bool visible)
    {
        IntPtr found = IntPtr.Zero;
        bool foundVisible = false;
        EnumWindows(delegate(IntPtr hwnd, IntPtr lparam)
        {
            uint owner;
            GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid) { return true; }
            StringBuilder text = new StringBuilder(512);
            GetWindowText(hwnd, text, text.Capacity);
            if (!Matches(text.ToString(), title)) { return true; }
            bool isVisible = IsWindowVisible(hwnd);
            if (found == IntPtr.Zero || (isVisible && !foundVisible))
            {
                found = hwnd;
                foundVisible = isVisible;
            }
            return true;
        }, IntPtr.Zero);
        visible = foundVisible;
        return found;
    }

    public static bool Take(uint pid, string title, string path)
    {
        SetProcessDpiAwarenessContext(new IntPtr(-4));
        bool visible;
        IntPtr hwnd = Find(pid, title, out visible);
        if (hwnd == IntPtr.Zero)
        {
            Console.WriteLine("NO_WINDOW pid=" + pid + " title=" + title);
            return false;
        }
        RECT rect;
        if (!GetWindowRect(hwnd, out rect)) { Console.WriteLine("GetWindowRect failed"); return false; }
        int width = rect.Right - rect.Left;
        int height = rect.Bottom - rect.Top;
        if (width <= 0 || height <= 0) { Console.WriteLine("empty rect"); return false; }
        using (Bitmap bitmap = new Bitmap(width, height))
        {
            using (Graphics graphics = Graphics.FromImage(bitmap))
            {
                IntPtr hdc = graphics.GetHdc();
                bool ok = PrintWindow(hwnd, hdc, 2);
                graphics.ReleaseHdc(hdc);
                if (!ok) { Console.WriteLine("PrintWindow returned false"); }
            }
            bitmap.Save(path, ImageFormat.Png);
        }
        Console.WriteLine("OK title=" + title + " " + width + "x" + height + " visible=" + visible + " -> " + path);
        return true;
    }
}
'@

if (-not [System.IO.Path]::IsPathRooted($Out)) { $Out = Join-Path (Get-Location).Path $Out }
$directory = Split-Path -Parent $Out
if ($directory) { New-Item -ItemType Directory -Force $directory | Out-Null }
if (-not [CapturadorShotByPid]::Take([uint32]$ProcessId, $Title, $Out)) { exit 1 }
