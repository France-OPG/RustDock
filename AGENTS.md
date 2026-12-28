# RustDock — consignes de travail

Projet : dock Windows natif en Rust (Win32 + tiny-skia), éditeur **France-OPG**
(fopg.fr / rustdock.fopg.fr), dépôt GitHub `France-OPG/RustDock`.

## Règles générales

- Interface **en français par défaut**, anglais disponible (`util::pick(lang, fr, en)`).
- Fenêtre de paramètres : Win32 classique, fond `#141414`, palette neutre, 680×740 logique ;
  elle ne se ferme jamais lors d'un changement d'application.
- Après chaque modification : `cargo test`, `tools\build-setup.ps1`, mise à jour du README
  et des captures si nécessaire, commit git, relance de l'application réelle et vérification.
- Ne jamais utiliser de configuration de démonstration pour les captures « état actuel » :
  capturer la configuration par défaut (`assets/conf-default.rudo`) en thème sombre.
- **Environnement des captures** : fond d'écran Windows 11 sombre par défaut
  (`C:\Windows\Web\Wallpaper\Windows\img19.jpg`) et barre des tâches Windows 11 par défaut,
  c'est-à-dire **sans Open-Shell ni ExplorerPatcher** (arrêter `StartMenu.exe` d'Open-Shell,
  passer `HKCU\Software\ExplorerPatcher\OldTaskbar` à `0` puis redémarrer `explorer.exe`).
  Sur cette machine, sauvegarder puis rétablir le fond d'écran, `OldTaskbar` et Open-Shell
  après les captures ; ce sont les mêmes fond et barre que les captures historiques.
- Ne pas exposer le nom de compte Windows dans les captures publiques (pixelliser ou utiliser
  un dossier neutre, ex. `C:\Users\Public\RustDockShots` en `--data-dir`) ; ne pas capturer
  le menu Démarrer sans flouter nom/prénom/photo.
- Captures dans `assets/screenshots/` (référencées par `README.md`). Les captures d'écran
  sont toutes à refaire ensemble (dock, onglets, boîtes de dialogue) pour rester cohérentes.

## Versions

Schéma **`majeur.mineur.correctif`** (ex. `0.0.2`) :

- `majeur` / `mineur` : uniquement quand l'auteur l'indique ;
- `correctif` : avance à chaque publication.

`0.0.1` = création du dépôt GitHub ; `0.0.2` = configuration par défaut, logo, mises à jour
et setup ; `0.0.3` = icônes par écran, réorganisation dans Applications, masquage complet
avec raccourci clavier. Version actuelle : `0.0.3`.

## Workflow `#pubgit`

Quand l'auteur envoie **`#pubgit`** :

1. **Toujours lui demander le numéro de version** (`majeur.mineur.correctif`) avant de
   commencer.
2. Mettre à jour la version dans `Cargo.toml`, `README.md` (version actuelle, historique) et
   recapturer `assets/screenshots/screenshot-settings-about.png` (elle affiche la version).
3. Lancer `cargo test` puis `tools\build-setup.ps1` :
   - construit `target\release\rustdock.exe` et le stub `rustdock-setup.exe` ;
   - génère `dist\RustDock.exe` et le setup auto-extractible
     `dist\RustDock-Setup-<version>.exe` (stub + application + remorque `RDSETUP2` /
     longueur / FNV-1a) ;
   - la version est intégrée aux propriétés Windows et à l'interface.
4. Vérifier le setup : installation neuve, mise à jour d'une installation existante
   (application en cours d'exécution), désinstallation.
5. Commiter et fournir un **titre** et une **description** pour le commit / la release GitHub.
   Assets à joindre à la release : `dist\RustDock.exe` (renommé `RustDock.exe`, pour la mise
   à jour automatique intégrée) et `dist\RustDock-Setup-<version>.exe` (installation neuve /
   mise à jour manuelle).

Le setup détecte seul s'il doit installer (RustDock absent) ou mettre à jour (installation
existante dans `%LOCALAPPDATA%\Programs\RustDock` ou le dossier du registre), conserve
`%APPDATA%\RustDock`, crée les raccourcis et l'entrée « Applications et fonctionnalités »,
et copie en `RustDock-Uninstall.exe` un désinstalleur.
