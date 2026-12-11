# Vérifie l'exécutable publié (dist\MiniDebit.exe) en mode diagnostic : il tourne
# à côté du widget de l'utilisateur, sans instance unique, sans icône de notification, n'écrit
# aucun réglage et n'ouvre jamais la base réelle : seulement les bases données par --history-db. Résultats dans resultats\rust :
#   controle-interne.json   câblage souris / clavier / accrochage, puis fenêtre des paramètres :
#                           enregistrer, annuler, saisies invalides (messages envoyés aux fenêtres)
#   widget-apres-parametres.png   widget après l'enregistrement fait par le contrôle interne
#   widget-demo*.png        captures sur données de démonstration, sans et avec le bandeau du survol
#   reglages-reduit.json, widget-reduit*.png   affichage réduit (bandeau des débits seul), sans et avec survol
#   parametres-*.png        les sept onglets de la fenêtre des paramètres (réglages par défaut)
#   consommation-*.png     fenêtre Consommation sur données de démonstration : 24 h, 7 j, 30 j, 90 j, 12 mois, thème sombre
#   consommation-format*.png, consommation-copie.png   la même fenêtre lisant une base jetable, ou la copie
#                           de la base réelle ; le fichier .txt voisin donne le nombre de mesures lues
#   reglages-sombre.json, widget-sombre.png, parametres-sombre-*.png   réglages d'essai relus par l'exécutable
#   smoke.json, widget-reel.png   mesure réelle de 32 s : carte, volumes, mémoire, processeur, IPv4 publique
#                           (smoke.json contient cette adresse : ne pas le diffuser)
#   consommation-format*.png   fenêtre Consommation lisant une base jetable (créée par
#                           scripts\base-essai-rust.py) : lecture pure, base identique à l'octet près
#   reprise-format2.*, reprise-format1.*   widget lancé 32 s sur cette base : reprise du graphique,
#                           conversion du format 1, enregistrement ; les mesures déjà présentes
#                           doivent rester intactes
#   reprise-controle.json   contrôle interne avec la base jetable : reprise au lancement, à l'allongement
#                           de la période, au changement de carte ; aucune après une remise à zéro
#   ecriture-nouvelle.json  base créée par le widget lancé 32 s sur un dossier vide
#   reglages-reprise.json   réglages de ces essais : période de 5 min
#   consommation-copie.*, reprise-copie.*   avec -CopieBaseReelle seulement : mêmes essais sur une copie
#                           de la base réelle, faite par l'API de sauvegarde SQLite, supprimée ensuite
#   consommation-copie-avant.*, consommation-copie-apres.*   la vue 90 j de cette copie, avant puis après
#                           le passage du widget (qui y crée les totaux par heure) : mêmes totaux jour par jour
# Chaque capture de Consommation sur une base a deux voisins : .txt (nombre de mesures lues) et .csv
# (totaux barre par barre). Après chaque essai qui écrit, les totaux par heure sont contrôlés contre les mesures.
# Sans -CopieBaseReelle, l'historique réel n'est jamais ouvert.
# L'instance unique se vérifie à part, sur un dossier de données d'essai :
#   scripts\verifier-instance-unique.ps1 -DataDir <dossier jetable>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\dist\MiniDebit.exe'),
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
    '--capture-settings' = 'general'; '--capture-display-settings' = 'affichage'; '--capture-graph-settings' = 'graphique'; '--capture-rate-settings' = 'debits'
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
foreach ($view in 'day', 'week', 'month', 'quarter', 'year') {
    $image = "$results\consommation-$view.png"
    Remove-Item $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--capture-usage', "`"$image`"", '--usage-view', $view) 20
    Test-Capture $image
}
"Consommation : 5 périodes capturées dans $results\consommation-*.png"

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

# Affichage réduit, avec les valeurs du profil livré : la fenêtre n'a que la hauteur du bandeau des débits.
$reduced = "$results\reglages-reduit.json"
@{
    ConfigurationVersion = 2; Reduced = $true; Width = 322; Height = 174; HistorySeconds = 180; OpacityPercent = 90
    Rates = @{ Compact = $true; FontSizePixels = 16; Style = 1; SmoothingLevel = 1 }
    Frame = @{ Enabled = $true; ColorHex = '#DFE8F2'; WidthPixels = 1 }
} | ConvertTo-Json -Depth 4 | Set-Content $reduced -Encoding utf8
Remove-Item "$results\widget-reduit.png", "$results\widget-reduit-survol.png" -ErrorAction SilentlyContinue
Invoke-Diagnostic @('--capture', "`"$results\widget-reduit.png`"", '--capture-hover', "`"$results\widget-reduit-survol.png`"", '--demo-chart',
    '--diagnostic-settings', "`"$reduced`"") 25
Add-Type -AssemblyName System.Drawing
foreach ($name in 'widget-reduit.png', 'widget-reduit-survol.png') {
    if (-not (Test-Path "$results\$name")) { throw "Capture absente : $name" }
    $image = [System.Drawing.Image]::FromFile("$results\$name")
    $size = "$($image.Width) x $($image.Height)"; $flat = $image.Height * 4 -lt $image.Width; $image.Dispose()
    if (-not $flat) { throw "Affichage réduit : $name mesure $size, le graphique est encore là." }
}
"Affichage réduit : $results\widget-reduit.png ($size)"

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

# Historique : l'exécutable lit et écrit la base donnée par --history-db, jamais la base réelle.
function Get-FolderState([string]$Folder) {
    Get-ChildItem $Folder | Sort-Object Name | ForEach-Object { "$($_.Name)|$($_.Length)|$($_.LastWriteTimeUtc.Ticks)|$((Get-FileHash $_.FullName).Hash)" }
}
# Empreinte des mesures d'une base : nombre, plus grand identifiant, SHA-256, format, sessions.
function Get-Rows([string]$Database, [long]$UpTo = [long]::MaxValue / 4, [long]$Since = 0) {
    $parts = (& $python -I $maker etat $Database --jusqua $UpTo --depuis $Since) -split ' '
    if ($LASTEXITCODE -or $parts.Count -ne 5) { throw "Base illisible : $Database" }
    [pscustomobject]@{ Count = [long]$parts[0]; MaxId = [long]$parts[1]; Hash = $parts[2]; Format = [int]$parts[3]; Sessions = [int]$parts[4] }
}
# Après un essai qui écrit : les mesures déjà présentes n'ont été ni perdues ni modifiées.
function Assert-RowsKept([string]$Name, [string]$Database, $Before, [long]$Since = 0) {
    $kept = Get-Rows $Database $Before.MaxId $Since
    if ($kept.Count -ne $Before.Count -or $kept.Hash -ne $Before.Hash) { throw "$Name : des mesures existantes ont été perdues ou modifiées ($($kept.Count) sur $($Before.Count))." }
    (Get-Rows $Database).Count - (Get-Rows $Database $Before.MaxId).Count
}
# Totaux par heure (version 2.2.0) : chaque heure mesurée a son total, égal à la somme de ses mesures.
function Assert-Hourly([string]$Name, [string]$Database) {
    $parts = (& $python -I $maker horaire $Database) -split ' '
    if ($LASTEXITCODE -or $parts.Count -ne 2 -or [int]$parts[1] -lt 1) { throw "$Name : totaux par heure absents ou différents des mesures." }
    [int]$parts[1]
}
# Deux lectures de Consommation de la même base : les barres terminées avant la première lecture ont
# les mêmes totaux ; celles qui la contiennent n'ont pu que grandir. Renvoie le nombre de barres comparées qui ont des mesures.
function Compare-Usage([string]$Before, [string]$After, [DateTimeOffset]$ReadAt) {
    $later = @{}
    Import-Csv "$results\$After.png.csv" -Delimiter ';' | ForEach-Object { $later[$_.debut] = $_ }
    $compared = 0
    foreach ($row in Import-Csv "$results\$Before.png.csv" -Delimiter ';') {
        $other = $later[$row.debut]
        if (-not $other) { continue }
        if ([DateTimeOffset]::Parse($row.fin, [cultureinfo]::InvariantCulture) -gt $ReadAt) {
            if ([long]$other.mesures -lt [long]$row.mesures) { throw "Consommation : la barre $($row.debut) a perdu des mesures." }
            continue
        }
        foreach ($column in 'reception_octets', 'envoi_octets', 'pic_reception_octets_par_seconde', 'pic_envoi_octets_par_seconde', 'mesures') {
            if ($row.$column -ne $other.$column) { throw "Consommation : $column de la barre $($row.debut) vaut $($other.$column) après, $($row.$column) avant." }
        }
        $gap = [double]::Parse($row.duree_mesuree_secondes, [cultureinfo]::InvariantCulture) - [double]::Parse($other.duree_mesuree_secondes, [cultureinfo]::InvariantCulture)
        if ([math]::Abs($gap) -gt 0.01) { throw "Consommation : durée mesurée de la barre $($row.debut) différente." }
        if ([long]$row.mesures -gt 0) { $compared++ }
    }
    $compared
}
# Fenêtre Consommation lisant une base, seule : lecture pure, le dossier doit rester identique à l'octet.
function Test-Usage([string]$Name, [string]$Database, [string]$View) {
    $folder = Split-Path $Database
    $before = Get-FolderState $folder
    $image = "$results\$Name.png"
    Remove-Item $image, "$image.txt", "$image.csv" -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--capture-usage', "`"$image`"", '--usage-view', $View, '--history-db', "`"$Database`"") 25
    Test-Capture $image
    if (Compare-Object $before @(Get-FolderState $folder)) { throw "$Name : la base ou son dossier a changé pendant la lecture." }
    $note = Get-Content "$image.txt" -Raw
    if ($note -notmatch ', (\d+) samples, .* error: none') { throw "$Name : lecture en échec ($note)." }
    [int]$Matches[1]
}
# Widget lancé 32 s sur une base : reprise du graphique au lancement, puis enregistrement des mesures.
function Test-Restore([string]$Name, [string]$Database, [int]$Expected, [long]$Since = 0) {
    $before = Get-Rows $Database ([long]::MaxValue / 4) $Since
    $report = "$results\$Name.json"; $image = "$results\$Name.png"
    Remove-Item $report, $image -ErrorAction SilentlyContinue
    Invoke-Diagnostic @('--smoke-report', "`"$report`"", '--capture', "`"$image`"", '--history-db', "`"$Database`"",
        '--diagnostic-settings', "`"$period`"") 50
    Test-Capture $image
    $read = Get-Content $report -Raw | ConvertFrom-Json
    if (-not $read.HistoryRead) { throw "$Name : l'historique n'a pas été lu." }
    if ($Expected -ge 0 -and $read.RestoredSamples -ne $Expected) { throw "$Name : $($read.RestoredSamples) mesures reprises au lieu de $Expected." }
    if ($read.StorageStatus -notmatch 'mesures enregistrées' -or $read.DroppedSamples -ne 0) { throw "$Name : enregistrement en échec ($($read.StorageStatus))." }
    $added = Assert-RowsKept $Name $Database $before $Since
    # Une mesure par seconde pendant 32 s ; la première, sans durée, n'est pas enregistrée.
    if ($added -lt 25 -or $added -gt 40) { throw "$Name : $added mesures ajoutées au lieu d'une trentaine." }
    if ((Get-Rows $Database).Format -ne 2) { throw "$Name : la base n'est pas au format 2 après l'essai." }
    $hours = Assert-Hourly $Name $Database
    "$Name : $($read.RestoredSamples) mesures reprises, $added enregistrées, $($before.Count) mesures existantes intactes, totaux par heure exacts ($hours heures) ; capture $image"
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
        # Consommation d'abord, en lecture pure : toutes les cartes sont additionnées, carte étrangère comprise.
        $read = Test-Usage "consommation-format$format" $database 'day'
        $expected = $rows * @($cards -split ',').Count + 276
        if ($read -ne $expected) { throw "consommation-format$format : $read mesures lues au lieu de $expected." }
        "consommation-format$format : $read mesures lues sur 24 h, base inchangée à l'octet ; capture $results\consommation-format$format.png"
        # Puis le widget : il reprend le graphique, convertit la base au format 2 s'il le faut, et enregistre.
        Test-Restore "reprise-format$format" $database $rows
        if ($format -eq 2) {
            # Contrôle interne avec cette base : reprise au lancement, à l'allongement de la période, au
            # changement de carte ; pas de reprise sans changement ni après une remise à zéro.
            $before = Get-Rows $database
            Invoke-Diagnostic @('--self-check', "`"$results\reprise-controle.json`"", '--history-db', "`"$database`"",
                '--diagnostic-settings', "`"$period`"") 25
            $check = Get-Content "$results\reprise-controle.json" -Raw | ConvertFrom-Json
            $failed = @($check.PSObject.Properties | Where-Object { -not $_.Value } | ForEach-Object Name)
            if ($failed.Count -gt 0 -or $null -eq $check.RestoredOnLongerPeriod) { throw "Contrôle de la reprise en échec : $($failed -join ', ')" }
            Assert-RowsKept 'Contrôle de la reprise' $database $before | Out-Null
            Assert-Hourly 'Contrôle de la reprise' $database | Out-Null
            "Contrôle de la reprise : $(@($check.PSObject.Properties).Count - 1) points vérifiés, dont 7 propres à la reprise ; mesures existantes intactes."
        }
    }
    # Sans base donnée, un diagnostic ne lit ni n'enregistre aucun historique.
    if (-not $SansMesure -and ($smoke.HistoryRead -or $smoke.RestoredSamples -ne 0 -or $smoke.StoredSamples -ne 0)) { throw 'Un diagnostic sans --history-db a utilisé un historique.' }
    # Base absente : Consommation ne crée rien ; le widget, lui, crée la base et y enregistre.
    $new = "$work\nouvelle"
    New-Item -ItemType Directory -Path $new -Force | Out-Null
    Invoke-Diagnostic @('--capture-usage', "`"$results\consommation-absente.png`"", '--history-db', "`"$new\traffic.sqlite`"") 25
    if (Get-ChildItem $new) { throw 'Une base absente a été créée par la fenêtre Consommation.' }
    $report = "$results\ecriture-nouvelle.json"
    Invoke-Diagnostic @('--smoke-report', "`"$report`"", '--history-db', "`"$new\traffic.sqlite`"") 50
    $written = Get-Rows "$new\traffic.sqlite"
    if ($written.Count -lt 25 -or $written.Format -ne 2 -or $written.Sessions -ne 1) { throw "Base neuve : $($written.Count) mesures, format $($written.Format)." }
    Assert-Hourly 'Base neuve' "$new\traffic.sqlite" | Out-Null
    "Base neuve : créée au format 2, $($written.Count) mesures enregistrées en 32 s (une session), totaux par heure exacts."
    if ($CopieBaseReelle) {
        $folder = "$work\copie"
        New-Item -ItemType Directory -Path $folder -Force | Out-Null
        & $python -I $maker copier "$folder\traffic.sqlite" | Out-Null
        if ($LASTEXITCODE) { throw 'Copie de la base réelle impossible.' }
        $read = Test-Usage 'consommation-copie' "$folder\traffic.sqlite" 'month'
        "consommation-copie : $read mesures lues sur 30 j ($((Get-Content "$results\consommation-copie.png.txt" -Raw) -replace '^.*samples, ', '')), copie inchangée à l'octet."
        # Totaux jour par jour sur 90 j, avant que le widget n'écrive dans la copie.
        $readAt = [DateTimeOffset]::UtcNow
        Test-Usage 'consommation-copie-avant' "$folder\traffic.sqlite" 'quarter' | Out-Null
        # Le widget écrit dans la copie : sa purge retire ce qui dépasse 7 jours, d'où la comparaison
        # limitée aux mesures de moins de 6 jours.
        $since = [DateTimeOffset]::UtcNow.AddDays(-6).ToUnixTimeMilliseconds()
        Test-Restore 'reprise-copie' "$folder\traffic.sqlite" -1 $since
        # Après : les jours passés sont lus dans les totaux par heure, et doivent donner les mêmes volumes.
        Test-Usage 'consommation-copie-apres' "$folder\traffic.sqlite" 'quarter' | Out-Null
        $days = Compare-Usage 'consommation-copie-avant' 'consommation-copie-apres' $readAt
        if ($days -lt 1) { throw 'Consommation de la copie : aucun jour à comparer.' }
        "consommation-copie : totaux identiques avant et après la création des totaux par heure, sur $days jours terminés avec mesures."
    }
}
finally { Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue }
'Vérification de MiniDébit : réussie.'
