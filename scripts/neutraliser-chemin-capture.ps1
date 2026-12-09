# Replaces the real database path shown in docs\settings-history.png (it contains the
# Windows session name) with a neutral one. Run after regenerating that capture with
# `MiniDebit.exe --capture-history-settings`, at 100 % display scaling.
# The text is redrawn with the same GDI rendering as the application; the script first
# checks that it can reproduce the original pixels exactly, and stops otherwise.
param(
    [string]$Image = (Join-Path $PSScriptRoot '..\docs\settings-history.png'),
    [string]$NeutralUser = 'Utilisateur'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
$Image = (Resolve-Path $Image).Path
$realPath = Join-Path $env:LOCALAPPDATA 'MiniDebit\traffic.sqlite'
$neutralPath = $realPath.Replace("\$env:USERNAME\", "\$NeutralUser\")
if ($neutralPath -eq $realPath) { throw 'Session name not found in the database path.' }

# Inside of the read-only text box, and text origin, in the 576 x 729 capture.
$box = New-Object System.Drawing.Rectangle 50, 451, 472, 20
$origin = New-Object System.Drawing.Point 51, 452
$back = [System.Drawing.Color]::FromArgb(240, 240, 240)
$font = New-Object System.Drawing.Font 'Segoe UI', 9.5
$flags = [System.Windows.Forms.TextFormatFlags]'NoPadding, NoPrefix, SingleLine'

function New-Rendering([string]$text) {
    $bitmap = New-Object System.Drawing.Bitmap 576, 729
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.Clear($back)
    [System.Windows.Forms.TextRenderer]::DrawText($graphics, $text, $font, $origin, [System.Drawing.Color]::Black, $back, $flags)
    $graphics.Dispose()
    $bitmap
}
function Test-Box($a, $b) {
    for ($y = $box.Top; $y -lt $box.Bottom; $y++) { for ($x = $box.Left; $x -lt $box.Right; $x++) {
        if ($a.GetPixel($x, $y).ToArgb() -ne $b.GetPixel($x, $y).ToArgb()) { return $false } } }
    $true
}

$bytes = [System.IO.File]::ReadAllBytes($Image)
$source = New-Object System.Drawing.Bitmap (New-Object System.IO.MemoryStream (, $bytes))
if ($source.Width -ne 576 -or $source.Height -ne 729) { throw "Unexpected capture size $($source.Width) x $($source.Height)." }
$neutral = New-Rendering $neutralPath
if (Test-Box $source $neutral) { 'Already neutral: nothing to do.'; return }
$real = New-Rendering $realPath
if (-not (Test-Box $source $real)) { throw 'The capture does not show the expected path at the expected place: layout changed, nothing written.' }

$result = New-Object System.Drawing.Bitmap $source
$graphics = [System.Drawing.Graphics]::FromImage($result)
$graphics.DrawImage($neutral, $box, $box, [System.Drawing.GraphicsUnit]::Pixel)
$graphics.Dispose()
$result.Save($Image, [System.Drawing.Imaging.ImageFormat]::Png)
"Path replaced by $neutralPath in $Image"
