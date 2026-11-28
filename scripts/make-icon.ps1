# Draws assets/mantel.ico: a dark rounded tile with a three-quarter accent ring.
# Only needed if you want to change the icon; the .ico is checked in.
Add-Type -AssemblyName System.Drawing

function New-Tile([int]$n) {
    $bmp = New-Object System.Drawing.Bitmap $n, $n, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'
    $g.PixelOffsetMode = 'HighQuality'
    $g.Clear([System.Drawing.Color]::Transparent)

    $r = $n * 0.23
    $d = 2 * $r
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($n - $d, 0, $d, $d, 270, 90)
    $path.AddArc($n - $d, $n - $d, $d, $d, 0, 90)
    $path.AddArc(0, $n - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $g.FillPath((New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(255, 22, 22, 25))), $path)

    $w = [Math]::Max(1.6, $n * 0.095)
    $m = $n * 0.25
    $box = New-Object System.Drawing.RectangleF $m, $m, ($n - 2 * $m), ($n - 2 * $m)
    $track = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 52, 52, 58)), $w
    $g.DrawEllipse($track, $box)
    $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 255, 159, 10)), $w
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'
    $g.DrawArc($pen, $box, 0, 270)
    $g.Dispose()
    $bmp
}

$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$images = foreach ($n in $sizes) {
    $bmp = New-Tile $n
    $ms = New-Object System.IO.MemoryStream
    if ($n -eq 256) {
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    } else {
        # Classic 32-bit DIB entry: header, bottom-up BGRA rows, then an empty AND mask.
        $bw = New-Object System.IO.BinaryWriter $ms
        $bw.Write([int]40); $bw.Write([int]$n); $bw.Write([int]($n * 2))
        $bw.Write([int16]1); $bw.Write([int16]32); $bw.Write([int]0)
        $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0); $bw.Write([int]0)
        for ($y = $n - 1; $y -ge 0; $y--) {
            for ($x = 0; $x -lt $n; $x++) {
                $c = $bmp.GetPixel($x, $y)
                $bw.Write([byte]$c.B); $bw.Write([byte]$c.G); $bw.Write([byte]$c.R); $bw.Write([byte]$c.A)
            }
        }
        $row = [int]([Math]::Ceiling($n / 32.0) * 4)
        $bw.Write((New-Object byte[] ($row * $n)))
        $bw.Flush()
    }
    $bmp.Dispose()
    , $ms.ToArray()
}

$out = Join-Path (Split-Path $PSScriptRoot -Parent) 'assets\mantel.ico'
$fs = [System.IO.File]::Create($out)
$w = New-Object System.IO.BinaryWriter $fs
$w.Write([int16]0); $w.Write([int16]1); $w.Write([int16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = $sizes[$i]
    $w.Write([byte]($n % 256)); $w.Write([byte]($n % 256)); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([int16]1); $w.Write([int16]32)
    $w.Write([int]$images[$i].Length); $w.Write([int]$offset)
    $offset += $images[$i].Length
}
foreach ($bytes in $images) { $w.Write($bytes) }
$w.Close()
"wrote $out"
