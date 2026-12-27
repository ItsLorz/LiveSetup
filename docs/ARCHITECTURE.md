# LiveSetup — Architecture (itération 1)

## Choix de stack : Rust + Tauri v2

| Critère | Rust + Tauri v2 | C# / .NET 8 + WPF/WinUI |
|---|---|---|
| Résident (daemon) | binaire natif 0,9 Mo, **1,7 Mo privés**, 0 ms CPU/20 s mesurés | runtime CLR ≈ 25–40 Mo au repos, JIT au démarrage |
| Démarrage | instantané (pas de runtime) | 200–600 ms (ReadyToRun aide, NativeAOT incompatible WPF/WinUI) |
| API Windows (WASAPI, DXGI, WinEvent) | crate officielle `windows` (Microsoft), accès direct COM | excellent (NAudio, P/Invoke) |
| UI | WebView2 (déjà installée sur Windows 11), **processus séparé lancé à la demande** | XAML natif, mais dans le même processus que le résident |

Décision : **Rust**. Le point déterminant est la séparation résident / UI : le daemon ne charge
ni WebView ni runtime managé et ne coûte rien en jeu ; l'UI (WebView2 ≈ 60–100 Mo) n'existe que
lorsqu'elle est ouverte. Les API audio/système nécessaires sont toutes accessibles via `windows`.

## Modules

```
livesetup-core    (lib + livesetup-cli)  aucune UI, aucun réseau, synchrone, testable sur dossier factice
  detect/         OBS (registre, version, modules), GPU (DXGI), écrans (DXGI+GDI+HiDpi), audio (Core Audio)
  paths.rs        dossiers OBS (global.ini [Locations], user.ini OBS 31+, mode portable) et LiveSetup
  ini.rs          INI OBS préservant chaque ligne (échappement \\ et \n)
  preset.rs       schéma livesetup/preset@1 + validation stricte + refus des secrets
  obs/            générateurs basic.ini et collection .json, table d'identifiants OBS
  overlay.rs      templates HTML/CSS/SVG locaux, rendu échappé, écriture atomique
  backup.rs       snapshots SHA-256, restauration journalisée tout-ou-rien
  inject.rs       plan (dry-run) → apply transactionnel
  preflight.rs    rapport de pré-vol
  process.rs      détection/fermeture propre/relance d'OBS
  secrets.rs      DPAPI (optionnel)
  bus.rs          bus local des overlays (WebSocket 127.0.0.1:4466, hébergé par le daemon)
  dual.rs         Dual-Preview 16:9 + 9:16 : dock vertical ou 2e instance, garde VRAM
  obs/plugins.rs  détection lecture seule des plugins (Aitum Vertical, obs-multi-rtmp)

livesetup-daemon  (exe tray)  2 threads, aucun runtime async
  foreground.rs   SetWinEventHook(EVENT_SYSTEM_FOREGROUND) : événementiel, zéro polling
  rules.rs        évaluation pure des règles + anti-rebond
  engine.rs       boucle recv_timeout : règles, connexion obs-websocket, santé
  ws.rs           client obs-websocket v5 synchrone (tungstenite), 0 abonnement aux événements
  health.rs       pertes réseau / encodage / rendu par deltas

livesetup-multistream (lib + livesetup-relay.exe)  voir docs/MULTISTREAM.md
  target.rs  mediamtx.rs  preflight.rs  obs_service.rs  multirtmp.rs  net.rs  relay.rs  status.rs

livesetup-ui      (exe Tauri v2)  commandes fines vers le cœur, front vanilla (aucun framework, aucun CDN)
```

## Fichiers et dossiers

| Emplacement | Contenu | Écrit par LiveSetup ? |
|---|---|---|
| `%APPDATA%\obs-studio\basic\profiles\LiveSetup_<id>\` | `basic.ini`, `livesetup.json` (marqueur) | oui (création/remplacement de **ses** profils) |
| `%APPDATA%\obs-studio\basic\scenes\LiveSetup_<id>.json` | collection | oui (**ses** collections) |
| `%APPDATA%\obs-studio\global.ini` | réglages OBS | **jamais** (sauvegardé/restauré seulement) |
| `%APPDATA%\obs-studio\user.ini` | sélection courante d'OBS | sauvegardé/restauré ; **deux exceptions**, OBS fermé : la fenêtre « Chat Twitch » (`ExtraBrowserDocks`, et sa place dans `DockState` à la première pose ; `obs/docks.rs`, les autres docks sont conservés) ; après fermeture d'« OBS Vertical », les 4 clés `[Basic]` de sélection sont remises à l'identique de l'OBS principal si l'instance verticale les a remplacées (contrôle ligne à ligne, copie `.livesetup-bak`) |
| `…\profiles\*\service.json` | service + clé de stream | **jamais** par LiveSetup ; en Multistream, OBS l'écrit lui-même après `SetStreamServiceSettings` (service d'origine sauvegardé chiffré) |
| `…\plugin_config\vertical-canvas`, `obs-multi-rtmp` | config des plugins | **jamais**, sauf une sortie vide ajoutée à `vertical-canvas\config.json` quand il n'en a aucune (OBS fermé, copie `.livesetup-bak`) |
| `%APPDATA%\LiveSetup\multistream.toml` | mode, cibles **sans clé** | oui |
| `%LOCALAPPDATA%\LiveSetup\secrets\*.dpapi` | clés de stream, Restream, VPS (chiffrées) | oui, si tu ajoutes des cibles |
| `%APPDATA%\LiveSetup\overlays\<id>\` | HTML/CSS générés (chemins absolus dans OBS) | oui |
| `%APPDATA%\LiveSetup\config.toml` | marque, mapping audio, IDs de périphériques | oui |
| `%APPDATA%\LiveSetup\auto_context.json` | règles du preset actif (lu par le daemon) | oui |
| `%LOCALAPPDATA%\LiveSetup\snapshots\<horodatage>\` | snapshots + manifest SHA-256 | oui |
| `%LOCALAPPDATA%\LiveSetup\owned.json` | registre des profils/collections créés par LiveSetup | oui |

## Automatisé vs manuel

| Automatisé | Reste manuel (et pourquoi) |
|---|---|
| Profil vidéo/sortie (résolution, i/s, encodeur, débit, préréglage, format d'enregistrement) | **Clé de stream** : jamais écrite (sécurité) — OBS → Paramètres → Stream |
| Collection : scènes, sources, filtres audio, overlays liés, positions | **Docks / disposition** (`DockState` dans user.ini) : jamais touché, sauf pour faire une place à la fenêtre du chat à sa première pose |
| Sélection profil + collection au relancement (`--profile`, `--collection`) | **Serveur obs-websocket** : à activer une fois (Outils → Paramètres du serveur WebSocket) |
| Périphériques audio par rôle, avec repli (ID → nom → défaut Windows) | **Webcam** si OBS n'en a jamais vu (format `video_device_id` dshow non documenté) |
| Écran de capture (`monitor_id` = chemin d'interface) | Accélération matérielle des sources navigateur (réglage global d'OBS) |
| Snapshot + rollback 1 clic, reprise après crash | Jeux spécifiques de l'Auto-Context : liste d'exécutables à adapter dans le preset |

## Flux d'injection

```
build_plan (dry-run)                         apply
───────────────────                          ─────
détection ─┐                                 1. OBS ouvert ? WM_CLOSE → attente (jamais de kill)
preset ────┼─► Plan {fichiers en mémoire,    2. pré-vol sans FAIL
config ────┘        pré-vol, étapes          3. snapshot (profils, scènes, global.ini, user.ini, overlays)
                    manuelles}               4. overlays → profil → collection → auto_context (atomiques)
                                                └─ erreur ⇒ restauration automatique du snapshot
                                             5. obs64.exe --profile "<nom>" --collection "<nom>" (cwd = bin\64bit)
```

## Budget ressources (mesuré, itération 1)

| | Mesure |
|---|---|
| `livesetup-daemon.exe` (release) | 895 Ko |
| RAM daemon au repos | 1,7 Mo privés / 10,7 Mo working set (DLL système partagées incluses) |
| CPU daemon au repos (20 s) | 0 ms |
| Daemon v0.5.0, bus des overlays actif (20 s) | 0 ms CPU · 1,8 Mo privés / 11,1 Mo working set · 6 threads |
| `livesetup-relay.exe` (release) | 704 Ko, lancé seulement si le relais local est démarré |
| Overlays | `shutdown=true` : le navigateur CEF de chaque overlay est arrêté hors scène |
