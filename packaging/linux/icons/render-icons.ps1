# Genera los PNG de hicolor para el icono de Capturador.
#
# La geometría reproduce capturador.svg (lienzo de 64 unidades) con GDI+.
# Windows PowerShell 5.1 ya trae System.Drawing, así que no hace falta ninguna
# herramienta nueva. El SVG es la fuente de verdad; si cambia el dibujo, hay
# que cambiar los dos y volver a ejecutar:
#
#   powershell -ExecutionPolicy Bypass -File packaging\linux\icons\render-icons.ps1
#
# En Linux se puede regenerar desde el SVG con rsvg-convert o inkscape.
param(
    [string]$OutDir = (Join-Path $PSScriptRoot 'hicolor'),
    [int[]]$Sizes = @(16, 24, 32, 48, 64, 128, 256, 512)
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-RoundedRectPath {
    param([float]$X, [float]$Y, [float]$Width, [float]$Height, [float]$Radius)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $Radius * 2
    $path.AddArc($X, $Y, $d, $d, 180, 90)
    $path.AddArc($X + $Width - $d, $Y, $d, $d, 270, 90)
    $path.AddArc($X + $Width - $d, $Y + $Height - $d, $d, $d, 0, 90)
    $path.AddArc($X, $Y + $Height - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

foreach ($size in $Sizes) {
    $scale = $size / 64.0
    $bitmap = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bitmap)
    try {
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)

        # Fondo: cuadrado redondeado #1F2430.
        $bg = New-RoundedRectPath (2 * $scale) (2 * $scale) (60 * $scale) (60 * $scale) (14 * $scale)
        $bgBrush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 31, 36, 48))
        $g.FillPath($bgBrush, $bg)

        # Esquinas de encuadre #F5F7FA con remates redondos.
        $cornerPen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 245, 247, 250)), ([float](4 * $scale))
        $cornerPen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
        $cornerPen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
        $cornerPen.LineJoin = [System.Drawing.Drawing2D.LineJoin]::Round
        $corners = @(
            @(@(18, 12), @(12, 12), @(12, 18)),
            @(@(46, 12), @(52, 12), @(52, 18)),
            @(@(18, 52), @(12, 52), @(12, 46)),
            @(@(46, 52), @(52, 52), @(52, 46))
        )
        foreach ($corner in $corners) {
            $points = foreach ($p in $corner) {
                New-Object System.Drawing.PointF ([float]($p[0] * $scale)), ([float]($p[1] * $scale))
            }
            $g.DrawLines($cornerPen, [System.Drawing.PointF[]]$points)
        }

        # Lente #FF6868: anillo y punto central.
        $lensPen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 255, 104, 104)), ([float](4 * $scale))
        $g.DrawEllipse($lensPen, [float]((32 - 10) * $scale), [float]((32 - 10) * $scale), [float](20 * $scale), [float](20 * $scale))
        $dotBrush = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 255, 104, 104))
        $r = 3.5 * $scale
        $g.FillEllipse($dotBrush, [float](32 * $scale - $r), [float](32 * $scale - $r), [float]($r * 2), [float]($r * 2))

        $dir = Join-Path $OutDir ("{0}x{0}\apps" -f $size)
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        $file = Join-Path $dir 'capturador.png'
        $bitmap.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
        Write-Host ("{0} ({1} bytes)" -f $file, (Get-Item $file).Length)
    } finally {
        $g.Dispose()
        $bitmap.Dispose()
        if ($bgBrush) { $bgBrush.Dispose() }
        if ($bg) { $bg.Dispose() }
        if ($cornerPen) { $cornerPen.Dispose() }
        if ($lensPen) { $lensPen.Dispose() }
        if ($dotBrush) { $dotBrush.Dispose() }
    }
}
