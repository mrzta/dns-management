# Draws the Store listing artwork in the app's colours.   pwsh tools/store-art.ps1
Add-Type -AssemblyName System.Drawing
$out = (Resolve-Path "$PSScriptRoot\..\store").Path
function New-Art([int]$Width, [int]$Height, [string]$Name) {
  $image = [System.Drawing.Bitmap]::new($Width, $Height); $g = [System.Drawing.Graphics]::FromImage($image)
  $g.SmoothingMode = 'AntiAlias'; $g.TextRenderingHint = 'AntiAliasGridFit'
  $all = [System.Drawing.Rectangle]::new(0, 0, $Width, $Height)
  $g.FillRectangle([System.Drawing.Drawing2D.LinearGradientBrush]::new($all, [System.Drawing.Color]::FromArgb(56, 182, 248), [System.Drawing.Color]::FromArgb(67, 56, 202), 60), $all)
  # The same three connected dots as the app icon.
  $s = $Width * 0.62; $x = ($Width - $s) / 2; $y = $Height * 0.42 - $s / 2
  $pen = [System.Drawing.Pen]::new([System.Drawing.Color]::White, $s * 0.08); $dots = @(@(0.5, 0.2), @(0.2, 0.75), @(0.8, 0.75)); $d = $s * 0.28
  foreach ($p in $dots[1..2]) { $g.DrawLine($pen, [float]($x + $s * 0.5), [float]($y + $s * 0.2), [float]($x + $s * $p[0]), [float]($y + $s * $p[1])) }
  foreach ($p in $dots) { $g.FillEllipse([System.Drawing.Brushes]::White, [float]($x + $s * $p[0] - $d / 2), [float]($y + $s * $p[1] - $d / 2), [float]$d, [float]$d) }
  $middle = [System.Drawing.StringFormat]::new(); $middle.Alignment = 'Center'
  $title = [System.Drawing.Font]::new('Segoe UI Semibold', $Width * 0.105, [System.Drawing.GraphicsUnit]::Pixel)
  $line = [System.Drawing.Font]::new('Segoe UI', $Width * 0.043, [System.Drawing.GraphicsUnit]::Pixel)
  $top = $y + $s * 0.98
  $g.DrawString('OpsDesk NS', $title, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new(0, $top, $Width, $Width * 0.16), $middle)
  $g.DrawString('Change DNS safely, with undo', $line, [System.Drawing.Brushes]::White, [System.Drawing.RectangleF]::new(0, $top + $Width * 0.15, $Width, $Width * 0.08), $middle)
  $image.Save("$out\$Name", [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $image.Dispose()
}
function New-Small([int]$Size) {
  $image = [System.Drawing.Bitmap]::new($Size, $Size); $g = [System.Drawing.Graphics]::FromImage($image); $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
  $from = [System.Drawing.Image]::FromFile("$out\store-logo-300.png"); $g.DrawImage($from, 0, 0, $Size, $Size); $from.Dispose()
  $image.Save("$out\store-logo-$Size.png", [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $image.Dispose()
}
New-Art 1440 2160 'poster-1440x2160.png'
New-Art 2160 2160 'box-2160x2160.png'
New-Small 150; New-Small 71
