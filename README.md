<div align="center">

<img src="docs/banner.svg" alt="MiniDébit — Votre réseau, en un coup d’œil." width="100%" />

<p><strong>Un widget discret pour suivre votre trafic réseau en temps réel.</strong><br />
Un graphique lisible, des valeurs stables et une apparence à votre mesure.</p>

<p>
<img src="https://img.shields.io/badge/version-2.5.0-0078FF?style=flat-square" alt="Version 2.5.0" />
<img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0F6CBD?style=flat-square" alt="Windows 10 et 11" />
<img src="https://img.shields.io/badge/Rust-Win32-B7410E?style=flat-square" alt="Rust, API Windows" />
<img src="https://img.shields.io/badge/historique-SQLite-FF7909?style=flat-square" alt="Historique SQLite" />
<img src="https://img.shields.io/badge/licence-MIT-2E8B57?style=flat-square" alt="Licence MIT" />
<a href="https://github.com/Teddy57600/Mesure-de-bande-passante/actions/workflows/tests.yml"><img src="https://github.com/Teddy57600/Mesure-de-bande-passante/actions/workflows/tests.yml/badge.svg" alt="Tests" /></a>
</p>

<p><a href="#demarrage">Démarrer</a> · <a href="#utilisation">Utiliser</a> · <a href="#reglages">Personnaliser</a> · <a href="#historique">Historique</a> · <a href="#consommation">Consommation</a> · <a href="#developpement">Compiler</a> · <a href="#rust">Version 2</a></p>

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
- [Version 2 : réécriture en Rust](#rust)
- [Licence](#licence)

<a id="fonctionnalites"></a>

## ✨ À découvrir

| | MiniDébit au quotidien |
|---|---|
| 📈 **Trafic en direct** | Courbes de réception et d’envoi, maximum et moyenne sur la période affichée. |
| 🫧 **Valeurs plus calmes** | Lissage adaptatif : stable sous 1 Mo/s, réactif au-dessus. |
| 🎨 **Votre apparence** | Couleurs, polices, grille, cadre, marges et bandeau compact. |
| 🪟 **Une présence discrète** | En-tête au survol, affichage réduit aux seuls débits, zone de notification et accrochage aux bords de l’écran. |
| 🗃️ **Des données conservées** | Chaque mesure enregistrée dans SQLite ; graphique retrouvé au lancement ; export CSV. |
| 📊 **Votre consommation** | Volumes par heure, par jour et par mois, totaux sur 7 et 30 jours, export CSV. |
| ⚙️ **Des réglages indépendants** | Fréquence des mesures, période du graphique et lissage configurés séparément. |

<a id="apercu"></a>

## 🖼️ Aperçu

Les captures suivantes utilisent des données de démonstration. Le widget réel affiche le trafic mesuré sur la carte sélectionnée.

![Widget en fonctionnement](docs/widget-modern.png)

Au survol :

![Widget survolé](docs/widget-modern-hover.png)

En affichage réduit (version 2.4.0), seuls les débits restent :

![Widget en affichage réduit](docs/widget-reduced.png)

<a id="demarrage"></a>

## 🚀 Démarrage rapide

1. Télécharger **MiniDebit.exe** depuis la [dernière release](https://github.com/Teddy57600/Mesure-de-bande-passante/releases/latest) et l’ouvrir ; ou, après compilation, ouvrir **Lancer.cmd** depuis le projet ou **MiniDebit.exe** depuis le dossier `dist`.
2. Le widget apparaît directement ; choisir la carte réseau dans les paramètres si nécessaire.
3. Faire un clic droit ou un double-clic sur le widget pour le personnaliser.

Cet exécutable unique suffit : il peut être copié seul sur un autre PC. Chaque release est compilée par GitHub à partir du code étiqueté et accompagnée de l’empreinte SHA-256 du fichier (`MiniDebit.exe.sha256`). L’exécutable n’est pas signé : Windows peut afficher un avertissement au premier lancement d’un fichier téléchargé.

MiniDébit ne s’ouvre qu’en un seul exemplaire. Le relancer alors qu’il fonctionne déjà réaffiche le widget existant, même s’il était masqué dans la zone de notification.

Le widget s’affiche directement au démarrage lorsque **Affichage → Au lancement → Afficher le widget** est coché, comme dans la configuration par défaut. Décocher cette option permet un lancement masqué si souhaité. L’exécutable et la zone de notification utilisent la même icône MiniDébit, intégrée en neuf tailles de 16 à 256 px ; aucun fichier image externe n’est nécessaire pour lancer le programme. Le dessin est régénérable avec `tools\create-icon.ps1`.

L’application est écrite en **Rust**, directement sur l’API Windows. L’exécutable est autonome, d’environ 0,8 Mo : il ne demande ni runtime .NET ni redistribuable Visual C++ sur un PC Windows 10/11 64 bits (x64). La chaîne Rust est nécessaire uniquement pour compiler. Aucun droit administrateur n’est demandé par MiniDébit. Le numéro de version figure dans le titre de la fenêtre des paramètres et dans les propriétés de l’exécutable.

<a id="utilisation"></a>

## 🖱️ Utilisation

- **Glisser la fenêtre** pour la déplacer ; tirer son coin inférieur droit pour la redimensionner.
- Pendant le déplacement, le widget **accroche aux quatre bords** à environ 8 px (adaptés à la mise à l’échelle Windows). Éloigner la souris du bord le détache, même en déplaçant lentement la souris. Le point de prise initial reste la référence pendant tout le déplacement. Le widget reste dans la zone utilisable du moniteur sous le pointeur, au-dessus d’une barre des tâches en bas ou à côté d’une barre latérale. Déplacer le pointeur sur un autre écran pour y faire passer le widget. **Affichage → Déplacement → Accrocher aux bords de l’écran**, activé par défaut, permet de désactiver ce comportement. La position est mémorisée à la fin du déplacement.
- Le **bandeau supérieur** (titre, carte réseau et boutons) apparaît uniquement lorsque la souris survole le widget. Hors survol, le graphique récupère cet espace ; les débits restent visibles en bas.
- **Clic droit → Affichage réduit (débits seuls)** (version 2.4.0), ou la case **Affichage → Affichage réduit** des paramètres (version 2.4.1) : le graphique et le bandeau supérieur disparaissent, le widget ne garde que les débits de réception et d’envoi. Le bord bas ne bouge pas ; la même commande, cochée, ou la case décochée, rend le graphique à sa taille d’avant. Dans ce mode, le widget se déplace toujours en le faisant glisser, son coin inférieur droit ne règle plus que la largeur, et les paramètres s’ouvrent par double-clic ou clic droit. Le choix est mémorisé d’un lancement à l’autre ; les mesures, l’historique et la consommation continuent comme avant.
- **Roue dentée**, **double-clic** ou **clic droit → Paramètres** : configurer le widget.
- Si le widget est visible, les paramètres s’ouvrent à côté, avec un espace de 12 px adapté à l’échelle Windows. Le placement cherche une place libre à droite, à gauche, au-dessus ou au-dessous, puis sur les autres écrans, en respectant la barre des tâches. Si les dimensions des écrans ne permettent aucune disposition sans recouvrement, il minimise la surface recouverte.
- **−** ou **Échap** : masquer le widget dans la zone de notification près de l’horloge. Son icône peut se trouver dans le menu des icônes masquées de Windows.
- **Double-clic sur l’icône** : afficher le widget.
- **×** ou **Quitter** : arrêter l’application.
- **Clic droit** : ouvrir la [consommation](#consommation), passer en affichage réduit, activer le premier plan, remettre les compteurs à zéro ou exporter le graphique en CSV.
- Survoler le widget : consulter les volumes reçus/envoyés depuis le lancement ou la dernière remise à zéro.

La position, les dimensions et les paramètres sont mémorisés dans `%LOCALAPPDATA%\MiniDebit\settings.json`. Fermer l’application puis supprimer ce fichier, ainsi que `settings.json.bak`, pour retrouver les valeurs par défaut. Depuis la version 2.0.1, chaque enregistrement garde le fichier précédent dans `settings.json.bak`. Si `settings.json` est illisible au lancement, MiniDébit le met de côté sous le nom `settings.illisible-….json`, reprend cette copie de secours (ou, à défaut, les valeurs par défaut) et le signale par un message.

Les nouvelles installations utilisent le profil intégré `rust/assets/default-settings.json`, repris des réglages du widget : format 322 × 174, thème suivant Windows, opacité 90 %, bandeau compact, police des débits 16 px, texte Max 11 px, période 3 minutes et mesures toutes les secondes. La carte est choisie automatiquement et la position est calculée pour le nouvel écran. Les réglages déjà enregistrés restent prioritaires. Le profil est inclus dans le programme, sans fichier supplémentaire à installer.

**Débits → Lissage des valeurs** propose Désactivé, Léger (par défaut), Modéré et Fort. Il stabilise uniquement les deux débits sous la courbe. Les mesures, SQLite, le graphique, Max, Moyenne et les informations de débit de la zone de notification restent réels. Sous **1 Mo/s (1 000 000 octets/s)**, les constantes de temps sont de 5, 8 et 12 secondes ; au-dessus, elles passent à 0,35, 0,5 et 0,75 seconde pour réagir rapidement. Réception et envoi sont traités séparément. Le retour depuis un débit élevé est également rapide. Le filtre suit la durée réellement écoulée, indépendamment de la fréquence des mesures et du choix octets/bits. Les petits débits ne sont plus accélérés par les variations relatives de plus de 50 %. Une interface indisponible remet les valeurs à zéro au prochain relevé ; la première mesure, un changement de carte et une remise à zéro repartent sans ancienne valeur résiduelle.

L’espace à gauche du graphique est calculé selon la largeur réelle des graduations, avec 3 px entre le texte et l’axe. Le réglage de marge reste applicable ; les graduations décimales et les unités en bits sont prises en compte.

Au survol, le nom de la carte peut afficher son **IPv4 publique entre parenthèses**, par exemple `Ethernet 2 (203.0.113.42)`. **Général → Adresse externe → Afficher l’IPv4 publique**, activé par défaut, permet d’activer ou de désactiver cette information. Désactiver masque immédiatement l’adresse et annule la recherche en cours ; aucune nouvelle requête n’est lancée.

La recherche HTTPS utilise le service [ipify](https://www.ipify.org), en arrière-plan, au lancement, lorsque la carte mesurée change, puis toutes les dix minutes (une minute après un échec), sans mandataire ni redirection. Elle passe par le composant HTTP de Windows, qui suit la route par défaut : l’adresse n’est donc demandée que si la carte mesurée porte cette route, et rien n’est affiché sinon (par exemple une carte physique mesurée pendant qu’un VPN est actif). Seule une adresse IPv4 publique valide est affichée ; désactiver l’option arrête les requêtes.

Si la carte est hors ligne, sans IPv4 ou sans accès à ce service, le nom reste affiché seul. Le mode cumul de plusieurs cartes ne présente pas une adresse publique unique. Les débits, le graphique et SQLite continuent de fonctionner indépendamment de la recherche ; l’adresse publique n’est pas enregistrée dans la base.

<a id="reglages"></a>

## 🎛️ Réglages et apparence

| Onglet | Ce que vous pouvez régler |
|---|---|
| **Général** | Carte réseau, actualisation, période, unités, échelle et IPv4 publique. |
| **Affichage** | Thème, opacité, premier plan, plein écran, affichage réduit, lancement avec Windows et accrochage aux bords. |
| **Graphique** | Couleurs, traits, remplissage, grille, marges et repères Max / Moyenne. |
| **Débits** | Police, couleurs, bandeau compact et lissage adaptatif. |
| **Historique** | Enregistrement SQLite, durées de conservation des mesures et des totaux par heure. |
| **Cadre** | Visibilité, couleur, épaisseur et style de la bordure. |
| **Texte Max** | Police des pastilles et couleur du texte du maximum. |

<details>
<summary><strong>Voir les captures et les détails des réglages</strong></summary>

![Paramètres](docs/settings.png)

L’onglet **Général** regroupe les paramètres de mesure. Depuis la version 2.5.0, l’onglet **Affichage** réunit ce qui concerne la fenêtre du widget et son lancement, auparavant dans l’onglet Général :

![Paramètres d’affichage](docs/settings-display.png)

La hauteur de la fenêtre des paramètres suit désormais l’onglet le plus long. L’onglet **Graphique** permet de personnaliser les couleurs de réception, d’envoi, du fond et de la grille, l’épaisseur des courbes (0,5 à 6 px), leur style (continu, pointillé ou tirets), la présence et le style de la grille, ainsi que le remplissage et son opacité (0 à 100 %). « Auto (thème) » fait suivre au fond et à la grille le thème clair ou sombre.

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
| Apparence | Sombre, claire ou suivre Windows ; suivre Windows par défaut |
| Opacité | 35 à 100 % ; 90 % dans le profil livré |
| Lissage des valeurs | Désactivé, Léger, Modéré ou Fort ; Léger par défaut |
| Échelle verticale | Automatique, ou plafond fixe en Mbit/s |
| Premier plan | Activé ou désactivé |
| Plein écran | Masquer le widget pendant qu’une application est en plein écran ; décoché par défaut |
| Affichage réduit | Débits seuls, sans le graphique ni le bandeau supérieur ; décoché par défaut |
| Au lancement | Widget visible ou uniquement icône près de l’horloge |
| Démarrage | Lancer MiniDébit avec Windows ; décoché par défaut |
| Historique : mesures | Conservation de 1 à 90 jours ; 7 jours par défaut |
| Historique : totaux par heure | Conservation de 90 à 3 650 jours ; 400 jours par défaut |

Le mode automatique favorise une carte Ethernet/Wi-Fi active avec une passerelle. Pour choisir exactement le lien à surveiller, sélectionner sa carte explicitement. Le cumul peut compter deux fois un trafic traversant une carte VPN et sa carte physique ; il faut donc privilégier une seule carte pour cette utilisation. Une sélection explicite indisponible affiche zéro jusqu’à sa reconnexion ; elle ne bascule pas sur une autre carte.

**Affichage → Apparence du widget → Suivre Windows** (version 2.1.0) applique au widget et à la fenêtre Consommation le mode clair ou sombre choisi dans **Paramètres Windows → Personnalisation → Couleurs**, et bascule dès que Windows change de mode. Les couleurs réglées sur « Auto (thème) » suivent aussi. À la première ouverture de la version 2.1.0, des réglages enregistrés par une version antérieure passent sur « Suivre Windows » ; choisir Sombre ou Clair reste possible ensuite. La fenêtre des paramètres reste claire.

**Affichage → Fenêtre → Masquer en plein écran** (version 2.1.0) cache le widget tant qu’une autre application recouvre entièrement l’écran où il se trouve — jeu, vidéo ou présentation en plein écran — puis le réaffiche, sans prendre le premier plan. Une fenêtre simplement agrandie et le bureau ne comptent pas ; un plein écran sur un autre écran non plus. Les mesures, l’historique et l’icône près de l’horloge continuent pendant ce temps. Un widget masqué à la main (− ou Échap) n’est pas réaffiché à la fin du plein écran.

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

L’onglet **Historique** permet d’activer l’enregistrement de **chaque mesure**, au délai d’actualisation configuré, et de choisir une conservation de **1 à 90 jours**, avec **7 jours par défaut**. Depuis la version 2.2.0, MiniDébit tient aussi des **totaux par heure**, conservés de **90 à 3 650 jours**, avec **400 jours par défaut** : ils servent à la fenêtre [Consommation](#consommation) au-delà de la durée des mesures. L’enregistrement est activé par défaut. Il continue lorsque le widget est masqué.

![Paramètres de l’historique](docs/settings-history.png)

La base est `%LOCALAPPDATA%\MiniDebit\traffic.sqlite`. La vue `measurements` présente, pour chaque mesure, l’horodatage UTC en millisecondes, l’identifiant de session, l’identifiant et le nom de la carte, le délai configuré, la durée réellement mesurée, les octets reçus/envoyés et les débits en octets par seconde. Les volumes proviennent des compteurs de la carte ; aucun contenu de paquet n’est enregistré.

**Le graphique reprend là où il s’était arrêté.** Au lancement, MiniDébit relit dans l’historique les mesures de la période affichée pour la carte mesurée, en arrière-plan : le graphique, le maximum et la moyenne ne repartent pas de zéro. Il en va de même après un changement de carte ou un allongement de la période, et, depuis la version 2.0.1, dès que la carte devient active si elle ne l’était pas encore au lancement (Wi-Fi connecté après l’ouverture de session, par exemple). Là où rien n’a été mesuré, par exemple pendant que MiniDébit était fermé, la courbe est interrompue au lieu de relier les deux côtés par une pente trompeuse. Les volumes de session, eux, repartent toujours de zéro, et **Remettre les compteurs à zéro** vide aussi le graphique. Sans historique, ou si celui-ci est désactivé depuis plus longtemps que la période affichée, le graphique démarre vide comme auparavant.

Depuis la version 1.2.5, le stockage est compact : la table `samples` ne garde par mesure que l’horodatage, la durée et les octets, et la table `sources` enregistre une seule fois chaque combinaison session / carte / délai. Les débits de la vue sont calculés à partir des octets et de la durée. Une mesure occupe environ 48 octets, index compris, contre environ 185 auparavant. Une base de l’ancien format est convertie automatiquement à la première ouverture, en arrière-plan et sans perte de mesure ; les requêtes existantes sur `measurements` restent valables.

**Totaux par heure** (version 2.2.0). La table `hourly` garde, pour chaque heure UTC et chaque carte, les octets reçus et envoyés, les pics de débit en réception et en envoi, la durée mesurée et le nombre de mesures. Elle est mise à jour dans la même transaction que chaque lot de mesures : chaque heure touchée est recalculée à partir de ses mesures, jamais augmentée d’un lot, ce qui exclut tout double comptage. À la première ouverture par la version 2.2.0, les totaux sont reconstruits en arrière-plan à partir des mesures encore présentes ; les jours plus anciens que la conservation des mesures à ce moment-là ne peuvent pas être retrouvés. Une ligne par heure et par carte occupe peu de place : environ 8 760 lignes par an et par carte. Les tables `samples`, `sources` et la vue `measurements` ne changent pas : une version antérieure lit et écrit toujours la base, et les mesures qu’elle y ajoute sont intégrées aux totaux au lancement suivant de la version 2.2.0.

Le minuteur ajoute uniquement la mesure à une file bornée de 256 entrées. Un thread dédié écrit des transactions regroupées toutes les 30 secondes environ, ou à 128 mesures ; son cache SQLite est limité à 256 Kio. L’historique complet n’est jamais chargé en mémoire. MiniDébit utilise la [bibliothèque SQLite fournie par Windows](https://learn.microsoft.com/en-us/windows/apps/develop/data-access/sqlite-data-access), sans bibliothèque supplémentaire à installer ou distribuer. Le coût CPU et mémoire reste faible, mais ne peut pas être nul.

La fermeture normale écrit le dernier lot, avec une attente maximale de deux secondes ; depuis la version 2.0.1, l’arrêt de Windows et la fermeture de session le font aussi. Un arrêt brutal peut perdre le dernier lot encore en mémoire, soit environ 30 secondes. Une erreur de stockage ou une file saturée laisse la surveillance fonctionner ; l’état et le nombre de mesures perdues sont consultables dans l’onglet Historique. Depuis la version 2.0.2, une écriture en échec (base tenue par un autre programme, disque indisponible…) n’arrête plus l’enregistrement : les mesures attendent en mémoire, jusqu’à 2 048, et MiniDébit réessaie après 5 secondes, puis à intervalles doublés jusqu’à 5 minutes. Les mesures en attente sont écrites dès que la base redevient accessible ; au-delà de 2 048, les plus anciennes sont comptées perdues. Depuis la version 2.0.3, le premier échec d’une série est signalé une fois par une notification Windows près de l’horloge (« Historique non enregistré »), et l’infobulle du widget le rappelle tant que l’échec dure.

**Journal.** Depuis la version 2.0.2, MiniDébit note dans `%LOCALAPPDATA%\MiniDebit\minidebit.log` ses lancements, ses arrêts normaux, les fermetures de session Windows, les arrêts inattendus, les erreurs d’écriture de l’historique et un fichier de paramètres illisible. Un lancement qui n’est pas suivi d’un arrêt normal signale un arrêt brutal. Le fichier ne contient aucune mesure ; au-delà de 256 Kio, il devient `minidebit.log.old` et un nouveau commence. Les diagnostics n’y écrivent pas.

La purge des anciennes mesures intervient lors d’une écriture, chaque jour et après un changement de durée ; celle des totaux par heure se fait au même moment, selon leur propre durée. L’espace libéré est rendu au système : le fichier rétrécit après une purge, par exemple quand la durée de conservation est réduite. À 1 000 ms, une journée représente environ 86 400 lignes, soit environ 4 Mo ; à 250 ms, environ 345 600 lignes. Désactiver l’historique arrête les nouvelles mesures sans supprimer la base existante. Pour sauvegarder la base, quitter MiniDébit puis copier `traffic.sqlite`.

Pour lancer MiniDébit à l’ouverture de session Windows, cocher **Affichage → Démarrage → Lancer MiniDébit avec Windows**, puis enregistrer. Conserver **Afficher le widget** coché pour le voir immédiatement ; décocher pour un lancement discret. La case inscrit l’exécutable dans les programmes de démarrage de l’utilisateur courant (clé `Run` du registre), sans droit administrateur ; la décocher retire l’inscription. Rien n’est inscrit tant que la case n’est pas cochée. Elle reflète l’état réel : elle apparaît décochée si l’exécutable a été déplacé depuis, ou si MiniDébit a été désactivé dans **Paramètres Windows → Applications → Démarrage** ; la recocher corrige les deux cas.

<a id="consommation"></a>

## 📊 Consommation

**Clic droit → Consommation…**, ou **Ctrl+H** lorsque le widget est actif, ouvre une fenêtre qui exploite l’historique SQLite : les volumes reçus et envoyés, par heure, par jour ou par mois. Elle reprend le thème clair ou sombre, les couleurs de réception et d’envoi, la grille et le cadre choisis pour le widget.

![Fenêtre Consommation](docs/usage.png)

La capture utilise des données de démonstration.

- **Trois cartes** résument aujourd’hui, les 7 derniers jours et les 30 derniers jours.
- **Cinq périodes** : 24 h (une barre par heure), 7 j, 30 j et 90 j (une barre par jour du calendrier local) et, depuis la version 2.3.0, 12 mois (une barre par mois du calendrier : le mois en cours et les onze précédents). Chaque barre empile la réception, en bas, et l’envoi, au-dessus.
- **Survoler une barre** affiche ses volumes et ses pics de débit en réception et en envoi.
- **Exporter CSV** enregistre la période affichée : une ligne par heure, par jour ou par mois, volumes en octets, pics en octets par seconde.
- **Clavier** : ← et → changent de période, F5 actualise, Échap ferme. La fenêtre se déplace en la faisant glisser et s’ouvre à côté du widget.

Les volumes additionnent toutes les cartes enregistrées dans l’historique, en unités décimales. Si l’historique est désactivé, la fenêtre le signale et n’affiche que ce qui est déjà enregistré.

Depuis la version 2.2.0, les heures passées sont lues dans les totaux par heure de l’historique, et seule l’heure en cours dans les mesures : les vues 30 j et 90 j ne dépendent plus de la conservation des mesures (7 jours par défaut), mais de celle des totaux par heure (400 jours par défaut), rappelée sous le titre de la fenêtre. Les jours restent ceux du calendrier local, changement d’heure compris. Après la mise à jour, ces vues se remplissent au fil des jours : elles partent des mesures qui existaient encore à la première ouverture. La vue 12 mois, elle, demande une conservation des totaux par heure d’au moins 366 jours pour être complète (400 jours par défaut) ; avec une durée plus courte, les mois les plus anciens restent vides ou partiels. Dans un fuseau décalé de 30 ou 45 minutes par rapport à l’heure UTC, la première et la dernière demi-heure d’un jour ne sont comptées que tant que leurs mesures sont conservées.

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

La compilation demande la chaîne Rust `x86_64-pc-windows-msvc` (cargo) et les outils de compilation Visual Studio. Le code est dans `rust\` ; il n’utilise que les crates `windows`, `serde` et `serde_json`, et SQLite est celui de Windows (`winsqlite3.dll`). Le script lance les tests puis publie l’exécutable unique `dist\MiniDebit.exe` ; MiniDébit ne doit pas tourner depuis `dist` pendant la publication (`scripts\fermer-minidebit.ps1` le ferme proprement).

Les tests vérifient les débits, les compteurs remis à zéro, les connexions/déconnexions, le cumul par carte, les unités, les limites et la persistance des paramètres, une lecture réelle des interfaces Windows, l’historique sur des bases jetables (écriture par lots, purge, conversion de l’ancien format, lecture seule, base absente ou inaccessible), le découpage de la consommation en heures et en jours, les exports CSV, le filtrage de l’IPv4 publique et l’inscription au démarrage sur des clés de registre jetables.

`scripts\verifier-rust.ps1` contrôle ensuite l’exécutable publié en mode diagnostic, à côté d’un MiniDébit en fonctionnement et sans toucher aux données de l’utilisateur : contrôle interne du câblage souris / clavier (`--self-check`), captures du widget, des six onglets des paramètres et de la fenêtre Consommation, mesure réelle de 32 secondes, puis reprise du graphique et enregistrement sur des bases d’essai créées par `scripts\base-essai-rust.py` — les mesures déjà présentes doivent rester intactes. Avec `-CopieBaseReelle`, il refait ces essais sur une copie de la base réelle, faite par l’API de sauvegarde de SQLite puis supprimée. `scripts\verifier-instance-unique.ps1 -DataDir dossier` vérifie le démarrage et l’instance unique sur un dossier de données d’essai : l’option `--data-dir dossier` de l’exécutable lui donne des réglages, un historique et une instance unique à part, sans inscription au démarrage de Windows.

Pour obtenir une capture et un rapport de fonctionnement sans changer les paramètres utilisateur :

```powershell
New-Item -ItemType Directory -Path artifacts -Force | Out-Null
.\dist\MiniDebit.exe --capture "$PWD\artifacts\widget.png" --smoke-report "$PWD\artifacts\smoke.json"
```

Le diagnostic ferme l’application après 32 secondes. Il mesure la mémoire et le temps CPU pendant environ 30 secondes après une phase de démarrage de 2 secondes. Le pourcentage CPU est exprimé par rapport à **un cœur**, pas à l’ensemble du processeur. Ces mesures varient selon l’ordinateur, le DPI, l’intervalle, la taille du graphique et le trafic.

Une capture de la fenêtre des paramètres peut être produite avec `--capture-settings chemin.png`.
L’onglet Affichage peut être capturé avec `--capture-display-settings chemin.png`.
L’onglet Graphique peut être capturé avec `--capture-graph-settings chemin.png`.
L’onglet Débits peut être capturé avec `--capture-rate-settings chemin.png`.
L’onglet Historique peut être capturé avec `--capture-history-settings chemin.png`.
L’onglet Cadre peut être capturé avec `--capture-frame-settings chemin.png`.
L’onglet Texte Max peut être capturé avec `--capture-max-settings chemin.png`.
La fenêtre Consommation peut être capturée avec `--capture-usage chemin.png`, sur des données de démonstration ; `--usage-view day|week|month|quarter|year` choisit la période, et `--history-db chemin.sqlite` affiche à la place une base existante, lue sans la modifier.
Ajouter `--diagnostic-settings chemin.json` à une capture ou un diagnostic pour vérifier des réglages personnalisés dans un fichier distinct, sans écrire les paramètres utilisateur.
Les diagnostics désactivent l’historique par défaut ; ajouter `--history-db chemin.sqlite` pour tester les écritures dans une base distincte des données utilisateur. `--long-benchmark` prolonge le diagnostic à 72 secondes, dont environ 70 secondes mesurées après démarrage.
Ajouter `--compact` à un diagnostic pour capturer le widget ou l’onglet Débits en mode compact sans modifier les paramètres utilisateur.
Ajouter `--capture-hover chemin.png` au diagnostic pour capturer aussi le bandeau affiché au survol, sur le même relevé de trafic.

Les compteurs sont lus avec l’API Windows (`GetAdaptersAddresses`, `GetIfEntry2`). Le temps entre relevés est mesuré par une horloge monotone ; l’ajout, le retrait ou la remise à zéro des compteurs d’une carte ne produit pas de pic artificiel. Le diagnostic `--smoke-report` écrit l’IPv4 publique du poste dans son rapport : ne pas le diffuser.

<a id="rust"></a>

## 🦀 Version 2 : réécriture en Rust

Depuis la version 2.0.0, MiniDébit est écrit en Rust, directement sur l’API Windows (crate [`windows`](https://crates.io/crates/windows)) avec un dessin GDI+, sans bibliothèque d’interface intermédiaire. Elle remplace la version C# / WinForms (1.2.8), dont elle reprend toutes les fonctions, les réglages (`%LOCALAPPDATA%\MiniDebit\settings.json`) et l’historique (`traffic.sqlite`, même format) : rien n’est à convertir. Le code C# reste consultable dans l’historique git du dépôt.

| | Version 1.2.8 (C#) | Version 2.0.0 (Rust) |
|---|---|---|
| Exécutable | environ 52 Mo | environ 0,8 Mo |
| Mémoire privée | environ 21 Mio | environ 5 Mio |
| Mémoire de travail | environ 78 Mio | environ 25 Mio |
| Processeur | environ 1,4 % d’un cœur | environ 0,2 % d’un cœur |

Ces valeurs viennent du diagnostic de 32 secondes (`--smoke-report`) lancé sur le même PC, avec le profil livré et une mesure par seconde. Elles varient selon l’ordinateur et le trafic : la version 1.2.8 n’a été mesurée qu’une fois, et les essais de la version Rust ont donné entre 0 et 0,7 % d’un cœur, avec un essai isolé à 1,3 %.

Ce qui diffère de la version 1.2.8 :

- **IPv4 publique** : la version 1.2.8 liait sa requête à la carte mesurée ; la version 2 ne demande l’adresse que si la carte mesurée porte la route par défaut de Windows, et n’affiche rien sinon.
- **Fenêtres** : les angles du widget et de la fenêtre Consommation sont lissés. La fenêtre des paramètres ne bloque pas le widget pendant qu’elle est ouverte, et garde l’échelle de l’écran où elle s’ouvre.
- **Paramètres** : les champs numériques n’affichent pas de séparateur de milliers ; dans l’onglet Historique, l’état de l’enregistrement affiché est celui de l’ouverture de la fenêtre.
- **Reprise du graphique** : une lecture de l’historique encore en cours est abandonnée après « Remettre les compteurs à zéro ».
- **Export CSV du graphique** : horodatage à la milliseconde.
- **Dépendance** : SQLite et le composant HTTP sont ceux de Windows 10 / 11 ; l’exécutable ne démarre pas sur un Windows plus ancien.

Avant le remplacement, il a été vérifié, sur des bases d’essai et sur une copie de la base réelle, que la version 1.2.8 relit et complète une base écrite par la version 2, et inversement, sans perte ni modification des mesures déjà présentes. Les versions 2.0.0-alpha.3 à alpha.5 ont été essayées en réel à côté de la version 1.2.8 sans défaut constaté.

Restent à confirmer à l’usage : l’enregistrement sur plusieurs jours avec sa purge quotidienne, la case « Lancer MiniDébit avec Windows » suivie d’un vrai démarrage de Windows, la conversion d’une vraie base à l’ancien format (essayée seulement sur une base d’essai) et les écrans réglés à plus de 100 %.

<a id="licence"></a>

## 📄 Licence

MiniDébit est distribué sous licence [MIT](LICENSE).
