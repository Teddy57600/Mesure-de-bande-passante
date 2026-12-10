# Vérifie l'exécutable Rust publié (rust\dist\MiniDebitRust.exe) en mode diagnostic : il tourne
# à côté du widget de l'utilisateur, sans instance unique, sans icône de notification, et
# n'écrit aucun réglage. Résultats dans resultats\rust :
#   controle-interne.json   câblage souris / clavier / accrochage, puis fenêtre des paramètres :
#                           enregistrer, annuler, saisies invalides (messages envoyés aux fenêtres)
#   widget-apres-parametres.png   widget après l'enregistrement fait par le contrôle interne
#   widget-demo*.png        captures sur données de démonstration, sans et avec le bandeau du survol
#   parametres-*.png        les six onglets de la fenêtre des paramètres (réglages par défaut)
#   reglages-sombre.json, widget-sombre.png, parametres-sombre-*.png   réglages d'essai relus par l'exécutable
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
"Widget après enregistrement des paramètres : $results\widget-apres-parametres.png"

# Fenêtre des paramètres, seule : une capture par onglet.
$tabs = [ordered]@{
    '--capture-settings' = 'general'; '--capture-graph-settings' = 'graphique'; '--capture-rate-settings' = 'debits'
    '--capture-history-settings' = 'historique'; '--capture-frame-settings' = 'cadre'; '--capture-max-settings' = 'texte-max'
}
function Test-Capture([string]$Path) {
    if (-not (Test-Path $Path) -or (Get-Item $Path).Length -lt 5000) { throw "Capture absente ou vide : $Path" }
}
foreach ($option in $tabs.Keys) {
    $image = "$results\parametres-$($tabs[$option]).png"
    Remove-Item $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic @($option, "`"$image`"") 20
    Test-Capture $image
}
"Paramètres : $($tabs.Count) onglets capturés dans $results\parametres-*.png"

# Réglages d'essai (thème sombre, couleurs, cadre épais en tirets, bits/s) : le widget et la fenêtre
# des paramètres doivent les montrer. Le fichier reste dans resultats ; rien d'autre n'est écrit.
$dark = "$results\reglages-sombre.json"
@{
    Dark = $true; Bits = $true; OpacityPercent = 80
    Graph = @{ DownColor = '#35D07F'; UpColor = '#E0529C'; LineWidth = 2.2; GridStyle = 0; FillOpacityPercent = 30; MarginPixels = 6
        MaximumText = @{ FontFamily = 'Consolas'; FontSizePixels = 12; Style = 0; ColorHex = '#FFD24A' } }
    Rates = @{ BackgroundColor = '#101820'; FontFamily = 'Consolas'; FontSizePixels = 16; Style = 0; SmoothingLevel = 3 }
    Frame = @{ Enabled = $true; ColorHex = '#FFD24A'; WidthPixels = 3; Style = 2 }
} | ConvertTo-Json -Depth 4 | Set-Content $dark -Encoding utf8
foreach ($capture in @(
        @('--capture', 'widget-sombre.png', '--demo-chart'),
        @('--capture-graph-settings', 'parametres-sombre-graphique.png'),
        @('--capture-rate-settings', 'parametres-sombre-debits.png'),
        @('--capture-frame-settings', 'parametres-sombre-cadre.png'),
        @('--capture-max-settings', 'parametres-sombre-texte-max.png'))) {
    $image = "$results\$($capture[1])"
    Remove-Item $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic (@($capture[0], "`"$image`"", '--diagnostic-settings', "`"$dark`"") + @($capture | Select-Object -Skip 2)) 25
    Test-Capture $image
}
"Réglages d'essai : $results\widget-sombre.png et parametres-sombre-*.png"

if (-not $SansMesure) {
    Invoke-Diagnostic @('--smoke-report', "`"$results\smoke.json`"", '--capture', "`"$results\widget-reel.png`"") 50
    $smoke = Get-Content "$results\smoke.json" -Raw | ConvertFrom-Json
    if ($smoke.SampleCount -lt 25) { throw "Trop peu de relevés : $($smoke.SampleCount)." }
    "Mesure réelle : version {0}, carte « {1} », {2} relevés, mémoire privée {3:N1} Mio, mémoire de travail {4:N1} Mio, processeur {5:N2} % d'un cœur." -f `
        $smoke.Version, $smoke.Adapter, $smoke.SampleCount, $smoke.PrivateMiB, $smoke.WorkingSetMiB, $smoke.CpuPercentOneCore
}
'Vérification de la version Rust : réussie.'
