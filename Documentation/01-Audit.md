# 01 — Audit : HomeFrontier

*Rédigé le 2026-10-27, avant réception du client. Les points marqués « à vérifier » seront tranchés sur le vrai client.*

## Objectif

Monster Hunter Frontier ZZ (MHF-Z, fermé par Capcom le 18/12/2019) en **solo, hors ligne, intégralement en
français, côté client comme côté serveur**, avec un launcher à un bouton sur le modèle de HomeCraft Edition
Vanilla. Le livrable ne contient **aucun fichier Capcom** : l'utilisateur fournit son client et les fichiers de
quêtes.

## Composants retenus

| Rôle | Composant | État vérifié le 2026-10-27 |
|---|---|---|
| Serveur de jeu | [Houmgaor/Erupe](https://github.com/Houmgaor/Erupe) v9.7.0 (Go, MIT), fork maintenu de Mezeporta/Erupe (ex-ZeruLight) | Mezeporta **archivé le 2026-07-18** ; passage au fork le 2026-12-09 ; binaire Windows de la release, SHA-256 figé dans `Build/manifest.json` |
| Base de données | PostgreSQL portable (zip « binaries » EDB) | Erupe applique lui-même ses migrations au démarrage ; version à figer |
| Données serveur | `bin/quests`, `bin/scenarios`, `bin/events`, `rengoku_data.bin` | données Capcom, fournies par l'utilisateur ; sans elles le client plante |
| Lancement du client | [rockisch/mhf-iel](https://github.com/rockisch/mhf-iel) (Rust, MIT) ou le « boot stub » de [Mogapedia/mhf-outpost](https://github.com/Mogapedia/mhf-outpost) (Rust, MIT) | charge `mhfo-hd.dll` sans `mhf.exe`, `mhl.dll`, Internet Explorer ni GameGuard ; **32 bits obligatoire** |
| Traduction du client | [Mogapedia/MHFrontier-Translation](https://github.com/Mogapedia/MHFrontier-Translation) v0.3.0 (GPL-3.0) | **63 023 chaînes françaises** (CSV `index,source,target`), actif (2026-09-28) |
| Outil de texte | FrontierTextHandler ≥ 1.9.0 (Python, Houmgaor), ou le code Rust de mhf-outpost qui gère ECD/JKR | dépôt FrontierTextHandler en 404 au moment de l'audit : préférer le code de mhf-outpost |
| Référence anglaise | [Blizz127/…-English-Translation](https://github.com/Blizz127/Monster-Hunter-Frontier-PC-English-Translation) (GPL-3.0) | contient aussi des patchs `quests`/`scenarios` pour Erupe : base de travail pour le français serveur |

### Pourquoi ne pas simplement utiliser mhf-outpost ?

mhf-outpost (Tauri + Vue) est un launcher **client** pour serveurs Erupe distants : connexion, synchronisation
des fichiers depuis un serveur de patchs, application de la traduction FR, lancement sans IE. Il ne démarre
**aucun serveur local**. HomeFrontier ajoute ce qui manque pour le solo : PostgreSQL et Erupe portables
pilotés par le launcher, comptes locaux, sauvegardes, réparation, réglages du serveur, traduction serveur. On
réutilise son code MIT (boot stub, ECD/JKR, application des CSV) plutôt que de le réécrire, en le créditant.

## Architecture

```
HomeFrontier.exe   launcher Rust 64 bits (egui), comme HomeCraft
├─ db.rs        PostgreSQL portable : initdb au 1er démarrage, pg_ctl start/stop, 127.0.0.1:5433
├─ server.rs    génération de Server/Config/config.json, erupe.exe (sign 53312, entrance 53310, channel 54001, API 8080)
├─ account.rs   API Erupe : /v2/register, /v2/login (jeton + personnages), /v2/characters
├─ client.rs    contrôle du client, application de la traduction, lancement du boot stub 32 bits
└─ i18n.rs      chaînes du launcher
Tools/mhf-iel/  boot stub 32 bits (mhf-iel-cli.exe) : reçoit jeton, personnage, hôte et port, charge mhfo-hd.dll
Server/         erupe/, pgsql/, bin/ (données utilisateur), Config/ (généré)
Localization/   traduction FR serveur (quêtes/scénarios JSON) et compléments client
UserData/       base vivante, réglages, sauvegardes
```

Tout écoute sur 127.0.0.1 uniquement. Le launcher 64 bits ne peut pas charger `mhfo-hd.dll` (32 bits) : le
lancement passe forcément par un sous-processus 32 bits.

## Le problème central : les accents

**Confirmé :**
- Le client affiche son texte en **CP932** (Shift-JIS Windows) avec une **police bitmap propre au jeu** qui ne
  contient que JIS X 0208 et l'ASCII : **aucune lettre accentuée** (é, è, à, ç, œ…).
- Le projet de traduction garde les accents dans ses CSV mais les **replie** à la construction des fichiers
  (`é → e`, option `--fold-unsupported-chars`).
- Côté serveur, Erupe a une langue `fr` (`lang_fr.go`, commande `!lang fr`, champs `fr` dans les quêtes JSON),
  mais `stringsupport.UTF8ToSJIS` **supprime** les caractères non encodables : « Réinitialisation » arrive en
  « Rinitialisation ». Les quêtes JSON avec accents sont refusées (erreur de conversion).

**Conséquence et plan :**
1. **Phase A (sûre)** : repli cohérent `é → e` partout. Côté serveur, patch d'Erupe pour replier au lieu de
   supprimer (une fonction, testable). Résultat : français lisible sans accents.
2. **Phase B (recherche)** : retrouver la police bitmap dans les fichiers du client *(emplacement inconnu, à
   vérifier sur le client)*, redessiner une quinzaine de glyphes CP932 rarement utilisés en é è ê ë à â ç î ï ô
   û ù œ É È, et appliquer la **même table de correspondance** au client et à Erupe. Personne ne l'a encore fait
   publiquement : faisabilité non garantie.

## Ce que « intégralement en français » couvre réellement

| Zone | Source du français | Risque |
|---|---|---|
| Objets, armes, armures, compétences, interface des fichiers `dat/pac/inf/jmp/gao/sqd/rcc/msx` | MHFrontier-Translation (63 k chaînes) + compléments | longueur max ~24 demi-chasses ; codes `{j}`, `{cNN}`, `~ANN` à préserver |
| Quêtes et scénarios (envoyés par le serveur) | à produire : conversion `.bin` → JSON Erupe avec champs `fr` | gros volume ; scénarios en blocs JKR, limite 0x8000 octets |
| Messages du serveur | `lang_fr.go` d'Erupe (existe déjà) | accents (voir ci-dessus) |
| Textes codés en dur dans `mhfo-hd.dll` | patch binaire ou en mémoire | *à vérifier* : étendue inconnue |
| Images contenant du texte (titres, bannières) | retouche de textures | *à vérifier* ; probablement partiel |
| Launcher, documentation | nous | aucun |

Les compléments de traduction (chaînes manquantes, quêtes) peuvent être produits par traduction assistée,
puis relus. Le projet MHFrontier-Translation étant sous GPL-3.0, ses données restent un **téléchargement
séparé** (ou un dossier à part avec sa licence), sans être fusionnées dans le code propriétaire du launcher.

## Compatibilité avec le matériel de 2026

Le client ZZ est un jeu DirectX 9 conçu pour Windows XP à 7. Rien de spécifique à MHF n'a été trouvé en ligne
(recherche du 2026-10-27) : chaque point se vérifie sur le vrai client. Le launcher les regroupera dans un
module « FrontierFixes », sur le modèle de VanillaFixes et DXVK dans HomeCraft (activables et réversibles,
fichiers déposés seulement si leur empreinte est connue).

Mise en œuvre le 2026-10-28 : module `Launcher/src/fixes.rs` et onglet **Jeu** du launcher. Imports relevés sur le
client : `mhfo-hd.dll` (32 bits) dépend de `d3d9.dll`, **`d3dx9_43.dll`** (non fournie par Windows), `dinput8.dll`,
`dsound.dll`, `gdiplus.dll` (fournie avec le jeu). Le jeu tourne dans le processus `Tools/mhf-iel/mhf-iel-cli.exe` :
les DLL de remplacement (DXVK) vont dans ce dossier, jamais dans celui du client.

| Problème probable | Correctif | Statut |
|---|---|---|
| Bibliothèques D3DX9 absentes d'un Windows récent | diagnostic de l'onglet Jeu et avertissement au lancement ; renvoi vers l'installateur officiel « DirectX End-User Runtimes (June 2010) » (pas de redistribution) | fait, à tester sur un Windows neuf |
| Pilotes DirectX 9 récents : saccades, plantages, Alt+Tab (Windows 11 24H2) | option **DXVK 3.1.1** (`x32/d3d9.dll`, zlib, manifeste) copiée dans `Tools/mhf-iel` ; retirée si l'option est coupée (seulement si l'empreinte est la nôtre) ; `DXVK_CONFIG_FILE` = `UserData/dxvk.conf`, journal dans `Logs/` | fait, **à tester en jeu** |
| Écrans 144 à 240 Hz : vitesse du jeu liée aux images par seconde | limiteur d'images (`d3d9.maxFrameRate` de DXVK, réglable dans l'onglet Jeu) ; depuis le 2026-12-09, option **Fluidité** : mhfz-plus (MIT) dessine des images intermédiaires jusqu'à la fréquence de l'écran, le jeu gardant ses 30 calculs/s, avec DXVK ou le Direct3D de Windows derrière | fait, à tester |
| Résolutions 1440p / 4K, écrans ultra-larges, mise à l'échelle Windows (DPI) | `mhf.ini` [SCREEN] : `FULLSCREEN_MODE` (1 supposé = plein écran, **à vérifier**), `WINDOW_/FULLSCREEN_RESOLUTION_W/H` ; original sauvegardé dans `UserData/Client-originaux/mhf.ini` ; option DPI = couche de compatibilité `HighDpiAware` pour le seul processus du jeu | fait, à tester |
| Polices japonaises absentes d'un Windows français | diagnostic (MS Gothic, Yu Gothic ou Meiryo) avec la marche à suivre (fonctionnalité facultative de Windows) | fait |
| Paramètres régionaux non japonais (textes, chemins en CP932) | le boot stub démarre le jeu lui-même ; sinon, émulation des paramètres régionaux pour ce seul processus | à vérifier |
| **Chemins avec des caractères absents de CP932** : le dossier actuel « frontière » contient un `è` | installer le client dans un chemin ASCII (le launcher refusera ou proposera de déplacer) | **probable** |
| Manettes XInput / DualSense | prise en charge native à tester ; correspondance des touches sinon | à vérifier |
| Windows Defender signale `mhf.exe` et les boot stubs | aide à l'ajout d'une exclusion limitée au dossier du jeu, avec accord de l'utilisateur | connu (mhf-outpost) |
| GameGuard et Internet Explorer | supprimés d'office par le boot stub | réglé |

## Plan par phases

| Phase | Contenu | Testable sans client ? |
|---|---|---|
| 0 | Audit, squelette du projet (fait : `Launcher/` compile) | oui |
| 1 | PostgreSQL portable + Erupe pilotés par le launcher, création de compte par l'API, arrêt propre — **fait le 2026-10-27** (PostgreSQL 17.11, Erupe v9.4.1, premier démarrage et redémarrage testés, aucun processus orphelin) | oui |
| 2 | Lancement du client via boot stub 32 bits, entrée en jeu — **fait le 2026-10-27** : mhf-iel-cli compilé, sélection du monde, création de personnage et sauvegarde vérifiées en jeu ; quêtes installées. Ajouts : plusieurs comptes, serveur local/distant, ports réglables | non |
| 2b | Compatibilité 2026 : FrontierFixes (DXVK, D3DX9, limiteur, résolution, DPI, polices, chemin ASCII) — **intégré au launcher le 2026-10-28** ; DXVK 3.1.1 et limite de 60 i/s appliqués à l'installation de test le 2026-10-29 ; à contrôler en jeu | non |
| 3 | Traduction client : tables, chaînes automatiques hors ligne, images et répliques Partnyaa — **en cours le 2026-10-29** : 63 264 traductions communautaires ; menus change_equip/item_box/options/smith pris en charge ; génération NLLB des 175 792 cellules françaises vides des 81 CSV puis application au client de test | non |
| 4 | Traduction serveur : Erupe patché (repli), `Language: fr`, quêtes/scénarios en français — **fait le 2026-10-28** : quêtes (14 223 textes, traduction automatique hors ligne NLLB, 54 967 fichiers), scénarios (8 415 textes dont 5 580 répliques de scripts compressés, 145 216 fichiers), Erupe recompilé avec repli des accents (`Build/Build-Erupe.ps1`) ; à contrôler en jeu (`03-Plan-de-tests.md`) | non |
| 5 | Accents : recherche de la police, table de glyphes commune client/serveur | non |
| 6 | Fonctions HomeCraft : sauvegardes, réparation, réglages (multiplicateurs de gameplay pour le solo), package portable | oui |

## Piste : bots (20 au maximum) — étude détaillée dans `02-Etude-Bots.md`

Différence fondamentale avec les PartyBots de VMaNGOS : dans MHF, les monstres, les dégâts et la physique des
quêtes sont calculés par le **client** de l'hôte de la partie ; Erupe ne fait que relayer les paquets entre
joueurs. Un bot ne peut donc pas « jouer » côté serveur comme dans WoW. Niveaux envisageables, du plus simple
au plus lourd, à confirmer par une étude du protocole d'Erupe (`server/channelserver`) :

| Niveau | Contenu | Faisabilité estimée |
|---|---|---|
| 1 | Bots de **présence** : faux joueurs connectés au canal, visibles en ville, qui se déplacent et parlent | plausible (sessions simulées côté Erupe) |
| 2 | Bots **recrutables** : apparaissent dans les recherches de partie, rejoignent une quête | incertain |
| 3 | Bots **compagnons de chasse** qui attaquent les monstres | très lourd : il faudrait réimplémenter la logique de combat du client |

Le jeu propose déjà des compagnons contrôlés par le client en solo (Partenaire, Halk ; à vérifier sur le
client ZZ et avec Erupe), à prendre en compte avant de viser le niveau 3.

## Risques

- **Erupe archivé** : le dépôt Mezeporta ne reçoit plus de correctifs ; le fork Houmgaor/Erupe (releases jusqu'à 9.7.0
  le 2026-12-05) a pris le relais et intègre déjà notre repli des accents. Mettre à jour = changer le manifeste,
  sauvegarder la base (migrations à sens unique), tester le cycle complet.
- **Solo** : MHF est conçu pour le multijoueur et n'a pas de compagnons IA comparables aux PartyBots. Compensation
  par les réglages de gameplay d'Erupe (`config.reference.json` : multiplicateurs, cours activés par défaut).
- **Antivirus** : `mhf.exe` et les boot stubs sont souvent signalés par Windows Defender (mentionné par mhf-outpost).
- **Légal** : client et fichiers de quêtes sont des œuvres Capcom ; jamais inclus dans un livrable ni un dépôt.

## Reprise de l'audit client — 2026-10-29

L'installation ASCII `C:\Users\Marty\HomeFrontier\Client` est maintenant disponible. Elle contient les neuf
fichiers `dat/mhf*.bin` pris en charge, les archives d'images `*.txb`, `mhfo-hd.dll` et le reste des données
client. Les originaux des neuf fichiers traités sont présents dans `UserData/Client-originaux/dat/` ; l'analyse
ci-dessous est en lecture seule.

- Le paquet contient **46 chaînes réparties sur quatre sections de menus** :
  `pac/menu/change_equip` (7), `pac/menu/item_box` (6), `pac/menu/options` (11) et `pac/menu/smith` (22).
  Elles sont toutes prises en charge dans `headers.json`, y compris la table forge de 155 pointeurs au header
  `0x2D8` (seuls ses 22 premiers index figurent dans le paquet). Les structures des trois autres menus ont été
  confirmées sur le client de test ; les CSV concordent avec les index extraits.
- `mhfnav.bin` (4 243 octets) n'a pas de section de texte dans le parseur. La documentation de
  FrontierTextHandler décrit ce fichier comme des tables numériques et indique qu'un balayage n'y a trouvé
  aucune chaîne lisible : ce n'est donc pas une omission de traduction connue.
- Les fichiers `*.txb` sont des conteneurs d'images PNG, parfois enveloppés en ECD. Le texte qui serait peint
  dans les images ne sera pas couvert par les tables de chaînes ; il faut d'abord inventorier visuellement
  les images et repérer celles contenant effectivement du texte.
- Le paquet officiel v0.3.0 comporte 81 CSV français : **239 056 lignes**, dont **63 264 cibles françaises
  déjà remplies** et **175 792 cellules vides**. L'inventaire du client ZZ extrait **239 189 positions** dans les
  81 sections : la table forge (`pac/menu/smith`) a 155 entrées, alors que le CSV n'en couvre que 22. Les
  **133 positions supplémentaires** sont jointes au complément automatique hors ligne NLLB-200, en cours de
  génération avec les cellules vides. Le launcher applique le résultat après le paquet officiel, qui reste
  prioritaire. Les suggestions automatiques sont signalées pour relecture.
- La référence FTH répertorie également `mhfmfd.bin` (37 répliques du mini-jeu Partnyaa) et des sections
  supplémentaires dans `mhfdat.bin`/`mhfpac.bin` que `headers.json` ne décrit pas. Elles restent à inventorier
  et à porter : les 81 CSV ne couvrent donc pas toutes les chaînes visibles. Le fichier `nav` reste non textuel
  selon cette référence. Les images `.txb` peuvent contenir du texte dessiné ; leur inventaire et celui des
  autres ressources visuelles restent à faire. La DLL ne sera modifiée qu'après preuve qu'elle contient du texte
  affiché.
- Un `XBOX Synthetic Gamepad Bus` apparaît dans les périphériques Windows, mais aucun des quatre emplacements
  XInput ne signale de manette connectée au contrôle du 29 octobre 2026. La configuration du jeu propose la
  vibration et les icônes de commandes, sans table de remappage dans `mhf.ini`. Le fonctionnement réel et la
  correspondance des touches d'une manette moderne restent donc à vérifier avec une manette effectivement
  connectée.
- L'aperçu visuel des `*.txb` a extrait **160 PNG** dans 17 des 18 conteneurs. Il confirme des caractères
  japonais dessinés dans les cartes (`map.txb`) et dans plusieurs affiches / annonces (`others00.txb`). Ces
  textes d'image ne sont pas encore traduits. `my_garden.txb`, enveloppé en ECD, a aussi été décodé : ses deux
  images sont des icônes sans texte.
- Le jeu charge `mhfo-hd.dll` dans `mhf-iel-cli.exe` et l'interface ne peut voir sa propre fermeture de fenêtre
  qu'en arrière-plan. La fermeture standard de la fenêtre n'intercepte donc pas Alt+F4 lorsque le jeu garde le
  premier plan. Un observateur clavier global, actif uniquement pendant `Playing`, envoie maintenant l'arrêt à
  l'orchestrateur et ferme le launcher ; la nouvelle version est installée dans HomeFrontier. Le comportement
  doit encore être confirmé en jeu.
- Deux améliorations graphiques sont appliquées dans `C:\Users\Marty\HomeFrontier` : DXVK 3.1.1 32 bits,
  chargé à côté du boot stub, et limite à 60 images/s. Le client utilise Direct3D 9 ; `vulkaninfo` en 32 bits
  énumère le pilote AMD Radeon RX 7900 XT. Le réglage de limite correspond à `d3d9.maxFrameRate`. Ces options se désactivent dans l'onglet
  Jeu ; l'effet visuel et les performances restent à observer en jeu.

**Suite :** terminer la génération et l'application des 175 792 cellules vides et des 133 entrées de forge,
traduire les textes dessinés dans les cartes et annonces, puis inspecter `my_garden.txb`. La référence FTH consultée décrit `mhfmfd.bin`
comme des données de coordonnées et de flottants, sans texte extractible ; le balayage des chaînes terminées
par zéro dans le fichier ZZ local n'a trouvé aucun texte japonais valide. Contrôler en jeu les chaînes restantes,
les textes tronqués et les limites d'accents, puis répéter le contrôle des commandes avec une manette XInput
moderne connectée.

## Sources

- https://github.com/Mezeporta/Erupe (README, `config.reference.json`, `docs/openapi.yaml`, `common/stringsupport/string_convert.go`, `server/channelserver/lang_fr.go`)
- https://github.com/rockisch/mhf-iel
- https://github.com/Mogapedia/mhf-outpost
- https://github.com/Mogapedia/MHFrontier-Translation (README, CHANGELOG, `scripts/build_bins.py`)
- https://github.com/Blizz127/Monster-Hunter-Frontier-PC-English-Translation
- https://github.com/Houmgaor/FrontierTextHandler/blob/main/docs/game-files.md (référence actuelle des tables, modes et couverture)
- https://github.com/doitsujin/dxvk/releases (version DXVK épinglée et notes de version)
- https://github.com/doitsujin/dxvk/blob/master/dxvk.conf (limiteur D3D9 et simulation liée à la fréquence d'images)
- https://github.com/Mogapedia/MHFrontier-Translation/blob/main/scripts/build_bins.py (assemblage des sections CSV en fichiers `mhf*.bin`)
- https://mogapedia.github.io/MHFrontier-Translation/ (statistiques de couverture communautaire, dernière actualisation affichée le 2026-09-28)
- https://github.com/mhvuze/ReFrontier
- https://www.houmgaor.com/monster-hunter-frontier/translating-monster-hunter-frontier/
- https://www.postgresql.org/download/windows/
