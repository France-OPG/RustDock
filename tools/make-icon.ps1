# Construit assets/rustdock.ico (plusieurs tailles, trames PNG) a partir du logo
# source assets/rustdock.png (logo officiel RustDock / France-OPG).
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$outDir = Join-Path $root 'assets'
$srcPath = Join-Path $outDir 'rustdock.png'
if (-not (Test-Path $srcPath)) {
    throw "Logo source introuvable : $srcPath"
}

$src = [System.Drawing.Image]::FromFile($srcPath)
try {
    function New-IconPng([int]$size) {
        $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.DrawImage($src, (New-Object System.Drawing.Rectangle 0, 0, $size, $size))
        $g.Dispose()
        $ms = New-Object System.IO.MemoryStream
        $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        return $ms.ToArray()
    }

    $sizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
    $frames = @()
    foreach ($sz in $sizes) { $frames += ,(New-IconPng $sz) }
} finally {
    $src.Dispose()
}

# ICO : en-tete + entrees + donnees PNG
$all = New-Object System.Collections.Generic.List[byte]
function Add-U16([System.Collections.Generic.List[byte]]$l, [int]$v) {
    $l.Add([byte]($v -band 0xFF)); $l.Add([byte](($v -shr 8) -band 0xFF))
}
function Add-U32([System.Collections.Generic.List[byte]]$l, [long]$v) {
    $l.Add([byte]($v -band 0xFF)); $l.Add([byte](($v -shr 8) -band 0xFF))
    $l.Add([byte](($v -shr 16) -band 0xFF)); $l.Add([byte](($v -shr 24) -band 0xFF))
}
Add-U16 $all 0       # reserved
Add-U16 $all 1       # type icon
Add-U16 $all $sizes.Count
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $sz = $sizes[$i]
    $b = if ($sz -ge 256) { 0 } else { $sz }
    $len = [int]$frames[$i].Length
    $all.Add([byte]$b); $all.Add([byte]$b)
    $all.Add([byte]0); $all.Add([byte]0)
    Add-U16 $all 1
    Add-U16 $all 32
    Add-U32 $all $len
    Add-U32 $all $offset
    $offset += $len
}
foreach ($f in $frames) {
    $bytes = [byte[]]($f | ForEach-Object { [byte]$_ })
    $all.AddRange($bytes)
}
[System.IO.File]::WriteAllBytes((Join-Path $outDir 'rustdock.ico'), $all.ToArray())
Get-ChildItem $outDir -Filter 'rustdock.*' | Select-Object Name, Length
