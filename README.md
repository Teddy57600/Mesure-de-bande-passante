<div align="center">

<img src="docs/banner.svg" alt="MiniDébit — Votre réseau, en un coup d’œil." width="100%" />

<p><strong>Un widget discret pour suivre votre trafic réseau en temps réel.</strong><br />
Un graphique lisible, des valeurs stables et une apparence à votre mesure.</p>

<p>
<img src="https://img.shields.io/badge/version-1.2.8-0078FF?style=flat-square" alt="Version 1.2.8" />
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0F6CBD?style=flat-square" alt="Windows 10 et 11" />
<img src="https://img.shields.io/badge/.NET-10-512BD4?style=flat-square" alt=".NET 10" />
<img src="https://img.shields.io/badge/historique-SQLite-FF7909?style=flat-square" alt="Historique SQLite" />
</p>

<p><a href="#demarrage">Démarrer</a> · <a href="#utilisation">Utiliser</a> · <a href="#reglages">Personnaliser</a> · <a href="#historique">Historique</a> · <a href="#consommation">Consommation</a> · <a href="#developpement">Compiler</a> · <a href="#rust">Version Rust</a></p>

</div>

## 📚 Table des matières

- [À découvrir](#fonctionnalites)
- [Aperçu](#apercu)
- [Démarrage rapide](#demarrage)
- [Utilisation](#utilisation)
- [Réglages et apparence](#reglages)
- [Cadre de la fenêtre](#cadre)
- [Historique SQLite](#historique)
- [Consommation](#consommation)
- [Compiler et vérifier](#developpement)
- [Version Rust (en cours)](#rust)

<a id="fonctionnalites"></a>

## ✨ À découvrir

| | MiniDébit au quotidien |
|---|---|
| 📈 **Trafic en direct** | Courbes de réception et d’envoi, maximum et moyenne sur la période affichée. |
| 🫧 **Valeurs plus calmes** | Lissage adaptatif : stable sous 1 Mo/s, réactif au-dessus. |
| 🎨 **Votre apparence** | Couleurs, polices, grille, cadre, marges et bandeau compact. |
| 🪟 **Une présence discrète** | En-tête au survol, zone de notification et accrochage aux bords de l’écran. |
| 🗃️ **Des données conservées** | Chaque mesure enregistrée dans SQLite ; graphique retrouvé au lancement ; export CSV. |
| 📊 **Votre consommation** | Volumes par heure et par jour, totaux sur 7 et 30 jours, export CSV. |
| ⚙️ **Des réglages indépendants** | Fréquence des mesures, période du graphique et lissage configurés séparément. |

<a id="apercu"></a>

## 🖼️ Aperçu

Les captures suivantes utilisent des données de démonstration. Le widget réel affiche le trafic mesuré sur la carte sélectionnée.

![Widget en fonctionnement](docs/widget-modern.png)

Au survol :

![Widget survolé](docs/widget-modern-hover.png)

<a id="demarrage"></a>

## 🚀 Démarrage rapide

1. Ouvrir **Lancer.cmd** depuis le projet, ou **MiniDebit.exe** depuis le dossier `dist`.
2. Le widget apparaît directement ; choisir la carte réseau dans les paramètres si nécessaire.
3. Faire un clic droit ou un double-clic sur le widget pour le personnaliser.

Double-cliquer sur **Lancer.cmd**, ou sur **dist\MiniDebit.exe**. Cet exécutable unique suffit : il peut être copié seul sur un autre PC.

MiniDébit ne s’ouvre qu’en un seul exemplaire. Le relancer alors qu’il fonctionne déjà réaffiche le widget existant, même s’il était masqué dans la zone de notification.

Le widget s’affiche directement au démarrage lorsque **Général → Au lancement → Afficher le widget** est coché, comme dans la configuration par défaut. Décocher cette option permet un lancement masqué si souhaité. L’exécutable et la zone de notification utilisent la même icône MiniDébit, intégrée en neuf tailles de 16 à 256 px ; aucun fichier image externe n’est nécessaire pour lancer le programme. Le dessin est régénérable avec `tools\create-icon.ps1`.

L’application utilise **C# / WinForms et .NET 10 Desktop**. L’exécutable est autonome : il embarque le runtime .NET, qui n’a donc pas besoin d’être installé sur un PC Windows 10/11 64 bits (x64). Le SDK est nécessaire uniquement pour compiler. Aucun droit administrateur n’est demandé par MiniDébit. Le numéro de version figure dans le titre de la fenêtre des paramètres et dans les propriétés de l’exécutable.

<a id="utilisation"></a>

## 🖱️ Utilisation

- **Glisser la fenêtre** pour la déplacer ; tirer son coin inférieur droit pour la redimensionner.
- Pendant le déplacement, le widget **accroche aux quatre bords** à environ 8 px (adaptés à la mise à l’échelle Windows). Éloigner la souris du bord le détache, même en déplaçant lentement la souris. Le point de prise initial reste la référence pendant tout le déplacement. Le widget reste dans la zone utilisable du moniteur sous le pointeur, au-dessus d’une barre des tâches en bas ou à côté d’une barre latérale. Déplacer le pointeur sur un autre écran pour y faire passer le widget. **Général → Déplacement → Accrocher aux bords de l’écran**, activé par défaut, permet de désactiver ce comportement. La position est mémorisée à la fin du déplacement.
- Le **bandeau supérieur** (titre, carte réseau et boutons) apparaît uniquement lorsque la souris survole le widget. Hors survol, le graphique récupère cet espace ; les débits restent visibles en bas.
- **Roue dentée**, **double-clic** ou **clic droit → Paramètres** : configurer le widget.
- Si le widget est visible, les paramètres s’ouvrent à côté, avec un espace de 12 px adapté à l’échelle Windows. Le placement cherche une place libre à droite, à gauche, au-dessus ou au-dessous, puis sur les autres écrans, en respectant la barre des tâches. Si les dimensions des écrans ne permettent aucune disposition sans recouvrement, il minimise la surface recouverte.
- **−** ou **Échap** : masquer le widget dans la zone de notification près de l’horloge. Son icône peut se trouver dans le menu des icônes masquées de Windows.
- **Double-clic sur l’icône** : afficher le widget.
- **×** ou **Quitter** : arrêter l’application.
- **Clic droit** : ouvrir la [consommation](#consommation), activer le premier plan, remettre les compteurs à zéro ou exporter le graphique en CSV.
- Survoler le widget : consulter les volumes reçus/envoyés depuis le lancement ou la dernière remise à zéro.

La position, les dimensions et les paramètres sont mémorisés dans `%LOCALAPPDATA%\MiniDebit\settings.json`. Fermer l’application puis supprimer ce fichier pour retrouver les valeurs par défaut.

Les nouvelles installations utilisent le profil intégré `Bandwidth/Assets/default-settings.json`, repris des réglages du widget : format 322 × 174, thème clair, opacité 90 %, bandeau compact, police des débits 16 px, texte Max 11 px, période 3 minutes et mesures toutes les secondes. La carte est choisie automatiquement et la position est calculée pour le nouvel écran. Les réglages déjà enregistrés restent prioritaires. Le profil est inclus dans le programme, sans fichier supplémentaire à installer.

**Débits → Lissage des valeurs** propose Désactivé, Léger (par défaut), Modéré et Fort. Il stabilise uniquement les deux débits sous la courbe. Les mesures, SQLite, le graphique, Max, Moyenne et les informations de débit de la zone de notification restent réels. Sous **1 Mo/s (1 000 000 octets/s)**, les constantes de temps sont de 5, 8 et 12 secondes ; au-dessus, elles passent à 0,35, 0,5 et 0,75 seconde pour réagir rapidement. Réception et envoi sont traités séparément. Le retour depuis un débit élevé est également rapide. Le filtre suit la durée réellement écoulée, indépendamment de la fréquence des mesures et du choix octets/bits. Les petits débits ne sont plus accélérés par les variations relatives de plus de 50 %. Une interface indisponible remet les valeurs à zéro au prochain relevé ; la première mesure, un changement de carte et une remise à zéro repartent sans ancienne valeur résiduelle.

L’espace à gauche du graphique est calculé selon la largeur réelle des graduations, avec 3 px entre le texte et l’axe. Le réglage de marge reste applicable ; les graduations décimales et les unités en bits sont prises en compte.

Au survol, le nom de la carte peut afficher son **IPv4 publique entre parenthèses**, par exemple `Ethernet 2 (203.0.113.42)`. **Général → Adresse externe → Afficher l’IPv4 publique**, activé par défaut, permet d’activer ou de désactiver cette information. Désactiver masque immédiatement l’adresse et annule la recherche en cours ; aucune nouvelle requête n’est lancée.

La recherche HTTPS utilise le service [ipify](https://www.ipify.org), en arrière-plan, au lancement, lorsque la carte ou son IPv4 locale change, puis toutes les dix minutes. Le socket est lié à l’IPv4 locale et à l’interface Windows sélectionnée ; aucun proxy système ni basculement sur une autre carte n’est utilisé. Après un échec, le délai avant réessai est d’une minute, avec huit secondes maximum par tentative. L’IPv4 publique est celle observée par le service sur cette connexion : elle peut appartenir au routeur ou à une sortie VPN, et différer de l’IPv4 locale de la carte.

Si la carte est hors ligne, sans IPv4 ou sans accès à ce service, le nom reste affiché seul. Le mode cumul de plusieurs cartes ne présente pas une adresse publique unique. Les débits, le graphique et SQLite continuent de fonctionner indépendamment de la recherche ; l’adresse publique n’est pas enregistrée dans la base.

<a id="reglages"></a>

## 🎛️ Réglages et apparence

| Onglet | Ce que vous pouvez régler |
|---|---|
| **Général** | Carte réseau, actualisation, période, unités, thème, opacité, comportement de la fenêtre et lancement avec Windows. |
| **Graphique** | Couleurs, traits, remplissage, grille, marges et repères Max / Moyenne. |
| **Débits** | Police, couleurs, bandeau compact et lissage adaptatif. |
| **Historique** | Enregistrement SQLite et durée de conservation. |
| **Cadre** | Visibilité, couleur, épaisseur et style de la bordure. |
| **Texte Max** | Police des pastilles et couleur du texte du maximum. |

<details>
<summary><strong>Voir les captures et les détails des réglages</strong></summary>

![Paramètres](docs/settings.png)

L’onglet **Général** regroupe les paramètres de mesure et du widget. L’onglet **Graphique** permet de personnaliser les couleurs de réception, d’envoi, du fond et de la grille, l’épaisseur des courbes (0,5 à 6 px), leur style (continu, pointillé ou tirets), la présence et le style de la grille, ainsi que le remplissage et son opacité (0 à 100 %). « Auto (thème) » fait suivre au fond et à la grille le thème clair ou sombre.

![Apparence du graphique](docs/settings-graph.png)

**Graphique → Marge du graphique (px)** règle l’espace autour du graphique, de **0 à 20 px**, avec **1 px dans le profil livré** pour gagner de la surface d’affichage. Le réglage s’applique aux quatre côtés, avec ou sans survol, et l’aperçu réagit immédiatement. La marge s’ajoute à la place nécessaire aux axes et aux angles arrondis. À zéro, le cadre reste visible s’il est activé ; dans un petit widget, les marges verticales sont limitées si nécessaire pour conserver un graphique lisible. La valeur est mémorisée avec les autres paramètres et suit la mise à l’échelle Windows.

Le **maximum observé sur la période visible** apparaît dans une pastille au-dessus du graphique, avec une ligne horizontale en tirets. Sa couleur correspond à la courbe qui a produit ce pic. Réception et envoi sont comparés sans être additionnés. **Graphique → Repères de la période → Maximum** masque ou affiche la pastille et la ligne. Un maximum hors échelle reste lisible dans la pastille ; sa ligne est masquée.

La pastille **Moyenne** affiche le débit moyen total (réception + envoi), avec un repère horizontal bleu. Les deux moyennes séparées restent consultables dans l’infobulle. **Graphique → Repères de la période → Moyenne** masque ou affiche la pastille et le repère. Les pastilles occupent une bande dédiée au-dessus des courbes, sans les recouvrir.

Le calcul utilise uniquement les mesures de la période visible, pondérées par leur durée réelle, avec l’intervalle à cheval sur le début de période limité à sa partie visible. Au démarrage, il utilise la durée déjà mesurée, sans ajouter des zéros pour le passé absent. L’affichage suit les unités du widget et reste visible hors survol.

L’onglet **Texte Max** personnalise la police des pastilles (famille, taille, gras, italique, souligné et barré) et la couleur du maximum. **Couleur du pic** reprend la couleur de la courbe du maximum. L’aperçu reflète les changements ; le texte se réduit si nécessaire dans une petite fenêtre. Une police absente est remplacée par Segoe UI.

![Apparence du texte maximum](docs/settings-max.png)

L’aperçu réagit aux réglages avant leur enregistrement et utilise des données d’exemple. **Enregistrer** applique et mémorise les changements ; **Annuler** laisse l’apparence du widget intacte. **Rétablir l’apparence par défaut** ne remet à zéro que les réglages du graphique, après enregistrement.

L’onglet **Débits** configure le bandeau inférieur : couleur du fond, police (famille, taille et style) et couleur du texte des valeurs et des libellés Réception / Envoi. **Fond graphique**, activé par défaut, reprend automatiquement la couleur du graphique, y compris ses changements ultérieurs. **Auto (contraste)** reprend la couleur de chaque courbe pour les valeurs et une couleur lisible pour les libellés ; une couleur personnalisée peut aussi être choisie. Les flèches gardent les couleurs des courbes. L’aperçu permet de contrôler le rendu avant d’enregistrer. Une police absente sur un autre ordinateur est remplacée par Segoe UI.

![Apparence du bandeau des débits](docs/settings-rates.png)

Dans **Débits → Bandeau compact**, cocher **Réduire les marges verticales** pour resserrer le bandeau, en conservant les valeurs et les libellés. Sa hauteur s’adapte à la police choisie ; l’espace libéré revient au graphique. L’aperçu reflète cette hauteur et l’option est mémorisée après enregistrement. Le mode compact est sélectionné dans le profil livré.

</details>

| Réglage | Valeurs |
|---|---|
| Carte réseau | Automatique, carte précise ou cumul des cartes actives |
| Actualisation | 250 à 5 000 ms ; 1 000 ms par défaut |
| Période affichée | 0,25 à 60 minutes (15 secondes à 1 heure) ; 3 minutes dans le profil livré |
| Unités | Octets/s (Ko/s, Mo/s) ou bits/s (Mbit/s, Gbit/s) |
| Apparence | Sombre ou claire |
| Opacité | 35 à 100 % ; 90 % dans le profil livré |
| Lissage des valeurs | Désactivé, Léger, Modéré ou Fort ; Léger par défaut |
| Échelle verticale | Automatique, ou plafond fixe en Mbit/s |
| Premier plan | Activé ou désactivé |
| Au lancement | Widget visible ou uniquement icône près de l’horloge |
| Démarrage | Lancer MiniDébit avec Windows ; décoché par défaut |

Le mode automatique favorise une carte Ethernet/Wi-Fi active avec une passerelle. Pour choisir exactement le lien à surveiller, sélectionner sa carte explicitement. Le cumul peut compter deux fois un trafic traversant une carte VPN et sa carte physique ; il faut donc privilégier une seule carte pour cette utilisation. Une sélection explicite indisponible affiche zéro jusqu’à sa reconnexion ; elle ne bascule pas sur une autre carte.

Les unités sont décimales : **1 Ko = 1 000 octets ; 1 Mo/s = 8 Mbit/s**. Un plafond fixe peut couper visuellement les pics du graphique ; les valeurs numériques continuent d’afficher le débit mesuré.

MiniDébit observe le trafic total de la carte, y compris les échanges locaux. Il ne mesure pas la vitesse maximale de la connexion Internet et ne sépare pas le trafic par application. Il ne lance aucun téléchargement de test. Le changement de carte remet les volumes de session à zéro ; le graphique repart de l’historique de la nouvelle carte, s’il en existe un.

La **période affichée** règle la vitesse du défilement, indépendamment de l’**actualisation des mesures**. Avec 5 minutes, le graphique défile cinq fois plus lentement qu’avec une minute, tout en continuant de mesurer et d’afficher les débits toutes les 1 000 ms par défaut. Le réglage se trouve dans **Paramètres → Période affichée (min)**. Une période plus longue est complétée à partir de l’historique SQLite ; sans historique, elle se remplit progressivement avec les nouvelles mesures. Lors de la mise à jour, l’ancienne valeur de 60 secondes devient 5 minutes ; une autre période personnalisée et le délai de mesure sont conservés.

Les points du graphique restent en mémoire et leur nombre est borné. Le CSV contient uniquement la période encore affichée, avec horodatage et débits en octets/s. Il ne contient pas le contenu des paquets.

<a id="cadre"></a>

## 🪟 Cadre de la fenêtre

L’onglet **Cadre** permet d’afficher ou de masquer la bordure autour de toute la fenêtre, de choisir sa couleur, son épaisseur (**0,5 à 8 px**) et son style (**continu, pointillé ou tirets**). Le profil livré utilise un cadre continu de 1 px, couleur `#DFE8F2`. L’option de couleur automatique permet de suivre le thème. L’épaisseur suit la mise à l’échelle Windows et réserve sa place autour du graphique et du bandeau des débits. Le cadre reste visible hors survol.

![Paramètres du cadre](docs/settings-frame.png)

L’aperçu réagit aux réglages ; **Enregistrer** applique et mémorise le cadre, **Annuler** conserve le cadre actuel. **Rétablir le cadre par défaut** ne change que ces paramètres, après enregistrement.

<a id="historique"></a>

## 🗃️ Historique SQLite

L’onglet **Historique** permet d’activer l’enregistrement de **chaque mesure**, au délai d’actualisation configuré, et de choisir une conservation de **1 à 90 jours**, avec **7 jours par défaut**. L’enregistrement est activé par défaut. Il continue lorsque le widget est masqué.

![Paramètres de l’historique](docs/settings-history.png)

La base est `%LOCALAPPDATA%\MiniDebit\traffic.sqlite`. La vue `measurements` présente, pour chaque mesure, l’horodatage UTC en millisecondes, l’identifiant de session, l’identifiant et le nom de la carte, le délai configuré, la durée réellement mesurée, les octets reçus/envoyés et les débits en octets par seconde. Les volumes proviennent des compteurs de la carte ; aucun contenu de paquet n’est enregistré.

**Le graphique reprend là où il s’était arrêté.** Au lancement, MiniDébit relit dans l’historique les mesures de la période affichée pour la carte mesurée, en arrière-plan : le graphique, le maximum et la moyenne ne repartent pas de zéro. Il en va de même après un changement de carte ou un allongement de la période. Là où rien n’a été mesuré, par exemple pendant que MiniDébit était fermé, la courbe est interrompue au lieu de relier les deux côtés par une pente trompeuse. Les volumes de session, eux, repartent toujours de zéro, et **Remettre les compteurs à zéro** vide aussi le graphique. Sans historique, ou si celui-ci est désactivé depuis plus longtemps que la période affichée, le graphique démarre vide comme auparavant.

Depuis la version 1.2.5, le stockage est compact : la table `samples` ne garde par mesure que l’horodatage, la durée et les octets, et la table `sources` enregistre une seule fois chaque combinaison session / carte / délai. Les débits de la vue sont calculés à partir des octets et de la durée. Une mesure occupe environ 48 octets, index compris, contre environ 185 auparavant. Une base de l’ancien format est convertie automatiquement à la première ouverture, en arrière-plan et sans perte de mesure ; les requêtes existantes sur `measurements` restent valables.

Le minuteur ajoute uniquement la mesure à une file bornée de 256 entrées. Un thread dédié écrit des transactions regroupées toutes les 30 secondes environ, ou à 128 mesures ; son cache SQLite est limité à 256 Kio. L’historique complet n’est jamais chargé en mémoire. MiniDébit utilise la [bibliothèque SQLite fournie par Windows](https://learn.microsoft.com/en-us/windows/apps/develop/data-access/sqlite-data-access), sans bibliothèque supplémentaire à installer ou distribuer. Le coût CPU et mémoire reste faible, mais ne peut pas être nul.

La fermeture normale écrit le dernier lot, avec une attente maximale de deux secondes. Un arrêt brutal peut perdre le dernier lot encore en mémoire, soit environ 30 secondes. Une erreur de stockage ou une file saturée laisse la surveillance fonctionner ; l’état et le nombre de mesures perdues sont consultables dans l’onglet Historique. Une erreur de stockage nécessite de corriger sa cause puis de relancer MiniDébit.

La purge des anciennes mesures intervient lors d’une écriture, chaque jour et après un changement de durée. L’espace libéré est rendu au système : le fichier rétrécit après une purge, par exemple quand la durée de conservation est réduite. À 1 000 ms, une journée représente environ 86 400 lignes, soit environ 4 Mo ; à 250 ms, environ 345 600 lignes. Désactiver l’historique arrête les nouvelles mesures sans supprimer la base existante. Pour sauvegarder la base, quitter MiniDébit puis copier `traffic.sqlite`.

Pour lancer MiniDébit à l’ouverture de session Windows, cocher **Général → Démarrage → Lancer MiniDébit avec Windows**, puis enregistrer. Conserver **Afficher le widget** coché pour le voir immédiatement ; décocher pour un lancement discret. La case inscrit l’exécutable dans les programmes de démarrage de l’utilisateur courant (clé `Run` du registre), sans droit administrateur ; la décocher retire l’inscription. Rien n’est inscrit tant que la case n’est pas cochée. Elle reflète l’état réel : elle apparaît décochée si l’exécutable a été déplacé depuis, ou si MiniDébit a été désactivé dans **Paramètres Windows → Applications → Démarrage** ; la recocher corrige les deux cas.

<a id="consommation"></a>

## 📊 Consommation

**Clic droit → Consommation…**, ou **Ctrl+H** lorsque le widget est actif, ouvre une fenêtre qui exploite l’historique SQLite : les volumes reçus et envoyés, par heure ou par jour. Elle reprend le thème clair ou sombre, les couleurs de réception et d’envoi, la grille et le cadre choisis pour le widget.

![Fenêtre Consommation](docs/usage.png)

La capture utilise des données de démonstration.

- **Trois cartes** résument aujourd’hui, les 7 derniers jours et les 30 derniers jours. Quand l’historique conserve moins de jours, la carte l’indique.
- **Quatre périodes** : 24 h (une barre par heure), 7 j, 30 j et 90 j (une barre par jour du calendrier local). Chaque barre empile la réception, en bas, et l’envoi, au-dessus.
- **Survoler une barre** affiche ses volumes et ses pics de débit en réception et en envoi.
- **Exporter CSV** enregistre la période affichée : une ligne par heure ou par jour, volumes en octets, pics en octets par seconde.
- **Clavier** : ← et → changent de période, F5 actualise, Échap ferme. La fenêtre se déplace en la faisant glisser et s’ouvre à côté du widget.

Les volumes additionnent toutes les cartes enregistrées dans l’historique, en unités décimales. La profondeur disponible dépend de la durée de conservation réglée dans l’onglet **Historique** ; si l’historique est désactivé, la fenêtre le signale et n’affiche que les mesures déjà enregistrées.

La lecture se fait en arrière-plan, par une connexion en lecture seule : l’enregistrement des mesures continue pendant ce temps. Les totaux sont actualisés toutes les 30 secondes ; comme les mesures sont écrites par lots, les 30 dernières secondes peuvent ne pas encore être comptées.

<a id="developpement"></a>

## 🛠️ Compiler et vérifier

Depuis PowerShell, dans ce dossier :

```powershell
.\build.ps1 -Test
```

Si la politique PowerShell bloque les scripts, exécuter uniquement ce script avec :

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Test
```

La compilation utilise le SDK 10.0.401 (ou un correctif compatible). Aucune bibliothèque NuGet externe n’est utilisée par le programme ; seuls les paquets du runtime .NET embarqué dans l’exécutable sont téléchargés depuis nuget.org s’ils ne sont pas déjà en cache. `MiniDebit.slnx` contient le programme et les tests. `build.ps1` conserve son état de compilation dans `artifacts\build-home`, vide le dossier `dist` puis y publie un exécutable unique, autonome et compressé : `dist\MiniDebit.exe`.

Les tests vérifient les débits, les compteurs remis à zéro, les connexions/déconnexions, le cumul par carte, les unités, les limites et la persistance des paramètres, ainsi qu’une lecture réelle des interfaces Windows. Ils vérifient aussi une vraie base SQLite : intégrité, volumes, texte Unicode, annulation d’un lot invalide, purge, conversion d’une base de l’ancien format, écriture à la fermeture et erreur de stockage. Ils vérifient l’inscription au démarrage de Windows sur des clés de registre jetables, jamais sur la vraie. Pour la reprise du graphique, ils vérifient la relecture des mesures récentes d’une carte et la détection des interruptions. Pour la consommation, ils vérifient le découpage en heures et en jours, les totaux et les pics lus dans la base, l’export CSV et la lecture d’une base absente, illisible ou encore à l’ancien format.

`scripts\verifier-migration-base.py` contrôle la conversion sur une copie d’une vraie base de l’ancien format, comparée ligne à ligne à l’original ; la base d’origine est seulement lue. `scripts\regenerer-captures.ps1` refait les captures des paramètres et de la consommation de ce guide.

Pour obtenir une capture et un rapport de fonctionnement sans changer les paramètres utilisateur :

```powershell
New-Item -ItemType Directory -Path artifacts -Force | Out-Null
.\dist\MiniDebit.exe --capture "$PWD\artifacts\widget.png" --smoke-report "$PWD\artifacts\smoke.json"
```

Le diagnostic ferme l’application après 32 secondes. Il mesure la mémoire et le temps CPU pendant environ 30 secondes après une phase de démarrage de 2 secondes. Le pourcentage CPU est exprimé par rapport à **un cœur**, pas à l’ensemble du processeur. Ces mesures varient selon l’ordinateur, le DPI, l’intervalle, la taille du graphique et le trafic.

Une capture de la fenêtre des paramètres peut être produite avec `--capture-settings chemin.png`.
L’onglet Graphique peut être capturé avec `--capture-graph-settings chemin.png`.
L’onglet Débits peut être capturé avec `--capture-rate-settings chemin.png`.
L’onglet Historique peut être capturé avec `--capture-history-settings chemin.png`.
L’onglet Cadre peut être capturé avec `--capture-frame-settings chemin.png`.
L’onglet Texte Max peut être capturé avec `--capture-max-settings chemin.png`.
La fenêtre Consommation peut être capturée avec `--capture-usage chemin.png`, sur des données de démonstration ; `--usage-view day|week|month|quarter` choisit la période, et `--history-db chemin.sqlite` affiche à la place une base existante, lue sans la modifier.
Ajouter `--diagnostic-settings chemin.json` à une capture ou un diagnostic pour vérifier des réglages personnalisés dans un fichier distinct, sans écrire les paramètres utilisateur.
Les diagnostics désactivent l’historique par défaut ; ajouter `--history-db chemin.sqlite` pour tester les écritures dans une base distincte des données utilisateur. `--long-benchmark` prolonge le diagnostic à 72 secondes, dont environ 70 secondes mesurées après démarrage.
Ajouter `--compact` à un diagnostic pour capturer le widget ou l’onglet Débits en mode compact sans modifier les paramètres utilisateur.
Ajouter `--capture-hover chemin.png` au diagnostic pour capturer aussi le bandeau affiché au survol, sur le même relevé de trafic.

Les compteurs sont lus avec l’API Windows exposée par [.NET NetworkInterface.GetIPStatistics](https://learn.microsoft.com/en-us/dotnet/api/system.net.networkinformation.networkinterface.getipstatistics). Le temps entre relevés est mesuré par une horloge monotone ; l’ajout, le retrait ou la remise à zéro des compteurs d’une carte ne produit pas de pic artificiel.

<a id="rust"></a>

## 🦀 Version Rust (en cours)

Une réécriture de MiniDébit en Rust est en cours dans le dossier `rust\`. La version C# décrite dans ce guide reste la version livrée : la version Rust vit à côté d’elle, sans la remplacer, tant qu’elle n’en a pas repris toutes les fonctions.

![Widget de la version Rust](docs/widget-rust.png)

La capture utilise des données de démonstration.

La version Rust s’appuie directement sur l’API Windows (crate [`windows`](https://crates.io/crates/windows)) et dessine avec GDI+, sans bibliothèque d’interface intermédiaire. La mise en page est celle de la version C# ; les angles de la fenêtre sont lissés.

| | Version C# 1.2.8 | Version Rust 2.0.0-alpha.5 |
|---|---|---|
| Exécutable | `dist\MiniDebit.exe`, environ 52 Mo | `rust\dist\MiniDebitRust.exe`, environ 0,7 Mo |
| Mémoire privée | environ 21 Mio | environ 5 Mio |
| Mémoire de travail | environ 78 Mio | environ 25 Mio |
| Processeur | environ 1,4 % d’un cœur | environ 0,2 % d’un cœur |

Ces valeurs viennent du diagnostic de 32 secondes (`--smoke-report`) lancé sur le même PC, avec le profil livré et une mesure par seconde ; les deux versions y recherchent l’IPv4 publique (la version Rust depuis la 2.0.0-alpha.5). Elles varient selon l’ordinateur et le trafic : sur six essais de la version Rust, le processeur est resté entre 0 et 0,3 % d’un cœur, sauf un essai à 1,3 % ; la version C# n’a été mesurée qu’une fois. Ces essais datent de la 2.0.0-alpha.1 ; trois essais de la 2.0.0-alpha.3, sans lecture de l’historique, donnent 3,4 à 3,5 Mio, 19,3 à 19,4 Mio et 0,05 à 0,7 % d’un cœur ; un essai de la 2.0.0-alpha.4 donne 3,5 Mio, 19,4 Mio et 0,2 % d’un cœur. Les valeurs du tableau sont celles d’un essai de la 2.0.0-alpha.5 : 5,0 Mio, 25,0 Mio et 0,1 % d’un cœur ; la recherche de l’IPv4 publique charge le composant HTTP de Windows, d’où la mémoire en hausse.

| | Fonctions |
|---|---|
| ✅ **Déjà reprises** | Mesure par carte (automatique, carte précise ou cumul), graphique réception / envoi avec maximum et moyenne, lissage des débits, apparence lue dans les réglages (thème, couleurs, polices, grille, cadre, bandeau compact, opacité), fenêtre des paramètres à six onglets avec aperçus, appliquée au widget dès l’enregistrement, bandeau au survol, déplacement avec accrochage aux bords, redimensionnement par le coin inférieur droit, icône de notification et menu, infobulle, instance unique, reprise du graphique et fenêtre Consommation depuis l’historique de la version C# (lecture seule), IPv4 publique, export du graphique en CSV, lancement avec Windows. |
| ⏳ **Pas encore** | Enregistrement de l’historique SQLite : il viendra quand la version Rust remplacera la version C#. |

- Les deux versions peuvent fonctionner en même temps : chacune a sa propre instance unique et sa propre inscription au démarrage de Windows.
- Les réglages de la version Rust sont dans `%LOCALAPPDATA%\MiniDebitRust\settings.json`, au même format que ceux de la version C#. Au premier lancement, elle reprend ceux de la version C# s’ils existent, sauf la position ; le fichier de la version C# est seulement lu, jamais modifié.
- Le numéro de version figure en tête du menu contextuel, dans le titre de la fenêtre des paramètres et dans les propriétés de l’exécutable.

### Historique et reprise du graphique

![Widget de la version Rust après une reprise du graphique](docs/widget-rust-reprise.png)

La capture vient d’une base d’essai : les mesures reprises à gauche, avec une interruption de 40 secondes, puis les mesures faites depuis le lancement.

**La version Rust lit l’historique de la version C#, sans jamais l’écrire.** Tant qu’elle ne remplace pas la version C#, elle n’enregistre aucune mesure : la base `%LOCALAPPDATA%\MiniDebit\traffic.sqlite` reste celle de la version C#, seule à y écrire.

- Au lancement, après un changement de carte et quand la période affichée s’allonge, le graphique reprend dans cette base les mesures de la période affichée pour la carte mesurée, comme dans la version C# : lecture en arrière-plan, seules les mesures plus anciennes que la première mesure en mémoire sont ajoutées, la courbe est interrompue là où rien n’a été mesuré. « Remettre les compteurs à zéro » ne recharge rien.
- La base est ouverte en lecture seule (`SQLITE_OPEN_READONLY`, `PRAGMA query_only`), avec un délai d’attente de 1,5 seconde si la version C# est en train d’écrire. Aucun fichier n’est créé, aucune conversion ni `VACUUM` n’est lancé. Les deux formats de base (1 et 2) sont lus. Base absente ou illisible : le widget démarre simplement sans reprise.
- L’exécutable publié ne contient aucune instruction SQL d’écriture : le code qui crée et remplit une base n’existe que dans les tests, sur des bases jetables.
- SQLite est celui de Windows (`winsqlite3.dll`), comme pour la version C# : rien n’est embarqué.
- La reprise n’a de contenu récent que si la version C# enregistre l’historique pour la même carte ; la version Rust seule ne retrouve pas ses propres mesures après un relancement.

### Consommation

![Fenêtre Consommation de la version Rust](docs/usage-rust.png)

La capture utilise des données de démonstration, les mêmes que celles de la version C#.

**Clic droit → Consommation…**, ou <kbd>Ctrl</kbd> + <kbd>H</kbd> lorsque le widget est actif, ouvre la même fenêtre que dans la version C# : trois cartes (aujourd’hui, 7 et 30 derniers jours), quatre périodes (24 h, 7 j, 30 j, 90 j), barres empilées réception / envoi, détail au survol d’une barre, « Exporter CSV », touches <kbd>←</kbd> <kbd>→</kbd> <kbd>F5</kbd> <kbd>Échap</kbd>, déplacement par glisser, ouverture à côté du widget, une seule fenêtre à la fois. Elle suit le thème, les couleurs, la grille et le cadre du widget, y compris après un enregistrement des paramètres.

- Les volumes viennent de la base de la version C#, lue en arrière-plan par la même connexion en lecture seule que la reprise du graphique ; ils sont actualisés toutes les 30 secondes. Sur une copie de la base réelle (environ 480 000 mesures sur 7 jours), les 33 requêtes de la vue 30 j ont pris 0,35 seconde.
- Les heures et les jours sont ceux du calendrier local, changement d’heure compris ; les noms de jours et de mois sont ceux de la langue de Windows.

Écarts avec la version C# :

- Le sous-titre précise que l’historique est celui de la version C#, lu en lecture seule. La durée de conservation affichée et la mention « N J CONSERVÉS » des cartes viennent des réglages de la version C#, seule à enregistrer, et non de ceux de la version Rust.
- Les angles de la fenêtre sont lissés, comme ceux du widget.
- Une base absente donne une fenêtre vide (« Aucune mesure enregistrée sur cette période »), sans créer de fichier.

### Fenêtre des paramètres

![Fenêtre des paramètres de la version Rust, onglet Général](docs/settings-rust.png)

Elle s’ouvre comme dans la version C# : roue dentée du bandeau, double-clic sur le widget, <kbd>Ctrl</kbd> + <kbd>,</kbd> ou « Paramètres… » dans le menu. Elle reprend les six onglets (Général, Graphique, Débits, Historique, Cadre, Texte Max), leurs aperçus sur données d’exemple et les boutons « Rétablir… ». « Enregistrer » applique les réglages au widget sans le relancer et les écrit dans `settings.json` ; « Annuler » ne change rien.

Écarts avec la version C# :

- « Lancer MiniDébit avec Windows » inscrit `MiniDebitRust.exe` sous le nom `MiniDebitRust` dans la clé `Run` de l’utilisateur : l’inscription `MiniDebit` de la version C# n’est ni lue ni modifiée. Comme en C#, la case reflète le registre : elle n’est cochée que si l’inscription désigne cet exécutable et n’est pas désactivée dans les réglages de démarrage de Windows.
- « Afficher l’IPv4 publique » : l’adresse est demandée à ipify en HTTPS par le composant HTTP de Windows, toutes les 10 minutes (1 minute après un échec), sans mandataire ni redirection, puis affichée après le nom de la carte dans le bandeau et l’infobulle. La version C# lie sa requête à la carte mesurée ; la version Rust ne le peut pas : elle ne demande donc l’adresse que si la carte mesurée porte la route par défaut de Windows, et n’affiche rien sinon (par exemple une carte physique mesurée pendant qu’un VPN est actif).
- Onglet Historique : il indique que la version Rust lit l’historique de la version C# sans l’écrire, et affiche le chemin de la base lue. Les deux réglages (conserver chaque mesure, durée de conservation) sont mémorisés mais sans effet tant que la version Rust n’enregistre pas elle-même ; l’état de l’enregistrement n’est pas affiché.

  ![Fenêtre des paramètres de la version Rust, onglet Historique](docs/settings-history-rust.png)

- Les champs numériques n’affichent pas de séparateur de milliers (`1000` au lieu de `1 000`).
- La fenêtre ne bloque pas le widget pendant qu’elle est ouverte ; une seconde demande ramène la fenêtre déjà ouverte.
- Elle garde l’échelle de l’écran où elle s’ouvre : la déplacer vers un écran réglé à une autre échelle ne la redimensionne pas.

Les tests et le diagnostic vérifient les calculs, la lecture réelle des cartes Windows, le rendu, l’affichage du bandeau au survol, l’accrochage aux bords et l’instance unique. Pour la fenêtre des paramètres, ils vérifient les six onglets sur capture (réglages par défaut et réglages d’essai en thème sombre) et, par les messages qu’émettraient les contrôles : l’ouverture à côté du widget, l’enregistrement appliqué au widget, l’annulation, les touches <kbd>Entrée</kbd> et <kbd>Échap</kbd>, une saisie illisible ou hors limites et le bouton « Rétablir le cadre par défaut ». Pour l’historique, ils vérifient sur des bases jetables aux formats 1 et 2 : la lecture filtrée sur la carte, le refus de toute écriture par la connexion, la base absente ou illisible, la lecture pendant une écriture en cours, puis avec l’exécutable publié la reprise au lancement (sur capture), à l’allongement de la période et au changement de carte, l’absence de reprise après une remise à zéro, et le fait que la base lue reste identique à l’octet près ; le même essai passe sur une copie de la base réelle. Pour la fenêtre Consommation, ils vérifient le découpage en heures et en jours (changement d’heure compris), les totaux lus dans les deux formats de base, l’échelle, le fichier CSV, les quatre périodes sur capture (données de démonstration, thème sombre, bases jetables, copie de la base réelle) et, par les messages qu’émettraient la souris et le clavier : l’ouverture à côté du widget, la fenêtre unique, le changement de période au clavier et au clic, le survol d’une barre, <kbd>F5</kbd> et <kbd>Échap</kbd>. Pour les fonctions de la 2.0.0-alpha.5, ils vérifient le filtrage des adresses (privées, locales ou mal formées refusées), le rythme des requêtes, une requête réelle à ipify pendant la mesure de 32 secondes, l’inscription au démarrage sur des clés de registre jetables (inscription, retrait, copie rangée ailleurs, désactivation dans Windows), le contenu du CSV du graphique, et le fait qu’un diagnostic ne touche pas à la vraie clé `Run`. Les essais réels des 2.0.0-alpha.3 et alpha.4 (widget, paramètres, reprise du graphique, fenêtre Consommation à côté de la version C#) n’ont révélé aucun défaut. Restent à confirmer à l’usage : les écrans réglés à plus de 100 %, la case « Lancer MiniDébit avec Windows » cochée dans la vraie fenêtre puis un vrai démarrage de Windows, l’IPv4 publique dans le bandeau et son absence quand la carte mesurée ne porte pas la route par défaut, et la boîte d’enregistrement des deux exports CSV.

Pour compiler, tester et publier, avec la chaîne Rust `x86_64-pc-windows-msvc` :

```powershell
.\rust\build.ps1 -Test
```

Le script lance les tests puis publie l’exécutable unique `rust\dist\MiniDebitRust.exe`. Il est autonome : il ne dépend ni du runtime .NET ni du redistribuable Visual C++. Le dossier `dist` de la version C# n’est pas touché. `scripts\verifier-rust.ps1` contrôle ensuite l’exécutable publié en mode diagnostic, sans écrire aucun réglage : contrôle interne du câblage, fenêtre des paramètres comprise (`--self-check`), captures du widget (`--capture`, `--capture-hover`, `--demo-chart`), captures des six onglets des paramètres (`--capture-settings`, `--capture-graph-settings`, `--capture-rate-settings`, `--capture-history-settings`, `--capture-frame-settings`, `--capture-max-settings`) captures de la fenêtre Consommation (`--capture-usage chemin.png`, `--usage-view day|week|month|quarter`, données de démonstration ou base donnée par `--history-db`), mesure réelle (`--smoke-report`) et reprise du graphique depuis des bases d’essai créées par `scripts\base-essai-rust.py`. Un diagnostic n’interroge ipify que pour `--smoke-report`, dont le rapport `smoke.json` contient alors l’adresse publique (dossier `resultats`, ignoré par git). Un diagnostic ne lit jamais l’historique réel : il ne lit que la base donnée par `--history-db chemin.sqlite`, toujours en lecture seule. Avec `-CopieBaseReelle`, le script ajoute un essai sur une copie de la base réelle, faite par l’API de sauvegarde de SQLite puis supprimée. Comme pour la version C#, `--diagnostic-settings chemin.json` et `--compact` permettent d’essayer d’autres réglages.
