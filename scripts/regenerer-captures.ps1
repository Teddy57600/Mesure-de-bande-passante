# Regenerates the six settings captures of the README from the published executable,
# then replaces the real database path of the History capture with a neutral one.
# Run at 100 % display scaling, after build.ps1.
param([string]$Exe = (Join-Path $PSScriptRoot '..\dist\MiniDebit.exe'))
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path $Exe).Path
$docs = (Resolve-Path (Join-Path $PSScriptRoot '..\docs')).Path
$captures = [ordered]@{
    '--capture-settings' = 'settings.png'; '--capture-graph-settings' = 'settings-graph.png'
    '--capture-rate-settings' = 'settings-rates.png'; '--capture-history-settings' = 'settings-history.png'
    '--capture-frame-settings' = 'settings-frame.png'; '--capture-max-settings' = 'settings-max.png'
}
foreach ($option in $captures.Keys) {
    $target = Join-Path $docs $captures[$option]
    $process = Start-Process $Exe -ArgumentList $option, "`"$target`"" -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw "Capture $option failed (code $($process.ExitCode))." }
    "Captured $($captures[$option])"
}
& (Join-Path $PSScriptRoot 'neutraliser-chemin-capture.ps1')
# Usage window, with built-in sample data.
$usage = Join-Path $docs 'usage.png'
$process = Start-Process $Exe -ArgumentList '--capture-usage', "`"$usage`"", '--usage-view', 'month' -PassThru -Wait
if ($process.ExitCode -ne 0) { throw "Usage capture failed (code $($process.ExitCode))." }
'Captured usage.png'
