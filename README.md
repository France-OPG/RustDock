# RustDock

**Le dock Windows natif, open source et léger — écrit en Rust.**

RustDock est une réécriture moderne de l'esprit RocketDock / Nexus Dock : un dock flottant
sur le bureau (bas, haut, gauche ou droite, sur un ou plusieurs écrans, chaque écran ayant sa
propre position, ses propres coins arrondis et ses propres réglages d'icônes), avec zoom au
curseur qui fait surgir l'icône hors du dock, icônes haute résolution, indicateurs
d'applications en cours, étiquettes, réorganisation par glisser-déposer dans les paramètres,
thèmes dont un thème personnalisé avec couleur de fond au choix, auto-masquage complet
réveillé par un raccourci clavier global et une fenêtre de paramètres classique à onglets,
toujours au-dessus du dock.

Pas de WebView, pas d'Electron, pas de .NET : une fenêtre Win32 `layered` (transparence
par pixel) et un rendu logiciel anti-aliasé avec [`tiny-skia`](https://github.com/linebender/tiny-skia).

![RustDock - dock par défaut en thème Sombre, survol de Paint](assets/screenshots/screenshot-dock-hover.png)

> Toutes les captures ci-dessous sont réalisées sur la configuration par défaut actuelle
> (`conf-default.rudo`, thème Sombre), celle du premier lancement ; seules les captures
> d'options (menu de langue, modes par écran, masquage complet) montrent l'option concernée
> activée.

| Paramètres — Général (FR) | Settings — General (EN) | Langue (menu déroulant) |
| --- | --- | --- |
| ![Paramètres, onglet Général : langue, configuration, comportement](assets/screenshots/screenshot-settings.png) | ![Settings, General tab](assets/screenshots/screenshot-settings-en.png) | ![Menu déroulant de la langue : Français / English](assets/screenshots/screenshot-settings-language.png) |

| Applications — liste par défaut | Applications — séparateur | Applications — groupe, Corbeille et horloge |
| --- | --- | --- |
| ![Applications : poignées de réordonnancement, Menu Démarrer, Séparateur, Explorateur, Bloc-notes, Calculatrice, Paint, Outil Capture d'écran et les 7 boutons d'ajout](assets/screenshots/screenshot-settings-applications.png) | ![Applications : ligne Séparateur avec sa poignée et sa croix](assets/screenshots/screenshot-settings-separator.png) | ![Applications : fin de la liste avec Sécurité Windows, Paramètres, Panneau de configuration, Windows App, Séparateur, Corbeille et Horloge](assets/screenshots/screenshot-settings-applications-group.png) |

| Ajouter une application — liste | Liste défilée (barre de défilement) | Recherche « chrome » |
| --- | --- | --- |
| ![Boîte Ajouter une application : barre de recherche, liste complète et barre de défilement](assets/screenshots/screenshot-settings-add.png) | ![Liste Ajouter une application défilée avec la barre de défilement](assets/screenshots/screenshot-settings-add-scroll.png) | ![Recherche « chrome » proposant Google Chrome](assets/screenshots/screenshot-settings-add-search.png) |

| Recherche « paint » — Microsoft Store | Sauvegarder — choix | Paramètres — À propos |
| --- | --- | --- |
| ![Recherche « paint » proposant Paint 3D du Microsoft Store](assets/screenshots/screenshot-settings-store-apps.png) | ![Boîte de dialogue Sauvegarder la configuration](assets/screenshots/screenshot-settings-save.png) | ![Paramètres, onglet À propos : logo RD, version 0.0.3, projet France-OPG et mises à jour GitHub](assets/screenshots/screenshot-settings-about.png) |

| Modifier une application (nom, chemin, icône) | Modifier le groupe Windows App | Retirer du dock — confirmation |
| --- | --- | --- |
| ![Boîte Modifier l'application Explorateur](assets/screenshots/screenshot-settings-app-edit.png) | ![Boîte Modifier le groupe Windows App et ses 12 applications](assets/screenshots/screenshot-settings-group-edit.png) | ![Confirmation Retirer « Explorateur » du dock](assets/screenshots/screenshot-settings-remove-confirm.png) |

| Paramètres — Icône | Paramètres — Position | Paramètres — Style |
| --- | --- | --- |
| ![Paramètres, onglet Icône : mode Mêmes icônes partout, taille 50 px, zoom ×1.80, rayon 3.0, espacement 10 px, indicateur Aucun](assets/screenshots/screenshot-settings-icon.png) | ![Paramètres, onglet Position : Écran 1 en Haut, marge 0 px, À l'arrière plan](assets/screenshots/screenshot-settings-position.png) | ![Paramètres, onglet Style : thème Sombre, coins 20 px, opacité 50 %](assets/screenshots/screenshot-settings-style.png) |

| Paramètres — Icône : icônes différentes selon l'écran | Paramètres — Masquage complet et raccourci |
| --- | --- |
| ![Paramètres, onglet Icône en mode Icônes différentes selon l'écran : chips Écran 1 / 2 / 3 et curseurs propres à l'écran choisi](assets/screenshots/screenshot-settings-icon-per-screen.png) | ![Paramètres, onglet Général : Masquer automatiquement coché, Cacher complètement le dock coché, champ Raccourci d'affichage Win + Alt](assets/screenshots/screenshot-settings-fullhide.png) |

Dock par défaut (configuration `conf-default.rudo` embarquée : haut de l'écran, menu Démarrer,
applications, groupe « Windows App », corbeille et horloge) :

![Dock RustDock par défaut en haut de l'écran](assets/screenshots/screenshot-dock-default.png)

| Dock au repos | Survol (zoom, sans étiquette par défaut) | Menu du groupe « Windows App » |
| --- | --- | --- |
| ![Dock par défaut au repos, thème Sombre](assets/screenshots/screenshot-dock.png) | ![Survol de Paint : icône agrandie et voisines qui grossissent](assets/screenshots/screenshot-dock-hover.png) | ![Menu du groupe Windows App ouvert sous le dock en haut, icônes seules](assets/screenshots/screenshot-dock-group-menu.png) |

Groupe « Windows App », Corbeille et horloge en détail :

![Détail du dock : Paramètres, Windows App, Corbeille et horloge](assets/screenshots/screenshot-dock-group.png)

---

## Pourquoi RustDock ?

| | RocketDock | RustDock |
| --- | --- | --- |
| Dernière mise à jour | 2008 | 2026, code ouvert |
| Licence | propriétaire | MIT |
| Code | fermé | Rust, ~21 000 lignes lisibles |
| Rendu | GDI / images | `tiny-skia` anti-aliasé, icônes 256 px |
| Transparence | par pixel | par pixel (`UpdateLayeredWindow`) |
| Thèmes | dossiers d'images | 3 thèmes intégrés (Sombre `#141414`, Clair `#FFFFFF`, Personnalisé uni ou dégradé) + opacité réglable |
| Auto-masquage | oui | oui, avec poignée de révélation |
| Paramètres | boîte de dialogue | fenêtre classique à 6 onglets, FR/EN, palette neutre |
| Mémoire observée | ~15-25 Mo | ~25-33 Mo (working set), ~13-14 Mo (privé) |
| CPU au repos | ~0 % | ~0 % (aucun timer de rendu quand rien ne bouge) |

Mesures faites sur la machine de développement (Ryzen 7, 1920×1080, 100 %) :
sur un scénario de test de ~12 s (ouverture des paramètres, changement de thème,
déplacement du dock, auto-masquage, survol), le processus a consommé **~0,4 s de CPU**
au total et reste sous **35 Mo** de mémoire de travail.

## Fonctionnalités (v0.0.3)

- **Dock** : sur les **4 bords** de l'écran (bas, haut, gauche, droite), centré, marge
  réglable, icônes 28–100 px. Avec une marge de **0 px**, le dock est collé au bord de la
  zone de travail (juste au-dessus de la barre des tâches).
- **Multi-écrans** : RustDock interroge Windows et liste tous les écrans détectés
  (**Écran 1, Écran 2, Écran 3, …** selon les écrans branchés). Chaque écran a sa **case à
  cocher** pour afficher ou masquer le dock dessus (un dock par écran coché), et un clic sur
  la ligne choisit l'écran à régler. La **position est indépendante par écran** : par exemple
  *Haut* sur l'écran 1 et *Droite* sur l'écran 2. Les écrans sont réénumérés au démarrage et
  à chaque changement d'affichage (nom, zone de travail et DPI propres à chaque moniteur).
- **Arrondi des coins** : les **4 coins du dock** (haut gauche, haut droit, bas droit, bas
  gauche) se règlent séparément de 0 à 60 px, et **indépendamment pour chaque écran** (un
  dock vertical à droite avec d'autres coins qu'un dock en haut à gauche, etc.).
- **Niveau (comme « Level » de RocketDock)** : **À l'arrière plan** (par défaut, le dock se
  glisse derrière les fenêtres, sur le bureau, et y reste même après un clic ou un menu) ou
  **Au premier plan** (toujours au-dessus de toutes les fenêtres). Le réglage s'applique à
  tous les écrans. Dans les deux cas, la **fenêtre de paramètres reste toujours au-dessus du
  dock** (en niveau « Au premier plan », c'est la seule fenêtre autorisée à passer devant
  lui) : ses onglets et sa croix restent cliquables même lorsqu'elle recouvre le dock.
- **Applications : mêmes partout ou une liste par écran** : en mode multi-écrans, l'onglet
  Applications propose **« Mêmes applications partout »** (défaut : un seul jeu d'applis pour
  tous les docks) ou **« Une liste par écran »** (chaque dock a son propre jeu et son propre
  ordre ; des chips Écran 1 / 2 / 3… choisissent le dock en cours de réglage). La liste
  n'affiche que les applications réellement présentes sur le dock réglé, avec pour chacune
  un **engrenage** (modifier l'application) et une **croix** (la retirer du dock, avec
  confirmation). Chaque ligne commence par une **poignée à 6 points** (infobulle
  « Glisser pour réordonner ») : **glisser-déposer la poignée** réordonne la liste — et le
  dock correspondant — en direct, que ce soit la liste commune ou celle de l'écran réglé ;
  l'ordre est enregistré immédiatement.
- **Réglages d'icônes : mêmes partout ou différents selon l'écran** : l'onglet Icône propose
  en haut **« Mêmes icônes partout »** (défaut) ou **« Icônes différentes selon l'écran »**
  (avec des chips Écran 1 / 2 / 3… pour choisir l'écran réglé). En mode indépendant, la
  **taille des icônes**, le **zoom au survol**, le **rayon du zoom** et l'**espacement** se
  règlent séparément pour chaque écran ; chaque dock applique les réglages de son propre
  écran, plafonnés selon la largeur disponible sur cet écran et le nombre d'éléments de son
  dock. L'écran choisi dans l'onglet Icône est **indépendant** de celui des onglets Position
  / Style / Applications : changer l'un ne change pas l'autre. Basculer de mode recopie les
  réglages courants (comme pour les applications) : en passant à « Icônes différentes selon
  l'écran », chaque écran reçoit une copie des réglages communs ; en revenant à « Mêmes
  icônes partout », les réglages de l'écran choisi deviennent communs.
- **Modifier une application** : l'engrenage ouvre une boîte où l'on change le **nom
  affiché**, le **chemin** (fichier, dossier, raccourci, URL — avec bouton « Parcourir… »)
  et l'**icône personnalisée** (bouton « Choisir… » ; champ vide = icône d'origine). Saisie
  au clavier : Retour arrière, Tab entre champs, Entrée pour enregistrer, Ctrl+V pour coller,
  Échap pour annuler.
- **Suppression avec confirmation** : la croix demande « Retirer “X” du dock ? » (Oui / Non,
  Non par défaut) avant de supprimer l'élément du dock réglé.
- **Groupes personnalisés (raccourcis / dossiers de lancement)** : bouton **« Créer un
  groupe… »** dans Applications. On donne un nom, une icône facultative et on ajoute les
  applications voulues (menu Démarrer ou fichier/raccourci du système) ; on peut ensuite les
  retirer ou en ajouter à tout moment via l'engrenage du groupe. Sur le dock, le groupe
  apparaît comme une **icône de dossier** (aperçu des applications qu'il contient) ; un clic
  ouvre un **menu dessiné avec le thème du dock** (mêmes couleurs/dégradé que le fond du dock,
  même opacité, coins arrondis repris du dock, bordure et reflet assortis, texte clair ou
  sombre selon le thème — Sombre, Clair, Personnalisé) listant les applications. **Par défaut
  le menu n'affiche que les icônes** (colonne compacte) ; l'option « Afficher le nom dans les
  dossiers » (Paramètres → Général, décochée par défaut) ajoute le **nom** à côté de chaque
  icône. La ligne survolée est mise en évidence. Le menu s'ancre près de l'icône du groupe et
  **s'ouvre du côté intérieur de l'écran selon le bord du dock** (au-dessus pour un dock en
  bas, en dessous pour un dock en haut, à droite à gauche pour un dock latéral), reste dans la
  zone de travail, se ferme au clic extérieur (clic avalé) ou au clic droit, et défile à la
  molette s'il contient plus d'applications que la hauteur d'écran. **Réorganisation
  interne** : on peut aussi **glisser-déposer une application dans ce menu** pour la déplacer
  à l'intérieur du groupe — la ligne déplacée est mise en évidence pendant le glissement, le
  nouvel ordre est enregistré immédiatement (dans `children` du groupe, mode partagé ou liste
  par écran) et l'aperçu du dossier sur le dock est actualisé. Un clic sur une entrée (sans
  glissement) lance l'application correspondante — pratique pour regrouper Writer, Calc,
  Impress, etc. sous une seule icône. Dans la boîte « Modifier le groupe », **cliquer sur
  l'icône d'une application du groupe l'utilise comme icône du groupe** (pratique pour une
  application dont l'icône est facilement reconnaissable) ; « Choisir… » reste disponible
  pour une image ou une icône du système.
- **3 thèmes** : **Sombre** (par défaut, fond `#141414`), **Clair** (fond `#FFFFFF`) et
  **Personnalisé** — avec opacité du fond réglable. Le thème Personnalisé propose **une seule
  couleur** ou un **dégradé** entre deux couleurs (« Couleur 1 (haut) » et « Couleur 2
  (bas) ») ; la couleur se choisit dans un **sélecteur intégré et thémé** (carré
  saturation/valeur, bande de teinte, préréglages, aperçu avant/après, code hexadécimal,
  glisser-déposer, boutons Annuler / Valider) à la place de l'ancienne boîte Windows
  « Couleurs ». Les anciens thèmes Aero et Aurora ne sont plus proposés (les anciennes
  configurations qui les contiennent sont relues comme Sombre).
- **Zoom au curseur** : magnification fluide des icônes proches (facteur et rayon réglables).
  Par défaut, le fond du dock garde une hauteur fixe et **l'icône survolée surgit par-dessus**
  (style RocketDock) ; l'option « Agrandir le dock au survol » fait grandir tout le dock à
  la place.
- **Fond des icônes** : option « Fond derrière les icônes » (désactivée par défaut) pour
  ajouter une **plaque arrondie derrière chaque icône** du dock. La mention sous l'option
  indique que sa couleur est réglable dans le menu Style ; quand l'option est cochée, une
  section **« Plaque derrière les icônes »** apparaît dans l'onglet **Style** avec la couleur
  de la plaque (sélecteur intégré). Décochée, cette section n'apparaît pas.
- **Icônes nettes** : extraction directe 256 px des exécutables (`SHDefExtractIconW`, sans
  badge de raccourci), icônes 256 px des applications du **Microsoft Store** via
  `IShellItemImageFactory` (dossier `shell:AppsFolder`), **icônes de dossiers / emplacements
  shell 256 px par `IShellItemImageFactory`** (Documents, Téléchargements, Images, Corbeille…
  sans les petites flèches bleues de raccourci), icônes personnalisées PNG / ICO / JPG / BMP
  / WebP.
- **Ajouter des dossiers et la Corbeille** : le bouton **« Ajouter un dossier… »** (onglet
  Applications) ouvre un sélecteur de dossier Windows et ajoute le dossier au dock (bureau,
  Documents, dossier quelconque…). La boîte « Ajouter une application » propose aussi, à côté
  du menu Démarrer, du Microsoft Store et des applications, les **dossiers utiles de Windows**
  (Documents, Téléchargements, Images, Musique, Vidéos, Bureau) et la **Corbeille**
  (`shell:RecycleBinFolder`), cherchables comme le reste (« corbeille », « documents »…).
  Les dossiers glissés-déposés sur le dock fonctionnent aussi et n'affichent plus les flèches
  de raccourci. **Corbeille vivante** : son icône sur le dock suit l'état réel de la Corbeille
  — pleine ou vide — et se **rafraîchit automatiquement** (vérification environ une fois par
  seconde via `SHQueryRecycleBinW`, ré-extraction de l'icône du shell quand l'état change).
  **Glissez-déposez des fichiers ou dossiers sur l'icône de la Corbeille** pour les mettre à
  la Corbeille (réversible ; ils ne sont pas ajoutés au dock).
- **Applications du Microsoft Store / UWP** : la boîte **« Ajouter une application »**
  détecte aussi les applications empaquetées enregistrées dans Windows (`shell:AppsFolder`)
  — **Paint**, **Paint 3D**, **Outil Capture d'écran**, **Paramètres**, **Calculatrice**,
  **Bloc-notes**, **Photos**, **Pense-bêtes**, **Microsoft Store**, etc. — avec leur nom
  localisé et leur icône réelle, mélangées par ordre alphabétique aux raccourcis du menu
  Démarrer. Un clic les ajoute au dock (chemin `shell:AppsFolder\<AppUserModelID>`, nom
  conservé) et un clic sur l'icône du dock les lance. La boîte dispose d'une **barre de
  recherche instantanée** (nom ou chemin, insensible à la casse et aux accents : « parametres »
  trouve « Paramètres ») avec compteur de résultats, Retour arrière pour effacer, Ctrl+V pour
  coller, flèches Haut/Bas pour défiler et Échap pour fermer ; la **barre de défilement** à
  droite (liste « Ajouter une application » et liste de l'onglet Applications) se **clique et
  se glisse** à la souris, en plus de la molette. Leur **suivi « en cours »** fonctionne
  aussi : l'AppUserModelID est lu sur la fenêtre (`PKEY_AppUserModel_ID` via
  `SHGetPropertyStoreForWindow`, pour les applis hébergées par `ApplicationFrameHost` comme
  **Paramètres**) ou sur le processus (`GetApplicationUserModelId`, pour **Paint**, **Outil
  Capture d'écran**, **Bloc-notes**… lancés dans leur propre processus empaqueté).
  L'indicateur rond/barre s'affiche donc pour ces applications, et en mode barre des tâches
  un clic ramène leur fenêtre au premier plan ou la réduit.
- **Lancement — dock lanceur uniquement (par défaut)** : l'option « Utiliser le dock
  uniquement comme lanceur » (Paramètres → Général, **cochée par défaut**) fait que chaque
  clic sur une icône **ouvre une nouvelle instance** de l'application, même si elle est déjà
  ouverte (comme un lanceur). Si l'option est **décochée**, le dock agit comme une **barre des
  tâches / un dock macOS** : un clic ramène au premier plan, réduit ou restaure les fenêtres
  déjà ouvertes de l'application ; pour ouvrir malgré tout une nouvelle instance, le **menu
  contextuel** (clic droit sur l'icône) propose **« Nouvelle instance »**. L'application
  lancée est automatiquement mise au premier plan. Le suivi des fenêtres gère aussi les
  **applications lancées via un lanceur** (ex. Discord : la cible du raccourci est
  `...\Discord\Discord.exe` mais le processus réel est `...\Discord\app-1.0.x\Discord.exe`,
  ou les lanceurs Squirrel `Update.exe --processStart "App.exe"`) : le mode barre des tâches
  ramène bien leur fenêtre au premier plan / la réduit, et l'indicateur d'application en
  cours fonctionne pour elles.
- **Indicateur d'application en cours** (Paramètres → Icône) : trois styles —
  **Aucun** (**par défaut** : aucun indicateur), **Rond** (point, halo lumineux pour
  l'application active) ou **Barre (trait)** arrondi le long de l'icône — et deux positions :
  **Vers l'intérieur** (par défaut : de l'autre côté des icônes selon le bord du dock, soit
  **sous les icônes pour un dock en haut**, au-dessus pour un dock en bas, à droite pour un
  dock à gauche, à gauche pour un dock à droite) ou **Vers le bord de l'écran** (entre les
  icônes et le bord, comme auparavant). L'indicateur suit le zoom de l'icône survolée et
  s'affiche aussi pour les applications passées par un lanceur (Discord, etc.).
- **Noms au survol** : l'option « Afficher le nom au survol » (décochée/cochée dans Général)
  affiche le nom de l'application dans une bulle au survol des icônes du dock ; l'option
  distincte « Afficher le nom dans les dossiers » (décochée par défaut) fait de même dans le
  menu d'un groupe.
- **Animation de lancement** : petit rebond de l'icône.
- **Réorganisation** : glisser-déposer les icônes (sauf si « Verrouiller les icônes » est actif) ;
  dans le menu d'un groupe, glisser une application pour la réordonner à l'intérieur du groupe.
- **Ajout** : glissez un fichier / raccourci / dossier sur le dock, cliquez sur le bouton « + »
  d'un dock vide, ou passez par le menu contextuel / les paramètres. Un fichier déposé sur
  l'icône de la Corbeille part à la Corbeille au lieu d'être ajouté au dock.
- **Séparateurs** : le bouton **« Ajouter un séparateur »** (onglet Applications) insère un
  **trait discret** entre deux groupes d'icônes sur le dock (vertical pour un dock horizontal,
  horizontal pour un dock vertical). Un séparateur ne lance rien ; il peut être **glissé-déposé**
  le long du dock comme une icône (ou déplacé / retiré par clic droit → « Déplacer à gauche /
  à droite », « Retirer du dock »). Dans la liste Applications, il apparaît comme
  **« Séparateur · Sépare deux groupes d'icônes sur le dock »** avec une croix (pas
  d'engrenage). Il est enregistré dans `config.json` avec `"separator": true`.
- **Menu Démarrer de Windows** : le bouton **« Ajouter le menu Démarrer »** (onglet
  Applications) place sur le dock le **logo Windows** (quatre carrés bleus). Un clic sur
  l'icône **ouvre (ou ferme) le menu Démarrer de Windows** (pression de la touche Windows
  envoyée par `keybd_event`) ; le clic droit propose « Ouvrir le menu Démarrer », déplacer et
  retirer. Un seul bouton Démarrer à la fois (un second clic sur le bouton d'ajout fait
  simplement défiler la liste jusqu'à lui). Enregistré avec `"start_menu": true`.
- **Horloge** : le bouton **« Ajouter une horloge »** (onglet Applications) ajoute un widget
  **tuile arrondie** sur le dock affichant l'**heure** (`HH:MM`) et le **jour + quantième**
  (« sam. 26 » en français, « Sat 26 » en anglais). L'heure locale vient de `GetLocalTime` et
  le dock se redessine **à chaque changement de minute** ; la tuile suit le zoom comme les
  icônes, s'adapte au thème clair/sombre, et apparaît dans la liste Applications avec une
  icône de cadran (croix pour la retirer, pas d'engrenage). Enregistrée avec `"clock": true`.
- **Logo officiel et configuration par défaut** : le logo RustDock (carré noir « RD » et bande
  de six pastilles colorées, fourni par France-OPG) est utilisé pour l'icône de l'exécutable,
  la zone de notification, la barre de titre des paramètres et l'onglet À propos. La
  configuration par défaut complète est embarquée depuis `assets/conf-default.rudo` : elle est
  appliquée au **tout premier lancement** et par **« Réinitialiser »** (réglages **et**
  applications — voir « Configuration par défaut »).
- **Mises à jour automatiques depuis GitHub** : RustDock vérifie au lancement puis **toutes les
  30 minutes** si une release plus récente est publiée sur
  [`France-OPG/RustDock`](https://github.com/France-OPG/RustDock). Si c'est le cas, une
  **notification Windows** apparaît (un clic ouvre Paramètres → À propos) et l'onglet
  **À propos** propose **« Installer la mise à jour »** : téléchargement de l'exécutable de la
  release, remplacement de l'ancien et redémarrage automatique (voir « Mises à jour »).
- **Menu contextuel** par clic droit sur une icône : ouvrir, **nouvelle instance** (en mode
  barre des tâches), exécuter en tant qu'administrateur, ouvrir l'emplacement, changer
  l'icône, récupérer l'icône d'origine, déplacer, retirer.
- **Auto-masquage** : le dock s'efface après un délai et réapparaît quand la souris touche
  la petite poignée en bord d'écran. Option **« Cacher complètement le dock »** (dans
  Général, visible quand « Masquer automatiquement » est coché) : le dock **et sa poignée**
  disparaissent, aucune zone au bord de l'écran ne le rappelle ; seul le **raccourci clavier
  global** le réaffiche. Par défaut **Win + Alt**, personnalisable dans le champ
  **« Raccourci d'affichage »** (cliquez sur le champ puis appuyez sur votre combinaison :
  au moins deux modificateurs seuls comme `Win + Alt`, ou au moins un modificateur et une
  touche comme `Ctrl + Alt + D`, `Win + Maj + F9` ; Échap annule la saisie). Une fois
  affiché au clavier, le dock reste visible tant que la souris ne l'a pas survolé, puis se
  masque à nouveau après le délai dès qu'elle en sort ; le même raccourci le cache
  immédiatement. Le raccourci est actif uniquement quand le masquage complet est coché.
- **Paramètres** : vraie fenêtre Windows (cadre et barre de titre classiques, présente dans
  la barre des tâches), fond uni `#141414`, accents neutres blanc/gris, textes agrandis,
  **6 onglets** en haut. La fenêtre **reste ouverte quand on passe à une autre application** :
  elle ne se ferme que par sa croix (ou Échap). Pas de pied de fenêtre. Elle **reste
  toujours au-dessus du dock**, y compris quand celui-ci est au niveau « Au premier plan ».
  - **Général** : **langue** (menu déroulant Français / English) tout en haut, puis
    **configuration `.rudo`** (boutons « Sauvegarder » et « Importer », avec boîte de dialogue
    de choix), puis **comportement** dans cet ordre : « Démarrer avec Windows », « Utiliser le
    dock uniquement comme lanceur » (cochée par défaut), « Afficher le nom au survol »,
    « Afficher le nom dans les dossiers » (décochée par défaut), « Verrouiller les icônes »,
    puis **« Masquer automatiquement »**. Ces options **n'apparaissent que si « Masquer
    automatiquement » est coché** (décochées, elles sont masquées et non cliquables) : le
    curseur **« Délai avant masquage »** et sa note, l'interrupteur **« Cacher complètement
    le dock »** (dock et poignée masqués, aucune zone de rappel au bord) et, quand celui-ci
    est coché, le champ **« Raccourci d'affichage »** (combinaison en cours, ex. `Win + Alt` ;
    clic puis frappe de la combinaison, Échap pour annuler) avec sa note d'aide ;
  - **Icône** : en haut, deux boutons de mode **« Mêmes icônes partout »** (défaut) /
    **« Icônes différentes selon l'écran »** ; en mode indépendant, des chips Écran 1 / 2 / 3…
    choisissent l'écran réglé (sélection indépendante de l'onglet Position). Puis les quatre
    curseurs **taille, zoom au survol, rayon du zoom, espacement**, appliqués à la portée
    choisie (réglages communs ou écran sélectionné), puis options « Fond derrière les
    icônes » (mention : plaque derrière chaque icône, couleur réglable dans le menu Style)
    et « Agrandir le dock au survol ». Les curseurs **Taille des icônes** et **Espacement**
    sont **plafonnés dynamiquement** selon la largeur de l'écran réglé et le nombre d'éléments
    de son dock : le curseur s'arrête à la valeur maximale qui tient à l'écran, et la note
    sous les curseurs affiche alors « Limite atteinte : augmenter plus ferait déborder le dock
    de l'écran. » (sinon « Taille des icônes et espacement sont plafonnés pour que le dock
    tienne sur l'écran. »). Une configuration trop grande est ramenée à la limite à
    l'ouverture des paramètres. Enfin **Indicateur d'application en cours** : boutons
    **Aucun** (défaut), **Rond**, **Barre (trait)**, et position **Vers le bord de l'écran** /
    **Vers l'intérieur** (défaut) ;
  - **Position** : liste des **écrans détectés** (Écran 1, 2, 3…) avec une **case à cocher**
    par écran pour y afficher le dock (au moins un écran reste coché) ; la ligne encadrée
    indique l'écran en cours de réglage pour Position, Style et Applications (l'onglet Icône
    a son propre écran). En dessous : 4 boutons **Bas / Haut / Gauche / Droite** appliqués à
    cet écran uniquement, la **marge** commune avec le bord (0 = collé au bord de la zone de
    travail), puis **Niveau** : **Au premier plan** ou **À l'arrière plan** (défaut) ;
  - **Style** : **3 thèmes** dans l'ordre **Sombre** (défaut, fond `#141414`), **Clair**
    (fond `#FFFFFF`), **Personnalisé**. Quand **Personnalisé** est sélectionné, un bloc
    apparaît sous les cartes : boutons **« Une couleur »** / **« Dégradé »**, puis la ligne
    **« Couleur du fond »** ou les deux lignes **« Couleur 1 (haut) »** et **« Couleur 2
    (bas) »** (pastille + code `#rrggbb` + « Modifier… »). Un clic ouvre le **sélecteur de
    couleur intégré** (thémé comme les paramètres) : carré saturation/valeur, bande de teinte,
    préréglages, aperçu courant / avant, code hexadécimal, glisser-déposer, **Annuler**
    (restaure la couleur d'origine) et **Valider** (enregistre) ; Échap annule, Entrée valide,
    l'aperçu sur le dock est mis à jour en direct. Ce bloc n'apparaît pas pour Sombre / Clair.
    Puis **Arrondi des coins** : chips Écran 1 / 2 / 3… pour choisir l'écran, et 4 curseurs
    indépendants (coin haut gauche, haut droit, bas droit, bas gauche, 0–60 px) ; **Fond** :
    opacité. Si « Fond derrière les icônes » est coché dans l'onglet Icône, une section
    **« Plaque derrière les icônes »** apparaît sous l'opacité avec la couleur de la plaque
    (même sélecteur intégré) ; décochée, cette section n'apparaît pas ;
  - **Applications** : en haut, deux boutons de mode : **« Mêmes applications partout »**
    (défaut) ou **« Une liste par écran »** (avec chips Écran 1 / 2 / 3… pour choisir le dock
    réglé). Passer de l'un à l'autre **conserve toute la configuration** : en passant à « Une
    liste par écran », chaque écran reçoit une copie de la liste commune courante (les
    anciennes listes indépendantes obsolètes ne réapparaissent pas) ; en revenant à « Mêmes
    applications partout », la liste de l'écran réglé devient la liste commune — **les groupes
    multiples, séparateurs, horloge et menu Démarrer sont conservés** (la déduplication
    identifie désormais les groupes par leur nom et leurs enfants, et ne fusionne plus les
    séparateurs). La liste montre les éléments présents sur le dock réglé (icône, nom, chemin
    — « Groupe · n application(s) » pour un groupe, « Séparateur », « Menu Démarrer »,
    « Horloge » pour les éléments spéciaux), précédée d'une **poignée de glisser-déposer**
    (6 points ; infobulle « Glisser pour réordonner ») qui permet de **réordonner les lignes
    à la souris** — le dock correspondant suit en direct et le nouvel ordre est enregistré —,
    avec, à droite de chaque ligne, un **engrenage** (modifier nom / chemin / icône, ou éditer
    un groupe ; pas pour séparateur / horloge / Démarrer) et une **croix** (retirer du dock
    après confirmation). Plus d'interrupteur activer/désactiver. En dessous, une grille de
    **sept boutons** sur trois rangées :
    **« Ajouter une application »** (liste complète du menu Démarrer, du Microsoft Store, des
    dossiers utiles de Windows et de la Corbeille : plusieurs centaines d'entrées dont Paint,
    Outil Capture d'écran, Paramètres, Documents, Corbeille…, **barre de recherche**
    instantanée par nom ou chemin, **barre de défilement cliquable et glissable** en plus de
    la molette, flèches du clavier, icônes chargées à la demande, clic pour ajouter au dock
    réglé), **« Ajouter un dossier… »** (sélecteur de dossier Windows) et **« Créer un
    groupe… »** (dossier de raccourcis personnalisé) sur la première rangée ; **« Rechercher
    dans le système… »** (explorateur de fichiers), **« Ajouter le menu Démarrer »** et
    **« Ajouter une horloge »** sur la deuxième ; **« Ajouter un séparateur »** (pleine
    largeur) sur la troisième ;
  - **À propos** : logo, version (`0.0.3`), projet **France-OPG** (fopg.fr ·
    rustdock.fopg.fr), lien GitHub, état des mises à jour avec boutons **« Vérifier les mises
    à jour »**, **« Installer la mise à jour »** (actif quand une release plus récente est
    publiée) et **« Voir sur GitHub »**, informations (rendu, mémoire, auteur, GitHub, dossier
    de configuration), bouton « Ouvrir le dossier de configuration » et bouton
    **« Réinitialiser »** (remet la configuration par défaut complète : réglages et
    applications).
- **Interface bilingue français / anglais** : la langue se règle dans Paramètres → Général →
  Langue (menu déroulant) ; elle s'applique à la fenêtre de paramètres, aux menus du dock et
  du tray, aux titres des boîtes de dialogue et aux infobulles du dock.
- **Zone de notification** : icône dans le tray, clic gauche pour afficher/masquer,
  clic droit pour le menu (paramètres, mises à jour…, ajouter, verrouiller, quitter).
- **Démarrage avec Windows** : case à cocher (clé `HKCU\...\Run`).
- **Mode portable** : un fichier `portable.txt` à côté de l'exécutable range la configuration
  dans `data\` à côté de l'exe.
- **Instance unique** : relancer `rustdock.exe` réveille l'instance existante (ouvre les
  paramètres, ou réaffiche le dock s'il était masqué).
- **Zéro télémétrie** : aucune donnée n'est collectée ni envoyée. Le binaire ne contacte que
  l'API GitHub du projet (`France-OPG/RustDock`) au lancement puis toutes les 30 minutes pour
  vérifier les mises à jour, et l'URL de téléchargement de la release lors d'une installation.

## Installation

### Setup d'installation / de mise à jour (recommandé)

Le setup autonome est généré par `tools\build-setup.ps1` dans
`dist\RustDock-Setup-0.0.3.exe` (et joint à chaque release GitHub). Le même fichier détecte
l'état de l'ordinateur :

- **RustDock n'est pas installé** → mode *Installation* : copie de `RustDock.exe` dans
  `%LOCALAPPDATA%\Programs\RustDock`, raccourci dans le menu Démarrer (et sur le Bureau si
  l'option est cochée), entrée **Applications et fonctionnalités** (registre
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RustDock` : éditeur France-OPG,
  version, icône, taille, liens), copie du setup en `RustDock-Uninstall.exe`, puis lancement
  de RustDock (option cochée par défaut). Aucun droit administrateur n'est demandé.
- **RustDock est déjà installé** → mode *Mise à jour* (ou *Réinstallation* si la version est
  déjà la même) : arrêt de l'instance installée, remplacement de l'exécutable, mise à jour
  des raccourcis et de l'entrée « Applications et fonctionnalités », **conservation de la
  configuration et des applications** (`%APPDATA%\RustDock`), relance de RustDock.
- **Désinstallation** : depuis Applications et fonctionnalités, ou en lançant
  `RustDock-Uninstall.exe` (ou `RustDock-Setup-…exe --uninstall`). Les raccourcis, l'entrée
  du registre, l'autostart `RustDock`, le programme et le désinstalleur sont retirés ; la
  configuration `%APPDATA%\RustDock` est conservée sauf si la case « Supprimer aussi ma
  configuration et mes applications » est cochée (ou `--purge-config`).

Le setup est une fenêtre sombre dédiée (GDI, sans dépendance) avec les options ci-dessus et
des boutons Installer / Mettre à jour / Désinstaller, Annuler, Fermer. Options silencieuses
(tests, déploiement) : `--silent`, `--no-launch`, `--install-dir <chemin>`,
`--no-shortcuts`, `--no-registry`, `--desktop-shortcut`, `--no-desktop-shortcut`,
`--purge-config`, `--uninstall`. Un journal est écrit dans `%TEMP%\RustDockSetup.log`.

### Mode portable / développement

```powershell
# depuis le dossier du projet
.\target\release\rustdock.exe
```

Au premier lancement, RustDock crée `%APPDATA%\RustDock\config.json` à partir de la
**configuration par défaut embarquée** (`assets/conf-default.rudo`) : dock en haut de l'écran
principal, menu Démarrer, séparateurs, applications (Explorateur, Bloc-notes, Calculatrice,
Paint, Outil Capture d'écran, Microsoft Store, Caméra, Terminal, Sécurité Windows, Paramètres,
groupe « Windows App », Corbeille) et horloge. Le bouton **« Réinitialiser »** de l'onglet
À propos réapplique exactement cette configuration (réglages et applications).

Options utiles :

```powershell
rustdock.exe --data-dir "D:\MonDock"   # dossier de configuration personnalisé
rustdock.exe --settings                # ouvre les paramètres au démarrage
rustdock.exe --version                 # affiche la version
rustdock.exe --help                    # aide
```

> L'exécutable n'est pas signé (pas de certificat) : SmartScreen peut afficher un
> avertissement au premier téléchargement. Vous pouvez le recompiler vous-même avec
> `tools\build-setup.ps1`.

## Utilisation

| Action | Geste |
| --- | --- |
| Lancer une application | Clic gauche sur son icône |
| Ramener / réduire une application | Clic gauche sur son icône (bascule) |
| Voir le nom | Survoler l'icône |
| Ajouter un élément | Glisser un fichier / raccourci / dossier sur le dock, ou clic droit → « Ajouter une application… » |
| Réordonner | Glisser une icône le long du dock ; dans le menu d'un groupe, glisser une application pour la déplacer dans le groupe |
| Menu d'une icône | Clic droit sur l'icône |
| Ajouter depuis un dock vide | Clic sur le bouton « + » |
| Ouvrir les paramètres | Clic droit sur le dock → « Paramètres », ou clic droit sur l'icône du tray |
| Afficher / masquer le dock | Clic gauche sur l'icône du tray |
| Quitter | Clic droit sur le dock ou le tray → « Quitter RustDock » |

## Configuration

Fichier : `%APPDATA%\RustDock\config.json` (ou `<data-dir>\config.json`, ou
`<dossier de l'exe>\data\config.json` en mode portable).

```jsonc
{
  "items": [
    { "path": "C:\\Windows\\explorer.exe", "name": "Explorateur" },
    { "path": "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe" },
    {
      "path": "C:\\Users\\moi\\Desktop\\Musique.lnk",
      "name": "Musique",
      "icon": "C:\\Mes icones\\musique.png",   // facultatif
      "args": "--mode mini"                    // facultatif
    },
    { "path": "https://example.com" },         // URL directe ou fichier .url
    { "path": "C:\\Windows\\System32\\charmap.exe" },
    {
      // Application du Microsoft Store / UWP : AppUserModelID après shell:AppsFolder\
      "path": "shell:AppsFolder\\Microsoft.Paint_8wekyb3d8bbwe!App",
      "name": "Paint"
    },
    {
      // Groupe personnalisé : icône de dossier sur le dock ouvrant un menu de ses apps.
      "path": "", "name": "Bureautique",       // "icon": "C:\\Mes icones\\bureau.png" facultatif
      "children": [
        { "path": "C:\\Program Files\\LibreOffice\\program\\swriter.exe", "name": "Writer" },
        { "path": "C:\\Program Files\\LibreOffice\\program\\scalc.exe", "name": "Calc" },
        { "path": "C:\\Program Files\\LibreOffice\\program\\simpress.exe", "name": "Impress" }
      ]
    },
    { "separator": true },                    // séparateur visuel (trait) entre deux groupes
    { "start_menu": true },                   // bouton logo Windows : ouvre le menu Démarrer
    { "clock": true },                        // widget horloge : heure + jour/quantième
    {
      // Corbeille : icône dynamique (pleine / vide), glisser-déposer = mise à la Corbeille.
      "path": "shell:RecycleBinFolder",
      "name": "Corbeille"
    }
  ],
  "icon_size": 54.0,            // 28 .. 100 (px logiques ; plafonné par l'écran et le nombre d'éléments)
  "zoom": 1.85,                 // 1.0 .. 3.0
  "zoom_radius": 2.5,           // rayon d'influence, en tailles d'icône
  "spacing": 10.0,              // 0 .. 40 (plafonné par l'écran et le nombre d'éléments)
  "edge_margin": 0.0,           // marge avec le bord de la zone de travail (0 = collé)
  "icon_plates": false,         // plaque arrondie derrière chaque icône
  "plate_color": "#1f2229",     // couleur de la plaque (#rrggbb), réglée dans l'onglet Style
  "expand_dock": false,         // true = le dock s'agrandit au survol au lieu du pop-out
  // Réglages indépendants par écran (un bloc par écran détecté, coché ou non).
  // Un nouvel écran branché est ajouté décoché ; il suffit de le cocher dans Paramètres.
  "screens": [
    {
      "device": "\\\\.\\DISPLAY3",      // nom Windows de l'écran (Écran 1 = principal)
      "enabled": true,                  // case à cocher : le dock est affiché sur cet écran
      "position": "top",                // "bottom" | "top" | "left" | "right"
      "radius_top_left": 0.0,           // arrondi des 4 coins, 0 .. 60 px logiques
      "radius_top_right": 60.0,
      "radius_bottom_right": 36.0,
      "radius_bottom_left": 12.0
    },
    {
      "device": "\\\\.\\DISPLAY1",
      "enabled": true,
      "position": "right",
      "radius_top_left": 45.0,
      "radius_top_right": 0.0,
      "radius_bottom_right": 60.0,
      "radius_bottom_left": 30.0
    }
  ],
  "custom_bg": "#2b2f3a",       // couleur de fond du thème "custom" (#rrggbb)
  "custom_bg2": "#141414",      // 2e couleur du dégradé "custom" (#rrggbb)
  "custom_gradient": false,     // true = dégradé custom_bg -> custom_bg2 ; false = une seule couleur
  "dock_level": "bottom",       // "bottom" (défaut, derrière les fenêtres) | "top" (au premier plan)
  "indicator_style": "none",    // indicateur d'app en cours : "none" (défaut) | "dot" | "bar"
  "indicator_side": "inner",    // "inner" (défaut : de l'autre côté des icônes selon le bord) | "edge"
  // Applications : true (défaut) = les mêmes sur tous les docks ; false = une liste par écran.
  "shared_apps": true,
  "screen_apps": [              // utilisé quand shared_apps vaut false
    {
      "device": "\\\\.\\DISPLAY3",
      "items": [
        { "path": "C:\\Windows\\explorer.exe", "name": "Explorateur" }
      ]
    },
    {
      "device": "\\\\.\\DISPLAY1",
      "items": [
        { "path": "C:\\Windows\\explorer.exe", "name": "Explorateur" },
        { "path": "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe" }
      ]
    }
  ],
  // Icônes : true (défaut) = mêmes réglages d'icônes sur tous les écrans ;
  // false = chaque écran a ses propres taille, zoom, rayon et espacement.
  "shared_icons": true,
  "screen_icons": [             // utilisé quand shared_icons vaut false
    {
      "device": "\\\\.\\DISPLAY3",
      "icon_size": 50.0,
      "zoom": 1.8,
      "zoom_radius": 3.0,
      "spacing": 10.0
    },
    {
      "device": "\\\\.\\DISPLAY1",
      "icon_size": 64.0,
      "zoom": 2.2,
      "zoom_radius": 3.5,
      "spacing": 14.0
    }
  ],
  "auto_hide": false,
  "auto_hide_delay_ms": 650,
  "auto_hide_full": false,      // true = masquage complet (poignée comprise), rappel au raccourci seul
  "show_hotkey": "win+alt",     // raccourci global d'affichage (ex. "win+alt", "ctrl+alt+d", "win+shift+f9")
  "show_labels": true,          // nom de l'application dans une bulle au survol
  "group_labels": false,        // noms dans le menu d'un groupe (false = icônes seules)
  "lock_items": false,
  "launcher_only": true,        // true (défaut) = chaque clic ouvre une nouvelle instance
  "theme": "dark",              // "dark" (défaut, #141414) | "light" (#ffffff) | "custom"
  "background_opacity": 0.9,    // 0.20 .. 1.0
  "start_on_login": false,
  "language": "fr"              // "fr" | "en"
}
```

Tous les champs sont optionnels à l'écriture : les valeurs manquantes reprennent les
valeurs par défaut (thème **Sombre** `#141414`, coins à 17 px, couleur personnalisée
`#2b2f3a`, 2e couleur `#141414`, couleur de plaque `#1f2229`, niveau **À l'arrière plan**,
indicateur d'application **aucun** côté **intérieur**, applications et réglages d'icônes
**partagés** entre les écrans, **masquage complet désactivé** et **raccourci d'affichage
`win+alt`**, **dock lanceur uniquement** coché, **noms masqués dans les dossiers**).
Les anciennes configurations (`"position": "..."` globale et `"displays": [...]`) sont
**migrées automatiquement** au chargement : chaque écran listé (ou l'écran principal si la
liste était vide) reçoit son bloc `screens` avec l'ancienne position et les coins par défaut ;
les anciennes valeurs de thème `"aero"` et `"aurora"` sont relues comme **Sombre** (ces deux
thèmes ne sont plus proposés). Un fichier illisible est sauvegardé en `config.backup.json`
puis remplacé par la configuration par défaut embarquée (`assets/conf-default.rudo`).

Un élément avec un champ `"children"` (même vide) est un **groupe personnalisé** : il
apparaît sur le dock comme une icône de dossier (aperçu des applications enfants, ou
`"icon"` si fourni) et un clic ouvre un menu aux couleurs du dock affichant par défaut les
**icônes seules** (les noms apparaissent si `"group_labels": true`) ; un clic sur un enfant
le lance. Les enfants sont des éléments au même format (chemin, nom, arguments, icône).
`"icon"` peut être une image, un exécutable, un dossier, un emplacement shell ou le chemin
d'une application du groupe (choisie en cliquant sur son icône dans la boîte « Modifier le
groupe »). Un groupe vide affiche un message invitant à l'éditer dans les paramètres.

Un élément `{ "separator": true }` est un **séparateur visuel** : un trait discret entre deux
groupes d'icônes sur le dock, déplaçable par glisser-déposer (ou par clic droit → « Déplacer à
gauche / à droite ») et retirable comme un autre élément ; il ne lance rien.
`{ "start_menu": true }` est le **bouton Démarrer** (logo Windows, ouvre le menu Démarrer de
Windows) et `{ "clock": true }` le **widget horloge** (heure et date du jour, redessiné à
chaque minute). Ces éléments spéciaux sont déplaçables par glisser-déposer sur le dock,
retirables par la croix, et ne figurent pas dans le catalogue d'applications.

En mode **partagé** (`"shared_apps": true`), `items` liste les applications affichées sur
tous les docks (les anciennes entrées masquées par l'ancien interrupteur restent dans
`disabled_items`, conservé pour compatibilité mais plus affiché dans l'onglet Applications).
En mode **une liste par écran** (`"shared_apps": false`), chaque bloc `screen_apps` contient
la liste ordonnée propre à son écran. Passer de « Mêmes applications partout » à « Une liste
par écran » **recopie la liste commune courante sur chaque écran** (les anciennes listes
indépendantes devenues obsolètes ne réapparaissent pas, ce qui évite l'impression d'une
configuration perdue) ; un écran nouvellement branché démarre aussi avec une copie de la
liste commune. Revenir à « Mêmes applications partout » prend la liste de l'écran réglé
comme liste commune **sans perdre les groupes multiples, les séparateurs, l'horloge ni le
menu Démarrer** (`same_item` identifie les groupes par nom + enfants et ne fusionne jamais
deux séparateurs). Dans
l'onglet Applications, la liste montre uniquement les éléments du
dock réglé : la croix retire l'élément de ce dock (après confirmation), l'engrenage modifie
ses propriétés (ou celles d'un groupe), et « Ajouter une application » / « Ajouter un
dossier… » ajoutent au dock réglé (les suggestions n'excluent que les applications déjà
présentes sur ce dock, ce qui permet de déplacer une application d'un écran à l'autre en la
retirant d'un dock puis en l'ajoutant sur l'autre). Les blocs `screen_apps` des écrans
débranchés sont conservés.

Pour les **icônes**, `icon_size`, `zoom`, `zoom_radius` et `spacing` sont les réglages
**communs** (utilisés quand `"shared_icons": true`). Quand `"shared_icons": false`, chaque
bloc `screen_icons` porte les quatre réglages de son écran (`device` + `icon_size`, `zoom`,
`zoom_radius`, `spacing`) ; un écran sans bloc retombe sur les réglages communs. Le même
mécanisme de bascule que pour les applications s'applique : passer en mode indépendant
recopie les réglages communs sur chaque écran (les anciennes listes indépendantes obsolètes
ne réapparaissent pas), revenir au mode partagé reprend les réglages de l'écran choisi dans
l'onglet Icône comme réglages communs. `"show_hotkey"` accepte les modificateurs `win`,
`ctrl`, `alt`, `shift` (ou `maj`) et une touche (`a`–`z`, `0`–`9`, `f1`–`f24`, `space`/
`espace`, `tab`, `left`/`gauche`, `up`/`haut`, `right`/`droite`, `down`/`bas`, `home`/
`origine`, `end`/`fin`, `pageup`/`pgup`, `pagedown`/`pgdn`, `insert`/`inser`, `delete`/
`suppr`) ; au moins deux modificateurs seuls ou au moins un modificateur avec une touche.
Une valeur invalide est remplacée par `win+alt` au chargement.

### Fichiers `.rudo` (sauvegarde / import)

Dans **Paramètres → Général → Configuration**, deux boutons seulement :

- **Sauvegarder** ouvre une boîte de dialogue qui demande quoi enregistrer :
  **Style graphique uniquement**, **Applications et ordre uniquement**, ou
  **Tout sauvegarder**. Le choix fait, la boîte « Enregistrer » propose `conf.rudo` par
  défaut et force l'extension `.rudo`.
- **Importer** ouvre un sélecteur filtré sur `*.rudo`, lit le fichier, puis affiche une boîte
  de dialogue qui **n'offre que ce que le fichier contient** : si le fichier n'a que le style,
  seul « Style graphique uniquement » est proposé ; s'il n'a que les applications, seul
  « Applications et ordre uniquement » ; s'il a les deux, les trois choix apparaissent
  (« Style graphique uniquement », « Applications et ordre uniquement », « Tout importer »).
  Seules les sections choisies sont appliquées, le reste de la configuration courante est
  conservé. Le résultat s'affiche sous les boutons (« Importé : style graphique », etc.) ;
  un fichier invalide est signalé sans rien modifier.

| Choix | Contenu |
| --- | --- |
| Style graphique uniquement | apparence et préférences : thème, couleurs personnalisées (`custom_bg`, `custom_bg2`, `custom_gradient`), niveau (`dock_level`), indicateur d'application en cours (`indicator_style`, `indicator_side`), réglages par écran (`screens` : écrans cochés, position et 4 coins de chaque écran), opacité, taille / zoom / rayon / espacement des icônes (communs ou propres à chaque écran : `shared_icons`, `screen_icons`), fond des icônes + couleur de plaque (`icon_plates`, `plate_color`), agrandissement au survol, marge, auto-masquage + délai, masquage complet (`auto_hide_full`) et raccourci d'affichage (`show_hotkey`), nom au survol (`show_labels`), noms dans les dossiers (`group_labels`), mode lanceur uniquement (`launcher_only`), verrouillage, démarrage avec Windows, langue |
| Applications et ordre uniquement | liste des éléments du dock et leur ordre (chemins, noms, arguments, icônes personnalisées). En mode « une liste par écran », la sauvegarde exporte la liste de l'écran en cours de réglage ; l'import remplace la liste commune et celle de chaque écran |
| Tout | les deux sections |

Le fichier est un JSON lisible :

```jsonc
{
  "format": "rustdock-rudo",
  "scope": "all",              // "style" | "apps" | "all"
  "style": { "icon_size": 54.0, "zoom": 1.85, "theme": "custom", "custom_bg": "#2b2f3a", "custom_bg2": "#141414", "custom_gradient": false, "language": "fr", ... },
  "items": [ { "path": "C:\\Windows\\explorer.exe", "name": "Explorateur" }, ... ]
}
```

La configuration courante reste dans `config.json`, le `.rudo` sert de sauvegarde / partage.

### Configuration par défaut (`assets/conf-default.rudo`)

Le fichier **`assets/conf-default.rudo`** est **embarqué dans l'exécutable**
(`include_str!`, constante `DEFAULT_RUDO` dans `config.rs`) et sert :

- au **tout premier lancement** (quand `config.json` n'existe pas encore), et
- au bouton **« Réinitialiser »** de l'onglet À propos, qui remet **tous les réglages et
  toutes les applications** dans cet état par défaut.

Valeurs de cette configuration : dock **en haut** de l'écran (coins arrondis 20 px sur les
4 coins, écran `\\.\DISPLAY3` coché — si aucun écran coché n'est branché, l'écran principal
détecté est réactivé automatiquement), icônes **50 px**, zoom **1,8** (rayon 3 icônes),
espacement 10 px, marge 0, noms masqués, verrouillage désactivé, thème **Sombre**, opacité
**0,5**, niveau arrière-plan, indicateur aucun côté bord, « Démarrer avec Windows » coché,
`launcher_only` coché, applications et réglages d'icônes partagés, masquage complet
désactivé avec raccourci `win+alt`, langue français. Éléments (18) : bouton
**Menu Démarrer**, séparateur, Explorateur, Bloc-notes, Calculatrice, Paint, Outil Capture
d'écran, Microsoft Store, Caméra, Terminal, Gestionnaire des tâches, Sécurité Windows,
Paramètres, Panneau de configuration, groupe **« Windows App »** (12 applications),
séparateur, Corbeille, **Horloge**. Les chemins du menu Démarrer qui contiennent
`C:\Users\<utilisateur>\AppData\Roaming` sont automatiquement adaptés au `%APPDATA%` du
compte courant au chargement de la configuration par défaut. Le logo affiché dans À propos et
l'icône de l'exécutable viennent de `assets/rustdock.png` / `assets/rustdock.ico` (généré par
`tools/make-icon.ps1`).

## Mises à jour et versions

### Numérotation des versions

Les versions suivent le schéma **`majeur.mineur.correctif`** (par exemple `0.0.3`) :

- le **premier** chiffre change sur décision de l'auteur pour une version majeure ;
- le **deuxième** pour une version mineure ;
- le **troisième** avance **à chaque publication** (version actuelle : `0.0.3`).

Historique : `0.0.1` = création du dépôt GitHub ; `0.0.2` = configuration par défaut
embarquée, logo France-OPG, mises à jour GitHub, captures et setup d'installation / mise à
jour ; `0.0.3` = paramètres toujours au-dessus du dock, réglages d'icônes par écran,
réorganisation par poignée dans l'onglet Applications, masquage complet avec raccourci
clavier global (Win + Alt par défaut, personnalisable) et mise à jour silencieuse du setup
0.0.2.

La version est définie dans `Cargo.toml` (`version = "0.0.3"`). Elle est affichée par
`--version`, dans l'onglet À propos, et dans les propriétés Windows de l'exécutable et du
setup (`build.rs` remplit `FileVersion` / `ProductVersion`, `CompanyName` = France-OPG).

### Publier une version (`#pubgit`)

Quand l'auteur demande **`#pubgit`**, toujours lui redemander le numéro de version
(`majeur.mineur.correctif`) avant de commencer, puis :

1. mettre à jour la version dans `Cargo.toml`, `README.md` et recapturer la capture À propos
   (`assets/screenshots/screenshot-settings-about.png`, qui affiche la version) ;
2. lancer `cargo test` puis `tools\build-setup.ps1` : il construit `dist\RustDock.exe` et le
   setup auto-extractible `dist\RustDock-Setup-<version>.exe` (stub + application + remorque
   `RDSETUP2` / longueur / FNV-1a) et embarque la version dans les deux exécutables ;
3. vérifier le setup : installation neuve, mise à jour d'une installation existante
   (application en cours d'exécution), désinstallation ;
4. fournir un **titre** et une **description** pour le commit / la release GitHub.

### Vérification automatique

- Au lancement puis **toutes les 30 minutes**, RustDock interroge l'API GitHub
  `https://api.github.com/repos/France-OPG/RustDock/releases/latest` via WinINet
  (`platform::http_get` : délais bornés, cache désactivé, redirections suivies, sans
  télémétrie).
- Le tag de la dernière release publiée (préfixe `v` toléré) est comparé à la version
  installée (`majeur.mineur.correctif`).
- Si elle est **plus récente**, une **notification Windows** est envoyée par l'icône de la
  zone de notification (`Shell_NotifyIconW` / `NIF_INFO`) : « Mise à jour RustDock disponible
  — RustDock x.y.z est disponible (version installée : …). Cliquez pour l'installer depuis
  GitHub. ». Un clic sur la notification ouvre **Paramètres → À propos** (une seule
  notification par version et par session).
- L'onglet **À propos** montre l'état courant : vérification en cours, version à jour,
  aucune release publiée pour l'instant (HTTP 404), erreur réseau, ou **mise à jour
  disponible** — avec l'heure de dernière vérification. Le bouton **« Vérifier les mises à
  jour »** relance une vérification à la demande ; le menu du tray propose aussi
  **« Mises à jour… »**.
- Si le dépôt n'a encore aucune release, l'état affiché est « Aucune release n'est publiée
  sur GitHub pour l'instant. ».

### Installation d'une mise à jour

- Le bouton **« Installer la mise à jour »** (blanc, actif uniquement quand une release plus
  récente est publiée) télécharge en arrière-plan l'exécutable joint à la release : l'asset
  nommé **`RustDock.exe`** en priorité, sinon le premier `.exe` de la release (hors setup et
  désinstalleur : si la release ne joint que le setup, la page GitHub de la release s'ouvre
  pour installer manuellement).
- Le téléchargement est vérifié (en-tête `MZ` et taille annoncée) puis enregistré dans
  `<data-dir>\updates\RustDock-<version>.exe`.
- Installation : l'exécutable courant est renommé en `RustDock.old.exe`, le nouveau est copié
  à sa place, puis la nouvelle version est lancée avec les mêmes arguments et
  `--after-update <pid>`. Le nouveau processus attend que l'ancien libère le mutex
  d'instance unique, démarre et supprime `RustDock.old.exe` ; l'ancien processus quitte
  aussitôt après avoir lancé le nouveau.
- En cas d'échec (dossier non inscriptible, téléchargement invalide…), l'onglet À propos
  affiche l'erreur et la page GitHub de la release s'ouvre dans le navigateur pour installer
  manuellement. Si la release ne contient aucun `.exe`, « Installer la mise à jour » ouvre
  aussi la page GitHub de la release.
- **Publier une release** : créer une release GitHub avec un tag `v0.0.N` et y joindre :
  - `dist\RustDock.exe` renommé **`RustDock.exe`** : utilisé par la mise à jour automatique
    intégrée de l'onglet À propos ;
  - `dist\RustDock-Setup-<version>.exe` : setup autonome pour une **installation neuve** ou
    une **mise à jour manuelle** (il détecte l'installation existante).

  C'est la dernière release publiée (hors brouillons et pré-releases) qui est proposée aux
  utilisateurs.
- Pour les tests locaux, la variable d'environnement `RUSTDOCK_UPDATE_API_URL` permet de
  pointer la vérification vers un serveur HTTP local (JSON identique à l'API GitHub).

## Compilation

Prérequis : Rust stable (testé avec 1.99) pour `x86_64-pc-windows-msvc`, Visual Studio
Build Tools (éditeur de liens MSVC + Windows SDK).

```powershell
cargo build --release     # -> target\release\rustdock.exe (~2,6 Mo) + rustdock-setup.exe (stub)
cargo test                # 78 tests unitaires (75 application + 3 setup)
tools\build-setup.ps1     # tests + build + dist\RustDock.exe + dist\RustDock-Setup-<version>.exe
```

Tests unitaires : configuration, `.rudo`, migration par écran, coins indépendants, thème
personnalisé + alias aero/aurora, mode lanceur et noms dans les dossiers, limites
taille/espacement à l'écran, niveau du dock, indicateur d'application
(styles/positions/géométrie), applications partagées/indépendantes (bascule sans perte,
groupes multiples, séparateurs, horloge et menu Démarrer conservés), réglages d'icônes
partagés ou par écran (portée, bascule, géométrie par écran avec le nombre réel d'éléments),
raccourci clavier global (analyse, forme canonique, libellés FR/EN, valeurs invalides),
masquage complet (pas de zone de révélation au bord, dock révélé au clavier qui reste
affiché jusqu'au premier survol puis se remasque), poignées de réordonnancement de
l'onglet Applications (hit-test, disposition, décalage icône/texte) et raccourci dans
l'onglet Général, groupes, séparateurs,
horloge/menu Démarrer (éléments spéciaux), configuration par défaut embarquée
(conf-default.rudo, adaptation %APPDATA%), boîte d'édition, recherche (accents/apostrophes)
et barres de défilement de la boîte Ajouter, sélecteur de couleur intégré (HSV,
préréglages, hit-test), correspondance des processus lanceurs (Discord/Squirrel) et des
applications du Store (AppUserModelID fenêtre/processus), chemins de la Corbeille, mises à
jour GitHub (versions majeures/mineures/correctif, parsing des releases/JSON avec priorité
à `RustDock.exe` hors setup, vérification HTTP 404/200/500 sur serveur local,
téléchargement vérifié MZ/taille, messages FR/EN, onglet À propos), géométrie 4 bords,
marge 0, pop-out, auto-masquage, sliders, onglets, i18n, hit-test, dialogues ; côté setup :
FNV-1a, extraction/vérification du payload auto-extractible (remorque `RDSETUP2`), analyse
des options `--silent` / `--install-dir` / `--uninstall` / etc.

L'icône est générée par `tools/make-icon.ps1` (PowerShell + System.Drawing) à partir du logo
source `assets/rustdock.png` vers `assets/rustdock.ico` (16 à 256 px, trames PNG), embarquée
dans les deux exécutables par `winres` (`build.rs`), qui renseigne aussi la version et
l'éditeur (France-OPG).

`tools/build-setup.ps1` concatène le stub `rustdock-setup.exe`, l'application
`rustdock.exe` et une remorque de 20 octets (`RDSETUP2` + longueur u64 LE + FNV-1a u32 LE)
pour produire le setup autonome `dist\RustDock-Setup-<version>.exe` (et copie
`dist\RustDock.exe`).

### Outils de développement

- `rustdock.exe --dump-icons <dossier>` : exporte des icônes de test via plusieurs méthodes
  (diagnostic d'extraction).
- Variable d'environnement `RUSTDOCK_TRACE=1` : journal de trace dans `<data-dir>\rustdock.log`
  (souris, lancements, auto-masquage).
- Variable d'environnement `RUSTDOCK_UPDATE_API_URL` : pointe la vérification des mises à jour
  vers un serveur de test local (même JSON que l'API GitHub) au lieu de l'API du dépôt.
- `tools/ui.ps1` : aides PowerShell de test UI (déplacement souris, clics simulés, captures).
- `tools/build-setup.ps1` : construit l'application et le setup
  `dist\RustDock-Setup-<version>.exe` (`-SkipTests` pour sauter les tests).
- `RustDock-Setup-<version>.exe --silent --install-dir <dossier> --no-registry --no-shortcuts
  --no-launch` : installation silencieuse dans un dossier de test, sans toucher au registre
  ni aux raccourcis.

## Architecture

```
src/
  main.rs       point d'entrée, arguments CLI (dont --after-update <pid>, interne aux mises à jour), sous-système fenêtre
  app.rs        App : boucle de messages Win32, wndproc, tray, menus, souris, config, timers,
                un dock par écran sélectionné (dock principal + docks secondaires), niveau
                z-order (arrière plan / premier plan) et paramètres toujours au-dessus du dock
                (topmost en niveau « Au premier plan »), applications par dock ou partagées,
                réglages d'icônes par dock (géométrie et animation avec les valeurs de
                l'écran), glisser-déposer de réordonnancement dans la liste Applications
                (poignée, échange en direct, capture souris), crochet clavier global
                WH_KEYBOARD_LL pour le raccourci d'affichage du masquage complet (défaut
                Win + Alt) et la capture d'une nouvelle combinaison dans les paramètres,
                boîtes Modifier l'application / le groupe (saisie clavier, collage), groupes
                personnalisés (icône de dossier composée, menu layered thémé comme le dock,
                ancré selon le bord, crochet souris global WH_MOUSE_LL pour le survol/clic
                extérieur/molette et le glisser-déposer de réordonnancement des applications),
                suggestions du menu Démarrer, du Microsoft Store, des dossiers connus et de la
                Corbeille avec icônes chargées à la demande, filtre de recherche de la boîte
                Ajouter (nom/chemin, sans accents), glissement des barres de défilement
                (boîte Ajouter et liste Applications), mode lanceur uniquement (nouvelle
                instance à chaque clic) vs barre des tâches + « Nouvelle instance » au clic
                droit, choix d'une icône du système / d'un dossier, sélecteur de couleur
                intégré (SV + teinte + préréglages, aperçu live, Annuler/Valider),
                séparateurs (ajout, rendu, glisser-déposer, menu contextuel réduit),
                éléments spéciaux horloge (redessin à chaque changement de minute,
                `GetLocalTime`) et menu Démarrer (logo Windows, `keybd_event` touche Windows),
                suivi des lanceurs (Discord/Squirrel) et des applications du Store
                (AppUserModelID) pour l'indicateur et le mode barre des tâches, Corbeille
                vivante (icône pleine/vide rafraîchie par sondage
                `SHQueryRecycleBinW`, dépôt de fichiers sur l'icône → `SHFileOperationW`),
                mises à jour (vérification au lancement + timer 30 min, canal vers fils de
                fond, notification tray `NIF_INFO` + clic `NIN_BALLOONUSERCLICK`, onglet À
                propos, téléchargement/installation/redémarrage, réinitialisation sur
                `conf-default.rudo`, attente du mutex après `--after-update`)
  bin\rustdock-setup.rs  setup (stub) : fenêtre sombre GDI (Installer / Mettre à jour /
                Désinstaller / Réinstaller), détection installation existante, payload
                auto-extractible (remorque RDSETUP2 + FNV-1a), arrêt de l'instance
                installée, remplacement de l'exe, raccourcis IShellLinkW (menu Démarrer,
                Bureau), registre Applications et fonctionnalités, copie du désinstalleur,
                mode silencieux (--silent, --install-dir, --no-registry, ...), journal
                %TEMP%\RustDockSetup.log, tests
  update.rs     mises à jour : versions majeur.mineur.correctif (parsing/comparaison),
                parsing de la release GitHub (tag, notes, asset RustDock.exe), vérification
                et téléchargement validés (MZ + taille), installation par auto-remplacement
                puis relance, nettoyage de l'ancien exécutable, messages FR/EN, tests
  dock.rs       Dock : géométrie 4 bords, indicateur d'app en cours (aucun / rond / barre,
                côté intérieur ou bord, bande réservée dans la géométrie), animation
                (zoom / pop-out, rebond, auto-masquage), plaques d'icônes, entrées de groupe
                (DockChild), séparateurs (slots de largeur fixe, insensibles au zoom, trait
                vertical/horizontal), widgets horloge (tuile heure + jour/quantième adaptée
                au thème et au zoom) et bouton Démarrer, rendu de la frame
  settings.rs   fenêtre de paramètres classique : 6 onglets, layout, hit-testing, rendu,
                sliders (dont 4 coins par écran), cases à cocher des écrans, niveau du dock,
                styles et côté de l'indicateur d'application, modes Applications
                (partout / par écran + chips), poignées de réordonnancement et actions
                engrenage / croix, modes Icône (mêmes partout / par écran + chips, écran
                indépendant de Position / Style), masquage complet + champ du raccourci
                d'affichage (capture en attente),
                boîte d'édition (champs texte, icône, liste d'enfants d'un groupe), boîte
                Ajouter avec barre de recherche et compteur de résultats, barres de défilement
                cliquables/glissables (piste + pouce), sélecteur de couleur intégré (modal
                HSV, préréglages, glisser-déposer), 3 thèmes (Sombre #141414, Clair #FFFFFF,
                Personnalisé uni/dégradé), sections conditionnelles (délai si masquage auto,
                couleurs personnalisées, plaque dans Style si « Fond derrière les icônes »),
                curseurs Taille/Espacement plafonnés par l'écran avec message de limite,
                grille de 7 boutons d'ajout sur 3 rangées (application, dossier, groupe,
                recherche système, menu Démarrer, horloge, séparateur), onglet À propos
                (logo, France-OPG, état des mises à jour, boutons Vérifier / Installer /
                Voir sur GitHub, Réinitialiser sur conf-default.rudo), textes FR/EN,
                export / import .rudo, boîtes de dialogue, palette neutre
  render.rs     Renderer : texte ab_glyph, arrondis (dont 4 coins indépendants), dégradés,
                ombres, blit bilinéaire, palettes (dont couleur personnalisée)
  icons.rs      icônes : image, shell JUMBO, SHDefExtractIconW 256 px, IShellItemImageFactory
                256 px (Store, dossiers, emplacements shell), HICON -> Pixmap
  platform.rs   raccourcis .lnk (IShellLinkW), ShellExecuteEx, énumération des fenêtres,
                correspondance cible/processus (lanceurs Discord/Squirrel : même exécutable
                dans un sous-dossier de la cible, ou exe cité par --processStart),
                AppUserModelID des applications du Store (GetApplicationUserModelId sur le
                processus, PKEY_AppUserModel_ID sur la fenêtre via SHGetPropertyStoreForWindow),
                applications Microsoft Store/UWP (FOLDERID_AppsFolder, AppUserModelID),
                dossiers connus (SHGetKnownFolderItem), sélecteur de dossier (IFileOpenDialog
                FOS_PICKFOLDERS), Corbeille (SHQueryRecycleBinW, SHFileOperationW avec
                FOF_ALLOWUNDO), heure locale (GetLocalTime), ouverture du menu Démarrer
                (keybd_event VK_LWIN), HTTP GET WinINet pour les mises à jour (timeouts,
                code HTTP, corps borné à 64 Mio, serveur local en accès direct), ouverture
                d'URL, énumération des écrans (zone de travail + DPI),
                focus/minimisation, boîtes de dialogue, autostart, zone de travail
  layered.rs    DIB 32 bits persistant + UpdateLayeredWindow
  config.rs     Config / DockItem (dont enfants d'un groupe, séparateurs, horloge, menu
                Démarrer) / Language / Theme / DockLevel / IndicatorStyle / IndicatorSide /
                ScreenSetting / ScreenApps / IconSettings / ScreenIcons / Hotkey / RudoFile
                (serde), items + disabled_items,
                configuration par défaut embarquée (DEFAULT_RUDO = assets/conf-default.rudo,
                default_config(), adaptation des chemins %APPDATA%), réglages par écran
                (position, 4 coins, affichage), listes d'applications par écran, réglages
                d'icônes partagés ou par écran (icons_scoped, set_icon_field_scoped,
                bascules), raccourci clavier global (Hotkey : analyse, forme canonique,
                libellés), migration des anciennes configs, export & import .rudo, sauvegarde
  util.rs       chaînes larges, sélection FR/EN, interpolation, journal
build.rs        ressources Windows : icône assets/rustdock.ico, version (FileVersion /
                ProductVersion) et éditeur France-OPG (application et setup)
tools/          make-icon.ps1 (logo -> ico), ui.ps1 (tests UI), build-setup.ps1 (setup
                auto-extractible dans dist\)
assets/         rustdock.png / rustdock.ico, conf-default.rudo, screenshots/ (captures)
```

**Rendu.** Le dock est une fenêtre `WS_EX_LAYERED` mise à jour par `UpdateLayeredWindow` à
partir d'un `Pixmap` tiny-skia (RGBA prémultiplié) recopié dans un DIB 32 bits persistant.
Les zones d'alpha 0 sont transparentes *et* cliquables à travers : la fenêtre du dock peut
couvrir une grande zone sans jamais gêner le bureau. La fenêtre de paramètres est une vraie
fenêtre Win32 classique (style `WS_CAPTION | WS_SYSMENU`, non layered) : son contenu est
dessiné dans le même type de canevas tiny-skia puis peint dans le client via
`StretchDIBits` sur `WM_PAINT`.

**Animation.** Aucun timer permanent pour le rendu : un timer de 15 ms est créé à la demande
(`request_frame`) et arrêté dès que les échelles, l'étiquette, le rebond et le glissement
sont stabilisés. Un timer de 250 ms rafraîchit l'état des applications (fenêtres, premier
plan) et l'auto-masquage.

**Icônes.** Les exécutables sont extraits en 256 px via `SHDefExtractIconW` (l'extraction
shell classique renvoie les exécutables avec la flèche de raccourci). Les raccourcis `.lnk`
sont résolus (`IShellLinkW`) pour utiliser l'icône de leur cible. Les applications du
**Microsoft Store** sont énumérées dans `FOLDERID_AppsFolder` (`IShellFolder::EnumObjects`,
nom localisé + AppUserModelID) et leur icône 256 px est obtenue via
`IShellItemImageFactory::GetImage` (convertie en `Pixmap`), avec repli sur la liste d'images
shell JUMBO. Les **dossiers et emplacements shell** (Documents, Téléchargements, Images,
Corbeille `shell:RecycleBinFolder`, dossiers glissés-déposés) passent par la même extraction
`IShellItemImageFactory` (256 px, sans superposition de flèche de raccourci), avec repli sur
`SHGetFileInfo`. En cas d'échec, une tuile dégradée avec l'initiale du nom sert d'icône de
secours. Une icône personnalisée (application ou groupe) peut pointer vers une image, un
exécutable, un raccourci, un dossier, un emplacement shell ou une application du Store.

**Suivi des applications.** `EnumWindows` + chemin d'exécutable de chaque processus
(`QueryFullProcessImageNameW`) permettent d'associer les fenêtres visibles aux éléments du
dock et de savoir laquelle est au premier plan. Les fenêtres outil, cloaked (UWP en
arrière-plan) et les hôtes système sont ignorés.

## Limites connues (v0.0.3)

- **Multi-écrans** : l'affichage, la position, l'arrondi des 4 coins, la liste
  d'applications (en mode « Une liste par écran ») et les réglages d'icônes — taille, zoom
  au survol, rayon du zoom, espacement (en mode « Icônes différentes selon l'écran ») — sont
  indépendants par écran ; les autres réglages (thème, opacité, marge, niveau, auto-masquage,
  indicateur…) restent communs à tous les écrans. Les écrans sont détectés au démarrage et
  lors d'un changement d'affichage (branchement / résolution) ; un écran débranché garde ses
  réglages, ses applications et ses réglages d'icônes pour le jour où il est rebranché. Les
  chips Écran 1 / 2 / 3… des onglets Style, Applications et Icône affichent jusqu'à 5 écrans
  (au-delà, les réglages restent modifiables dans `config.json`).
- **Masquage complet et raccourci global** : le raccourci d'affichage est détecté par un
  crochet clavier bas niveau (`WH_KEYBOARD_LL`), installé uniquement quand « Masquer
  automatiquement » et « Cacher complètement le dock » sont cochés ; il fonctionne donc avec
  une combinaison de modificateurs seuls comme `Win + Alt` (sans touche supplémentaire). Il
  n'est pas déclaré auprès de Windows (`RegisterHotKey`), aucun conflit n'est signalé : une
  combinaison déjà prise par une autre application peut déclencher les deux. Pendant la
  saisie d'un nouveau raccourci, les touches sont avalées par RustDock jusqu'à la combinaison
  valide ou Échap. Le masquage complet n'a pas de zone de rappel au bord de l'écran : si le
  dock est caché, il faut le raccourci pour le revoir (ou rouvrir les paramètres).
- **Applications en mode indépendant** : chaque écran a sa propre liste ; pour déplacer une
  application d'un dock à l'autre, la retirer avec la croix sur le premier écran puis
  l'ajouter sur le second (ou utiliser « Mêmes applications partout » pour partager la même
  liste). Les listes sont réordonnables par glisser-déposer sur chaque dock. La boîte
  « Ajouter une application » charge les icônes du menu Démarrer à la demande (les noms
  s'affichent immédiatement, les icônes des lignes visibles arrivent au fil du défilement) ;
  sa recherche filtre la liste complète (nom ou chemin) et sa barre de défilement se clique
  ou se glisse.
- **Groupes personnalisés** : un seul niveau d'enfants (applications, raccourcis, fichiers,
  URL) ; l'interface ne crée pas de sous-groupes. Le menu d'un groupe est une petite fenêtre
  layered de RustDock, thémée avec le dock (couleurs, opacité, coins, texte clair/sombre),
  icônes 26 px (icônes seules par défaut, noms si `group_labels` est coché) ; il se ferme au
  clic extérieur ou au clic droit (pas de fermeture par Échap, le menu ne prenant pas le
  focus clavier). Les applications d'un groupe se réordonnent par
  glisser-déposer dans ce menu (l'ordre est enregistré dans `children` du groupe) ; pour un
  groupe plus long que l'écran, le défilement du menu se fait à la molette (sa barre de
  défilement n'est pas encore glissable). Un groupe vide affiche un message. Les enfants
  n'ont pas d'indicateur « en cours » séparé sur le dock.
- **Niveau « À l'arrière plan »** : le dock reste derrière les fenêtres normales (il réapplique
  sa position z régulièrement) ; une fenêtre toujours-au-premier-plan (topmost) passe donc
  au-dessus de lui, et pour le voir il faut le bureau dégagé ou choisir « Au premier plan ».
- **Pas encore d'aperçus de fenêtres** (miniatures DWM) ni de liste des fenêtres au survol.
- **Applications UWP / du Store** : elles sont proposées dans « Ajouter une application »,
  s'affichent avec leur icône, se lancent (`shell:AppsFolder\<AUMID>`) et sont suivies pour
  l'indicateur « en cours » (rond / barre) et le mode barre des tâches via leur
  AppUserModelID (fenêtre ou processus) — vérifié avec Paint, Outil Capture d'écran et
  Paramètres, y compris hébergés par `ApplicationFrameHost.exe` et une fois minimisés.
  « Ouvrir l'emplacement » et « Exécuter en tant qu'administrateur » ne s'appliquent
  toujours pas à ces entrées.
- **Boutons de fenêtre minimisée / cycles** : un clic sur une application active réduit
  toutes ses fenêtres ou ramène la plus récente ; pas de cycle fenêtre par fenêtre.
- **Pas de renommage directement sur le dock** : le nom, le chemin et l'icône se modifient
  via l'engrenage de l'onglet Applications (ou « Changer l'icône… » au clic droit) ; les
  arguments restent modifiables dans `config.json` (`args`).
- **Glisser-déposer de fichiers** : non couvert par les tests automatisés (nécessite un vrai
  glisser depuis l'Explorateur), à vérifier en conditions réelles.
- **Mises à jour** : la vérification nécessite Internet et une release GitHub publiée (avec un
  asset `RustDock.exe` pour la mise à jour automatique intégrée) ; la notification dépend des
  réglages Windows (ne pas déranger / notifications). L'auto-remplacement exige un dossier
  inscriptible par l'utilisateur (installation par défaut dans
  `%LOCALAPPDATA%\Programs\RustDock` ou mode portable) ; sinon la page GitHub de la release
  s'ouvre pour installer manuellement.
- **Setup / signature** : le setup est en français, s'installe par utilisateur (sans
  administrateur) et ne propose pas de choix de dossier dans l'interface graphique
  (`--install-dir` en mode silencieux). L'exécutable, le setup et le désinstalleur ne sont
  pas signés : SmartScreen peut avertir, et la mise à jour automatique ne vérifie pas de
  signature de code (seulement l'en-tête `MZ` et la taille).
- **Windows 10/11 x64** uniquement.

## Feuille de route

- Aperçus de fenêtres au survol (miniatures DWM) et sélection fenêtre par fenêtre.
- Réglages par écran étendus (thème et opacité par moniteur).
- Éditeur d'arguments / dossier de travail dans la boîte « Modifier l'application ».
- Lanceur clavier (recherche d'applications).
- Molette sur une icône : volume par application ou cycle de fenêtres.
- Thèmes personnalisés (fichiers JSON/CSS-like) et fond réellement flouté.
- Publication Microsoft Store (le setup EXE est disponible depuis la 0.0.2).
- Tests d'intégration UI et vérification automatique du glisser-déposer.

## Licence

MIT — voir [LICENSE](LICENSE).

RustDock est un projet **France-OPG** — [fopg.fr](https://fopg.fr) ·
[rustdock.fopg.fr](https://rustdock.fopg.fr) · toutes les mises à jour sont publiées sur
[github.com/France-OPG/RustDock](https://github.com/France-OPG/RustDock).
