<div align="center">

<img src="crates/livesetup-ui/icons/icon.png" alt="" width="112">

# LiveSetup

**Ton OBS prêt à streamer en 4 étapes. Overlays animés inclus, gratuit, sans inscription.**

[![Télécharger pour Windows](https://img.shields.io/badge/T%C3%A9l%C3%A9charger-pour%20Windows-8B6CFF?style=for-the-badge)](https://github.com/ItsLorz/LiveSetup/releases/latest)
[![Rejoindre le Discord](https://img.shields.io/badge/Discord-Rejoindre-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/p2cSqDW8uQ)

[![CI](https://github.com/ItsLorz/LiveSetup/actions/workflows/ci.yml/badge.svg)](https://github.com/ItsLorz/LiveSetup/actions/workflows/ci.yml)
![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4)
![Testé avec OBS 33](https://img.shields.io/badge/OBS%20Studio-test%C3%A9%20avec%2033-302E31)
[![Licence MIT](https://img.shields.io/badge/licence-MIT-green)](LICENSE)

<!--
VIDÉO DE PRÉSENTATION : à placer ici, à la place de l'image juste en dessous.

A) Fichier .mp4 de 10 Mo ou moins (le plus simple : la vidéo se lit dans le README)
   1. Sur github.com, ouvre README.md et clique sur le crayon.
   2. Glisse livesetup-demo.mp4 dans le texte, à cet endroit.
   3. GitHub ajoute une adresse https://github.com/user-attachments/assets/... : laisse-la seule
      sur sa ligne, avec une ligne vide avant et après, puis enregistre.
   Ne mets pas le .mp4 dans le dépôt : un lien vers un fichier du dépôt n'affiche pas de lecteur.

B) Vidéo plus lourde : YouTube, ou fichier joint à une Release (image cliquable)
   [![Voir la démo](docs/screenshots/2-look.png)](https://www.youtube.com/watch?v=IDENTIFIANT)
-->
<img src="docs/screenshots/2-look.png" alt="Choix du look dans LiveSetup, avec l'aperçu du look Relax Deluxe" width="820">

*Développé par **Lorzkr***

</div>

---

## Installation

Il te faut **Windows 10 ou 11** et **OBS Studio** (testé avec la version 33 ; 30 au minimum).

1. **Installe OBS** depuis [obsproject.com](https://obsproject.com/fr/download), ouvre-le une fois, puis ferme-le. Tu peux annuler son assistant de configuration : LiveSetup fait les réglages.
2. **Télécharge LiveSetup** : [**LiveSetup-Setup.exe**](https://github.com/ItsLorz/LiveSetup/releases/latest/download/LiveSetup-Setup.exe).
3. **Ouvre le fichier** et suis l'installation. Aucun droit administrateur n'est demandé, et un raccourci peut être ajouté sur ton Bureau.
4. **Lance LiveSetup**, suis les 4 étapes, puis clique sur « Préparer et lancer mon OBS ».

Tu préfères ne rien installer ? Prends le fichier `.zip` dans la [dernière Release](https://github.com/ItsLorz/LiveSetup/releases/latest), dézippe-le **en entier**, puis ouvre `LiveSetup.exe`.

> [!IMPORTANT]
> **Windows affiche « Windows a protégé votre ordinateur » ?**
> C'est attendu : LiveSetup est gratuit et n'a pas de certificat de signature payant, donc SmartScreen ne le connaît pas encore.
> Si ton fichier vient bien de cette page, clique sur **Informations complémentaires**, puis **Exécuter quand même**. Un doute ? Vérifie d'abord le fichier, juste en dessous.

### Vérifier le fichier (SHA-256)

L'empreinte prouve que ton fichier est exactement celui de la Release. Ouvre PowerShell et colle :

```powershell
Get-FileHash "$env:USERPROFILE\Downloads\LiveSetup-Setup.exe"
```

Compare le résultat avec la ligne `LiveSetup-Setup.exe` du fichier `SHA256SUMS.txt` de la [même Release](https://github.com/ItsLorz/LiveSetup/releases/latest) (majuscules ou minuscules, peu importe). **S'il est différent, n'ouvre pas le fichier** et télécharge-le à nouveau.

### Mettre à jour ou désinstaller

- **Mettre à jour** : clique sur « Vérifier les mises à jour », en bas de LiveSetup (à partir de la v1.0.1). Tu peux aussi lancer le nouveau `LiveSetup-Setup.exe` par-dessus. Tes réglages sont gardés. Clique ensuite sur « Préparer et lancer mon OBS » (étape 4) pour que les overlays d'OBS soient mis à jour eux aussi.
- **Désinstaller** : *Paramètres Windows → Applications → LiveSetup*. Le programme, les raccourcis et le démarrage automatique sont retirés. Tes réglages, tes clés et tes sauvegardes d'OBS restent sur ton PC, sauf si tu coches « Supprimer les données de l'application ».
- **Retrouver ton ancien OBS** : fais-le **avant** de désinstaller, avec l'Historique (l'horloge en haut à droite).

## Ce que LiveSetup fait pour toi

| 1. Destination | 2. Look |
|---|---|
| <img src="docs/screenshots/1-style.png" alt="Étape 1 : destination et style" width="420"> | <img src="docs/screenshots/2-just-chatting.png" alt="Étape 2 : look et aperçu" width="420"> |
| Twitch, TikTok ou les deux, puis ton style : FPS Compétitif, Just Chatting, Let's Play ou Live IRL. | 3 looks animés : **Relax Deluxe**, **HOLO VIP** et **Black and White**. Tes couleurs, tes textes et tes réseaux, avec un aperçu en direct. |
| **3. Matériel** | **4. Lancement** |
| Carte graphique, micro, son du jeu, webcam et écran sont détectés tout seuls. Une case retire ta musique de la rediffusion Twitch. | <img src="docs/screenshots/4-lancement.png" alt="Étape 4 : checklist et lancement" width="420"> |

- **Scènes prêtes** : *Starting Soon*, *Jeu*, *Just Chatting*, *Pause* et *Fin du live*, avec une qualité réglée pour ta carte graphique et ta connexion.
- **Micro nettoyé** : bruit de fond, souffle et volume.
- **Chat et alertes Twitch** (follows, subs, raids, bits) sur toutes les scènes. Les alertes de follow demandent ton accord sur Twitch, à la connexion. Les liens StreamElements et Streamlabs marchent aussi.
- **Connexion Twitch** : au premier lancement, ton pseudo, ta photo, ton chat et ton nombre de followers se règlent tout seuls. Pas de compte Twitch ? Tu peux continuer sans.
- **Barre d'objectif** : ton vrai nombre de followers Twitch, en direct, ou tes subs. Un live TikTok a son propre nombre, à saisir à la main.
- **Mode Live** : live, micro, pause, scènes, santé du stream et délai anti stream-hack dans un seul panneau. Une touche par scène (F1 à F5 par défaut), à changer pour n'importe quelle autre : pavé numérique, F13 à F24, souris, touches macro.
- **Guide de lancement** : pas à pas, avec « Tester ma config » avant ton premier live.
- **Mon espace** : nom, photo, compte Twitch, mode Jour ou Nuit, et réinitialisation d'OBS ou de LiveSetup.
- **Retour en arrière** : ton OBS est sauvegardé avant chaque changement et se restaure en 1 clic.

<p align="center"><img src="docs/screenshots/5-mode-live.png" alt="Mode Live : live, micro, pause, scènes et délai" width="620"></p>

**Pour aller plus loin**, si tu en as besoin :

- **Dual-Preview 16:9 + 9:16** : Twitch et TikTok en même temps, chacun à son format, avec les mêmes alertes.
- **Scènes automatiques** : passe sur *Jeu* quand tu lances une partie, sans jamais remplacer une scène que tu as choisie.
- **Multistream** : Twitch, YouTube, Kick et d'autres avec un seul encodage. Voir [docs/MULTISTREAM.md](docs/MULTISTREAM.md).

## Besoin d'aide ?

- Le bouton **Guide**, en haut de LiveSetup, contient un dépannage.
- Demande sur le [**Discord**](https://discord.gg/p2cSqDW8uQ).
- Un bug ? [Remplis le formulaire](https://github.com/ItsLorz/LiveSetup/issues/new/choose). **Ne montre jamais ta clé de stream**, même sur une capture d'écran.

## Sécurité et vie privée

Tout reste sur ton PC : pas de compte LiveSetup, pas de publicité, pas de statistiques envoyées.

- **Tes clés de stream** sont chiffrées avec ton compte Windows, envoyées uniquement à OBS ou au service de stream, et jamais exportées.
- **Ton OBS** : LiveSetup ne modifie jamais `global.ini`, ni un profil ou une scène qu'il n'a pas créés, sauf si tu demandes une restauration ou une réinitialisation.
- **Jamais en plein live** : LiveSetup ne ferme pas OBS pendant un stream ou un enregistrement.
- **Connexion Twitch** (facultative) : en lecture seule, pour ton pseudo, ta photo et tes followers, ton mot de passe n'est jamais vu par LiveSetup, et l'autorisation est chiffrée sur ton PC.
- **Internet** ne sert qu'à lire le chat et, si tu l'as autorisé, ton profil et tes follows Twitch, vérifier les mises à jour quand tu cliques sur le bouton, tester ta connexion ou ta clé, ouvrir une page d'aide et télécharger un outil que tu as demandé.

Détails et risques restants : [docs/SECURITY_AUDIT.md](docs/SECURITY_AUDIT.md). Signaler une faille : [SECURITY.md](SECURITY.md).

---

<details>
<summary><b>Pour les développeurs</b></summary>

```
LiveSetup/
├─ crates/
│  ├─ livesetup-core/         détection, presets, générateurs OBS, overlays, sauvegardes, obs-websocket, CLI
│  ├─ livesetup-daemon/       zone de notification : scènes automatiques, santé du stream
│  ├─ livesetup-multistream/  relais local, VPS, cibles
│  └─ livesetup-ui/           application Tauri v2 (WebView2), HTML/CSS/JS sans dépendance ; installer/ (NSIS)
├─ presets/                   presets TOML déclaratifs, sans secret
├─ templates/overlays/        _base/ commun + un dossier par look
├─ docs/                      architecture, formats, tests, sécurité
└─ scripts/                   package.ps1 (zip + installateur), pre-release-check.ps1
```

**Prérequis** : [Rust](https://rustup.rs) (toolchain MSVC), Visual Studio Build Tools 2022 (charge « Développement Desktop C++ ») et [Node.js](https://nodejs.org) pour l'installateur seulement.

```powershell
cargo test --workspace                 # dossiers OBS factices uniquement
cargo build --release --workspace
.\scripts\package.ps1 -Installer       # dist\ : zip, LiveSetup-Setup.exe, SHA256SUMS.txt
.\scripts\pre-release-check.ps1        # à lancer avant de publier
```

Si ta toolchain par défaut est GNU, ajoute `+stable-x86_64-pc-windows-msvc` après `cargo` : Tauri exige MSVC.

**CLI** (support, tests réels) :

```powershell
.\target\release\livesetup-cli.exe report                       # rapport sans secret, pour une issue
.\target\release\livesetup-cli.exe plan fps-competitif          # simulation : n'écrit rien
.\target\release\livesetup-cli.exe snapshots
```

**Travailler sans toucher à ton OBS** : `$env:LIVESETUP_OBS_CONFIG = "C:\test\obs-studio"` (copie de `%APPDATA%\obs-studio`) et `$env:LIVESETUP_HOME = "C:\test\ls"`.

**Créer un look** : voir [docs/OVERLAYS.md](docs/OVERLAYS.md). **Contribuer** : voir [CONTRIBUTING.md](CONTRIBUTING.md).

**Alertes de follow** : `crates/livesetup-core/twitch-client-id.txt` contient le *Client ID* de LiveSetup (public, ce n'est pas un secret). Si tu publies ta propre version, remplace-le par le tien : application de type *Public* sur [dev.twitch.tv](https://dev.twitch.tv/console/apps). Fichier vide : LiveSetup propose StreamElements ou Streamlabs à la place.

**Publier une version** : mets à jour `version` dans `Cargo.toml` et `crates/livesetup-ui/tauri.conf.json`, ajoute la section dans `CHANGELOG.md`, lance `pre-release-check.ps1`, puis pousse le tag `vX.Y.Z`. Le workflow *Release* teste, compile et publie.

</details>

## Licence

[MIT](LICENSE) © 2026 Lorzkr. LiveSetup est un projet indépendant, sans lien avec OBS Studio, Twitch ou TikTok.

Les licences des bibliothèques utilisées sont dans `LICENCES-TIERCES.txt`, livré avec le programme.
