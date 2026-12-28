# Draws the app icon at every size Windows and the Store need: three connected dots, like a DNS tree.
Add-Type -AssemblyName System.Drawing
$out = "$PSScriptRoot\..\app\Assets"
function New-Icon([int]$Width, [int]$Height, [double]$Share, [string]$Name) {
  $image = [System.Drawing.Bitmap]::new($Width, $Height)
  $g = [System.Drawing.Graphics]::FromImage($image)
  $g.SmoothingMode = 'AntiAlias'
  $s = [Math]::Min($Width, $Height) * $Share; $x = ($Width - $s) / 2; $y = ($Height - $s) / 2; $r = $s * 0.44
  $path = [System.Drawing.Drawing2D.GraphicsPath]::new()
  $path.AddArc($x, $y, $r, $r, 180, 90); $path.AddArc($x + $s - $r, $y, $r, $r, 270, 90)
  $path.AddArc($x + $s - $r, $y + $s - $r, $r, $r, 0, 90); $path.AddArc($x, $y + $s - $r, $r, $r, 90, 90); $path.CloseFigure()
  $box = [System.Drawing.RectangleF]::new($x, $y, $s, $s)
  $g.FillPath([System.Drawing.Drawing2D.LinearGradientBrush]::new($box, [System.Drawing.Color]::FromArgb(56, 182, 248), [System.Drawing.Color]::FromArgb(67, 56, 202), 60), $path)
  $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::White, $s * 0.07)
  $dots = @(@(0.5, 0.27), @(0.27, 0.70), @(0.73, 0.70))
  foreach ($d in $dots[1..2]) { $g.DrawLine($pen, [float]($x + $s * 0.5), [float]($y + $s * 0.27), [float]($x + $s * $d[0]), [float]($y + $s * $d[1])) }
  foreach ($d in $dots) { $q = $s * 0.24; $g.FillEllipse([System.Drawing.Brushes]::White, [float]($x + $s * $d[0] - $q / 2), [float]($y + $s * $d[1] - $q / 2), [float]$q, [float]$q) }
  $image.Save([System.IO.Path]::Combine($out, $Name), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $image.Dispose()
}
foreach ($scale in 100, 200) {
  New-Icon (44 * $scale / 100) (44 * $scale / 100) 0.9 "Square44x44Logo.scale-$scale.png"
  New-Icon (150 * $scale / 100) (150 * $scale / 100) 0.6 "Square150x150Logo.scale-$scale.png"
  New-Icon (310 * $scale / 100) (150 * $scale / 100) 0.6 "Wide310x150Logo.scale-$scale.png"
  New-Icon (620 * $scale / 100) (300 * $scale / 100) 0.5 "SplashScreen.scale-$scale.png"
  New-Icon (50 * $scale / 100) (50 * $scale / 100) 0.95 "StoreLogo.scale-$scale.png"
}
foreach ($size in 16, 24, 32, 48, 256) {
  New-Icon $size $size 1 "Square44x44Logo.targetsize-$size.png"
  Copy-Item "$out\Square44x44Logo.targetsize-$size.png" "$out\Square44x44Logo.targetsize-${size}_altform-unplated.png"
}
New-Icon 300 300 1 (Join-Path (Resolve-Path "$PSScriptRoot\..\store") 'store-logo-300.png')
# An .ico file is a small header followed by the PNGs.
$sizes = 16, 24, 32, 48, 256
$pngs = $sizes | ForEach-Object { , [System.IO.File]::ReadAllBytes("$out\Square44x44Logo.targetsize-$_.png") }
$w = [System.IO.BinaryWriter]::new([System.IO.File]::Create("$out\App.ico"))
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
  $w.Write([byte]($sizes[$i] % 256)); $w.Write([byte]($sizes[$i] % 256)); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32)
  $w.Write([uint32]$pngs[$i].Length); $w.Write([uint32]$offset); $offset += $pngs[$i].Length
}
foreach ($png in $pngs) { $w.Write($png) }
$w.Close()
