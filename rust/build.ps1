# Publie la version Rust de MiniDébit : un exécutable unique et autonome, rust\dist\MiniDebitRust.exe.
# Le dossier dist de la racine (version C#) n'est jamais touché.
param([switch]$Test)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $dist = Join-Path $PSScriptRoot 'dist'
    $published = Join-Path $dist 'MiniDebitRust.exe'
    # Un exécutable en cours d'utilisation ne peut pas être remplacé.
    $running = @(Get-Process MiniDebitRust -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $published })
    if ($running.Count -gt 0) { throw "MiniDebitRust tourne depuis $dist : le fermer avant de publier." }
    if ($Test) {
        cargo test
        if ($LASTEXITCODE) { throw 'Échec des tests.' }
    }
    cargo build --release
    if ($LASTEXITCODE) { throw 'Échec de la compilation.' }
    if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
    New-Item -ItemType Directory -Path $dist | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'target\release\MiniDebitRust.exe') $published
    Write-Host "Prêt : $published"
}
finally { Pop-Location }
