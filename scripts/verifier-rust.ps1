# Vérifie l'exécutable Rust publié (rust\dist\MiniDebitRust.exe) en mode diagnostic : il tourne
# à côté du widget de l'utilisateur, sans instance unique, sans icône de notification, et
# n'écrit aucun réglage. Résultats dans resultats\rust :
#   controle-interne.json   câblage souris / clavier / accrochage (messages envoyés à la fenêtre)
#   widget-demo*.png        captures sur données de démonstration, sans et avec le bandeau du survol
#   smoke.json, widget-reel.png   mesure réelle de 32 s : carte, volumes, mémoire, processeur
# L'instance unique se vérifie à part : scripts\verifier-instance-unique.ps1 -Exe rust\dist\MiniDebitRust.exe
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\rust\dist\MiniDebitRust.exe'),
    [switch]$SansMesure
)
$ErrorActionPreference = 'Stop'
$program = (Resolve-Path $Exe).Path
$results = Join-Path $PSScriptRoot '..\resultats\rust'
New-Item -ItemType Directory -Path $results -Force | Out-Null
$results = (Resolve-Path $results).Path

function Invoke-Diagnostic([string[]]$Arguments, [int]$Seconds) {
    $process = Start-Process $program -ArgumentList $Arguments -PassThru
    if (-not $process.WaitForExit($Seconds * 1000)) { $process.Kill(); throw "Diagnostic non terminé après $Seconds s." }
    if ($process.ExitCode -ne 0) { throw "Diagnostic en échec (code $($process.ExitCode))." }
}

Invoke-Diagnostic @('--self-check', "`"$results\controle-interne.json`"", '--capture', "`"$results\widget-demo.png`"",
    '--capture-hover', "`"$results\widget-demo-survol.png`"", '--demo-chart') 25
$check = Get-Content "$results\controle-interne.json" -Raw | ConvertFrom-Json
$failed = @($check.PSObject.Properties | Where-Object { -not $_.Value } | ForEach-Object Name)
if ($failed.Count -gt 0) { throw "Contrôle interne en échec : $($failed -join ', ')" }
"Contrôle interne : $(@($check.PSObject.Properties).Count - 1) points vérifiés."
"Captures : $results\widget-demo.png, $results\widget-demo-survol.png"

if (-not $SansMesure) {
    Invoke-Diagnostic @('--smoke-report', "`"$results\smoke.json`"", '--capture', "`"$results\widget-reel.png`"") 50
    $smoke = Get-Content "$results\smoke.json" -Raw | ConvertFrom-Json
    if ($smoke.SampleCount -lt 25) { throw "Trop peu de relevés : $($smoke.SampleCount)." }
    "Mesure réelle : version {0}, carte « {1} », {2} relevés, mémoire privée {3:N1} Mio, mémoire de travail {4:N1} Mio, processeur {5:N2} % d'un cœur." -f `
        $smoke.Version, $smoke.Adapter, $smoke.SampleCount, $smoke.PrivateMiB, $smoke.WorkingSetMiB, $smoke.CpuPercentOneCore
}
'Vérification de la version Rust : réussie.'
