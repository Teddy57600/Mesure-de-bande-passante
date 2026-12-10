# Vérifie l'exécutable Rust publié (rust\dist\MiniDebitRust.exe) en mode diagnostic : il tourne
# à côté du widget de l'utilisateur, sans instance unique, sans icône de notification, et
# n'écrit aucun réglage. Résultats dans resultats\rust :
#   controle-interne.json   câblage souris / clavier / accrochage, puis fenêtre des paramètres :
#                           enregistrer, annuler, saisies invalides (messages envoyés aux fenêtres)
#   widget-apres-parametres.png   widget après l'enregistrement fait par le contrôle interne
#   widget-demo*.png        captures sur données de démonstration, sans et avec le bandeau du survol
#   parametres-*.png        les six onglets de la fenêtre des paramètres (réglages par défaut)
#   consommation-*.png     fenêtre Consommation sur données de démonstration : 24 h, 7 j, 30 j, 90 j, thème sombre
#   consommation-format*.png, consommation-copie.png   la même fenêtre lisant une base jetable, ou la copie
#                           de la base réelle ; le fichier .txt voisin donne le nombre de mesures lues
#   reglages-sombre.json, widget-sombre.png, parametres-sombre-*.png   réglages d'essai relus par l'exécutable
#   smoke.json, widget-reel.png   mesure réelle de 32 s : carte, volumes, mémoire, processeur, IPv4 publique
#                           (smoke.json contient cette adresse : ne pas le diffuser)
#   reprise-format2.*, reprise-format1.*   reprise du graphique depuis une base jetable (créée par
#                           scripts\base-essai-rust.py) : rapport, capture du widget ; la base doit
#                           rester identique à l'octet près
#   reprise-controle.json   contrôle interne avec la base jetable : reprise au lancement, à l'allongement
#                           de la période, au changement de carte ; aucune après une remise à zéro
#   reglages-reprise.json   réglages de ces essais : période de 5 min
#   reprise-copie.*         avec -CopieBaseReelle seulement : même essai sur une copie de la base
#                           réelle de la version C#, faite par l'API de sauvegarde SQLite, supprimée ensuite
# Sans -CopieBaseReelle, l'historique réel n'est jamais ouvert : un diagnostic ne lit que la base
# donnée par --history-db.
# L'instance unique se vérifie à part : scripts\verifier-instance-unique.ps1 -Exe rust\dist\MiniDebitRust.exe
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\rust\dist\MiniDebitRust.exe'),
    [switch]$SansMesure,
    [switch]$CopieBaseReelle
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

# Fenêtre Consommation, seule, sur données de démonstration : une capture par période.
foreach ($view in 'day', 'week', 'month', 'quarter') {
    $image = "$results\consommation-$view.png"
    Remove-Item $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--capture-usage', "`"$image`"", '--usage-view', $view) 20
    Test-Capture $image
}
"Consommation : 4 périodes capturées dans $results\consommation-*.png"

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
        @('--capture-usage', 'consommation-sombre.png'),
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
    # IPv4 publique : demandée à ipify pendant la mesure. L'adresse reste dans smoke.json, jamais affichée ici.
    if ($null -eq $smoke.ExternalIpv4 -and $null -eq $smoke.ExternalIpv4Error) { throw 'IPv4 publique : ni adresse ni erreur après 32 s.' }
    if ($smoke.ExternalIpv4) {
        if ($smoke.ExternalIpv4 -notmatch '^\d{1,3}(\.\d{1,3}){3}$') { throw 'IPv4 publique : réponse mal formée.' }
        'IPv4 publique : obtenue (non affichée ; elle est dans smoke.json, à ne pas diffuser).'
    } else { "IPv4 publique : non obtenue — $($smoke.ExternalIpv4Error)" }
}

# L'exécutable ne contient aucune instruction SQL d'écriture : seulement la requête de lecture.
$binary = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($program))
if (-not $binary.Contains('SELECT timestamp_utc_ms')) { throw "Requête de lecture introuvable dans l'exécutable." }
$writes = @('INSERT ', 'UPDATE ', 'DELETE ', 'CREATE TABLE', 'CREATE INDEX', 'CREATE VIEW', 'DROP ', 'VACUUM', 'ALTER ', 'journal_mode') |
    Where-Object { $binary.Contains($_) }
if ($writes.Count -gt 0) { throw "Instruction d'écriture SQL dans l'exécutable : $($writes -join ', ')" }
"Exécutable : aucune instruction SQL d'écriture, seulement la requête de lecture."

# Reprise du graphique : l'exécutable lit une base donnée par --history-db, sans la modifier.
function Get-FolderState([string]$Folder) {
    Get-ChildItem $Folder | Sort-Object Name | ForEach-Object { "$($_.Name)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)|$((Get-FileHash $_.FullName).Hash)" }
}
# Fenêtre Consommation lisant une base : renvoie le nombre de mesures lues sur la période.
function Test-Usage([string]$Name, [string]$Database, [string]$View) {
    $folder = Split-Path $Database
    $before = Get-FolderState $folder
    $image = "$results\$Name.png"
    Remove-Item $image, "$image.txt" -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--capture-usage', "`"$image`"", '--usage-view', $View, '--history-db', "`"$Database`"") 25
    Test-Capture $image
    if (Compare-Object $before @(Get-FolderState $folder)) { throw "$Name : la base ou son dossier a changé pendant la lecture." }
    $note = Get-Content "$image.txt" -Raw
    if ($note -notmatch ', (\d+) samples, .* error: none') { throw "$Name : lecture en échec ($note)." }
    [int]$Matches[1]
}
function Test-Restore([string]$Name, [string]$Database, [int]$Expected) {
    $folder = Split-Path $Database
    $before = Get-FolderState $folder
    $report = "$results\$Name.json"; $image = "$results\$Name.png"
    Remove-Item $report, $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--smoke-report', "`"$report`"", '--capture', "`"$image`"", '--history-db', "`"$Database`"",
        '--diagnostic-settings', "`"$period`"") 50
    Test-Capture $image
    $after = Get-FolderState $folder
    if (Compare-Object $before $after) { throw "$Name : la base ou son dossier a changé pendant la lecture." }
    $read = Get-Content $report -Raw | ConvertFrom-Json
    if (-not $read.HistoryRead) { throw "$Name : l'historique n'a pas été lu." }
    if ($Expected -ge 0 -and $read.RestoredSamples -ne $Expected) { throw "$Name : $($read.RestoredSamples) mesures reprises au lieu de $Expected." }
    "$Name : $($read.RestoredSamples) mesures reprises, base inchangée (taille, date, SHA-256) ; capture $image"
    $read.RestoredSamples
}
# La base d'essai couvre 280 s : la période affichée est portée à 5 min pour la reprendre en entier.
$period = "$results\reglages-reprise.json"
@{ ConfigurationVersion = 1; HistorySeconds = 300 } | ConvertTo-Json | Set-Content $period -Encoding utf8
$python = (Get-Command python).Source
$maker = Join-Path $PSScriptRoot 'base-essai-rust.py'
$cards = ([Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces() | ForEach-Object Id) -join ','
$work = Join-Path ([IO.Path]::GetTempPath()) "minidebit-rust-reprise-$PID"
try {
    foreach ($format in 2, 1) {
        $folder = "$work\format$format"
        New-Item -ItemType Directory -Path $folder -Force | Out-Null
        $database = "$folder\traffic.sqlite"
        $rows = [int](& $python -I $maker creer $database --cartes $cards --format $format)
        if ($LASTEXITCODE -or $rows -le 0) { throw "Base d'essai au format $format non créée." }
        Test-Restore "reprise-format$format" $database $rows | Select-Object -First 1
        # Consommation sur la même base : toutes les cartes sont additionnées, carte étrangère comprise.
        $read = Test-Usage "consommation-format$format" $database 'day'
        $expected = $rows * @($cards -split ',').Count + 276
        if ($read -ne $expected) { throw "consommation-format$format : $read mesures lues au lieu de $expected." }
        "consommation-format$format : $read mesures lues sur 24 h, base inchangée ; capture $results\consommation-format$format.png"
        if ($format -eq 2) {
            # Contrôle interne avec cette base : reprise au lancement, à l'allongement de la période, au
            # changement de carte ; pas de reprise sans changement ni après une remise à zéro.
            $state = Get-FolderState $folder
            Invoke-Diagnostic @('--self-check', "`"$results\reprise-controle.json`"", '--history-db', "`"$database`"",
                '--diagnostic-settings', "`"$period`"") 25
            $check = Get-Content "$results\reprise-controle.json" -Raw | ConvertFrom-Json
            $failed = @($check.PSObject.Properties | Where-Object { -not $_.Value } | ForEach-Object Name)
            if ($failed.Count -gt 0 -or $null -eq $check.RestoredOnLongerPeriod) { throw "Contrôle de la reprise en échec : $($failed -join ', ')" }
            if (Compare-Object $state (Get-FolderState $folder)) { throw 'Contrôle de la reprise : la base ou son dossier a changé.' }
            "Contrôle de la reprise : $(@($check.PSObject.Properties).Count - 1) points vérifiés, dont 7 propres à la reprise ; Consommation y lit la base ; base inchangée."
        }
    }
    # Sans base donnée, un diagnostic ne lit aucun historique.
    if (-not $SansMesure -and ($smoke.HistoryRead -or $smoke.RestoredSamples -ne 0)) { throw 'Un diagnostic sans --history-db a lu un historique.' }
    # Base absente : le widget démarre sans reprise et ne crée aucun fichier.
    $empty = "$work\absente"
    New-Item -ItemType Directory -Path $empty -Force | Out-Null
    Invoke-Diagnostic @('--capture', "`"$results\reprise-absente.png`"", '--history-db', "`"$empty\traffic.sqlite`"") 25
    if (Get-ChildItem $empty) { throw 'Une base absente a été créée.' }
    Invoke-Diagnostic @('--capture-usage', "`"$results\consommation-absente.png`"", '--history-db', "`"$empty\traffic.sqlite`"") 25
    if (Get-ChildItem $empty) { throw 'Une base absente a été créée par la fenêtre Consommation.' }
    'Base absente : démarrage sans reprise, fenêtre Consommation vide, aucun fichier créé.'
    if ($CopieBaseReelle) {
        $folder = "$work\copie"
        New-Item -ItemType Directory -Path $folder -Force | Out-Null
        & $python -I $maker copier "$folder\traffic.sqlite" | Out-Null
        if ($LASTEXITCODE) { throw 'Copie de la base réelle impossible.' }
        Test-Restore 'reprise-copie' "$folder\traffic.sqlite" -1 | Select-Object -First 1
        $read = Test-Usage 'consommation-copie' "$folder\traffic.sqlite" 'month'
        "consommation-copie : $read mesures lues sur 30 j ($((Get-Content "$results\consommation-copie.png.txt" -Raw) -replace '^.*samples, ', '')), copie inchangée."
    }
}
finally { Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue }
'Vérification de la version Rust : réussie.'
