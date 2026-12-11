# Documentation du projet

À chaque mise à jour de MiniDébit, maintenir un README.md moderne et exact, conformément à la demande de l’utilisateur.

- Conserver la bannière locale, la présentation soignée, les badges de version et de plateforme, la navigation, la table des matières cliquable et les tableaux utiles. Actualiser la table des matières lorsque les sections changent.
- Actualiser les fonctionnalités, les réglages par défaut, les instructions et les captures lorsque le comportement correspondant change.
- Utiliser uniquement des versions, résultats et caractéristiques vérifiés ; ne pas inventer un statut CI, une licence ou un lien de dépôt.
- Conserver les explications utiles et regrouper les détails longs dans des sections repliables si cela facilite la lecture sur GitHub.
- Une modification documentaire seule ne nécessite pas une nouvelle version ni une relance du widget.

# Livraison

MiniDébit est écrit en Rust (`rust\`). L’utilisateur le fait tourner au quotidien depuis `dist\MiniDebit.exe`, avec ses données réelles dans `%LOCALAPPDATA%\MiniDebit\` (`settings.json`, `traffic.sqlite`).

- Version : `version` de `rust\Cargo.toml`, à incrémenter à chaque version livrée ; elle apparaît dans le menu, le titre de la fenêtre des paramètres, les propriétés de l’exécutable et le badge du README.
- Publication : `build.ps1 -Test` lance les tests puis régénère `dist`, qui ne contient que l’exécutable unique `MiniDebit.exe`, sans README ni visuels. Il refuse de publier si MiniDébit tourne depuis `dist` : demander l’accord de l’utilisateur avant de le fermer (`scripts\fermer-minidebit.ps1`), puis le relancer.
- Vérification : `scripts\verifier-rust.ps1` (diagnostics, à côté du widget en fonctionnement), puis regarder les captures de `resultats\rust` : un code de sortie 0 ne prouve pas qu’elles sont complètes.
- Captures du README, à refaire à chaque version car le titre de la fenêtre des paramètres contient la version : copier depuis `resultats\rust` vers `docs` — `parametres-general.png` → `settings.png`, `parametres-graphique.png` → `settings-graph.png`, `parametres-debits.png` → `settings-rates.png`, `parametres-historique.png` → `settings-history.png`, `parametres-cadre.png` → `settings-frame.png`, `parametres-texte-max.png` → `settings-max.png`, `consommation-month.png` → `usage.png`, `widget-demo.png` → `widget-modern.png`, `widget-demo-survol.png` → `widget-modern-hover.png`. Ces captures sont faites sur des données de démonstration et n’affichent pas le nom de session Windows.

# Données de l’utilisateur

- Les essais n’écrivent jamais dans `%LOCALAPPDATA%\MiniDebit\`, dans la vraie `traffic.sqlite` ni dans la vraie clé `Run` : diagnostics avec `--history-db` sur une base jetable ou une copie, lancement normal d’essai avec `--data-dir dossier`, `scripts\verifier-instance-unique.ps1` toujours avec `-DataDir`.
- Copier la base en cours d’usage par l’API de sauvegarde de SQLite (`scripts\base-essai-rust.py copier`), jamais par une copie de fichier brute.
- `resultats\` est ignoré par git ; `resultats\rust\smoke.json` contient l’IPv4 publique du poste : ne jamais le versionner ni la citer.
