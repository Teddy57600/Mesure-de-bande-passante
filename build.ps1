# Publie MiniDébit : un exécutable unique et autonome, dist\MiniDebit.exe (rien d'autre dans dist).
# -Test lance d'abord les tests. MiniDébit ne doit pas tourner depuis dist : le fermer avant
# (scripts\fermer-minidebit.ps1), car un exécutable en cours d'utilisation ne peut pas être remplacé.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
$dist = Join-Path $PSScriptRoot 'dist'
$published = Join-Path $dist 'MiniDebit.exe'
$running = @(Get-Process MiniDebit -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $published })
if ($running.Count -gt 0) { throw "MiniDebit tourne depuis $dist : le fermer avant de publier (scripts\fermer-minidebit.ps1)." }
Push-Location (Join-Path $PSScriptRoot 'rust')
try {
    if ($Test) {
        cargo test
        if ($LASTEXITCODE) { throw 'Échec des tests.' }
    }
    cargo build --release
    if ($LASTEXITCODE) { throw 'Échec de la compilation.' }
}
finally { Pop-Location }
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Path $dist | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'rust\target\release\MiniDebit.exe') $published
Write-Host "Prêt : $published"
