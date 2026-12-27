# Notes de format OBS — ce qui est constaté, ce qui reste à vérifier

Le format des fichiers de configuration d'OBS n'est **pas** une API publique. Légende :

- ✅ **Constaté** sur une installation réelle OBS **33.0.3** (Windows 11), lecture seule.
- 🔶 **VERIFY(OBS)** : issu de la connaissance du code source d'OBS, à confirmer en test réel
  (marqué `VERIFY(OBS)` dans le code).

## Installation et dossiers

| Élément | Statut |
|---|---|
| `HKLM\SOFTWARE\OBS Studio` (valeur par défaut) = dossier d'installation | ✅ |
| Version : `obs64.exe` → **FileVersion** 33.0.3 ; ProductVersion binaire = 0.0.0 (ne pas l'utiliser) | ✅ |
| OBS 33 : modules dans `<install>\core\<module>\<module>.dll` ; `obs-plugins\64bit` vide | ✅ |
| ≤ 32 : `obs-plugins\64bit\<module>.dll` ; tiers : `%ProgramData%\obs-studio\plugins\<m>\bin\64bit\` | 🔶 |
| `global.ini [Locations]` Configuration / SceneCollections / Profiles (parent de `obs-studio`, échappé `\\`) | ✅ présence, 🔶 sémantique si déplacé |
| `user.ini [Basic]` Profile / ProfileDir / SceneCollection / SceneCollectionFile (OBS 31+) | ✅ |
| `user.ini [BasicWindow] DockState` (disposition des docks, `QMainWindow::saveState`) | ✅ — modifié **une fois**, à la première pose de la fenêtre « Chat Twitch », pour lui réserver sa place : Qt ouvre un dock inconnu à sa taille minimale, 80 px (`obs/docks.rs`, lecture stricte) |
| `user.ini [BasicWindow] ExtraBrowserDocks` = JSON `[{title, url, uuid}]` : dock ajouté OBS fermé, ouvert à droite au lancement, conservé par OBS. Sans `DockState`, OBS remet ses fenêtres par défaut et masque le dock : LiveSetup attend la préparation suivante | ✅ OBS 33.0.3 (portable) |
| Dossier `.sentinel\run_<uuid>` pendant l'exécution (détection d'arrêt brutal) | ✅ présence, 🔶 rôle exact |
| Marqueur mode portable `portable_mode.txt` | 🔶 |
| Lancement : `--profile <nom>` / `--collection <nom>`, cwd = `bin\64bit` | 🔶 correspondance par *nom* et persistance dans user.ini |

## Profil `basic.ini`

| Clé | Statut |
|---|---|
| `[General] Name` | ✅ |
| `[Output] Mode=Simple`, `Reconnect`, `RetryDelay`, `MaxRetries` | ✅ |
| `[SimpleOutput] VBitrate`, `ABitrate`, `StreamEncoder=nvenc`, `NVENCPreset2=p5`, `Preset=veryfast`, `RecFormat2=hybrid_mp4`, `RecQuality`, `UseAdvanced` | ✅ clés |
| `StreamEncoder` = `amd`, `amd_hevc`, `amd_av1`, `qsv`, `qsv_av1`, `nvenc_hevc`, `nvenc_av1`, `x264` | 🔶 (seul `nvenc` constaté) |
| `RecQuality=Stream` (« identique au stream ») | 🔶 valeur (constaté : `Small`) |
| `[Video] BaseCX/CY`, `OutputCX/CY`, `FPSType=0`, `FPSCommon=60`, `ScaleType`, `ColorFormat=NV12`, `ColorSpace=709`, `ColorRange=Partial` | ✅ |
| `FPSType=1` + `FPSInt` pour des i/s non standard | 🔶 |
| `[Audio] SampleRate`, `ChannelSetup=Stereo`, `MonitoringDeviceId`, `MonitoringDeviceName` | ✅ |
| Valeurs avec `\` écrites `\\` (ex. `FilePath`) | ✅ |
| Aucune `service.json` écrite : OBS crée un service par défaut | 🔶 comportement à l'ouverture |

## Collection de scènes `.json`

| Élément | Statut |
|---|---|
| Racine : `name`, `current_scene`, `current_program_scene`, `scene_order[{name}]`, `sources[]`, `groups[]`, `transitions[]`, `transition_duration`, `saved_projectors[]`, `preview_locked`, `scaling_enabled`, `modules{}` | ✅ |
| `DesktopAudioDevice1` (`wasapi_output_capture`) et `AuxAudioDevice1` (`wasapi_input_capture`) à la racine, `settings.device_id` = `default` ou ID d'endpoint `{0.0.1.00000000}.{guid}` | ✅ |
| `DesktopAudioDevice2`, `AuxAudioDevice2..4` | 🔶 |
| Champs de source : `prev_ver`, `name`, `uuid`, `id`, `versioned_id`, `settings`, `mixers`, `sync`, `flags`, `volume`, `balance`, `enabled`, `muted`, `push-to-*`, `deinterlace_*`, `monitoring_type`, `private_settings` | ✅ |
| `prev_ver` = `(maj<<24)|(min<<16)|patch` (33.0.3 → 553648131) | ✅ |
| Scène = source `id: "scene"`, `settings.items[]`, `id_counter`, `custom_size` | ✅ |
| Élément : `name`, `source_uuid`, `visible`, `locked`, `rot`, `pos`, `scale`, `align` (5 = haut-gauche), `bounds_type`, `bounds_align`, `bounds`, `crop_*`, `id`, `scale_filter`, `blend_method`, `blend_type` | ✅ |
| OBS 33 écrit aussi `pos_rel`, `scale_rel`, `bounds_rel`, `scale_ref`, `version: 2`, `resolution`, `canvas_uuid`, `canvases` | ✅ — **volontairement non écrits** (sauf `canvas_uuid` et `canvases` pour les scènes 9:16 d'Aitum Vertical, `obs/vertical.rs`) : LiveSetup écrit le format absolu historique et laisse OBS migrer. 🔶 vérifier que les positions sont conservées après relance |
| `pos_rel = (pos − taille/2) / (hauteur/2)` | ✅ (calculé sur données réelles ; non utilisé) |
| `bounds_type` 2 = SCALE_INNER, 3 = SCALE_OUTER, 1 = STRETCH ; `bounds_crop` | ✅ 3 + `bounds_crop` (rendu mesuré) ; 🔶 les autres |
| Groupe : `groups[]`, id `group`, `custom_size` + `cx` / `cy`, élément lié par `source_uuid` ; OBS ramène la taille à celle du contenu | ✅ |
| `current_transition` omis (nom localisé « Fondu ») ; `quick_transitions` omis | 🔶 OBS recrée ses transitions par défaut |
| Relax Deluxe, Black and White (HOLO VIP, Team NGP et Girly : même mécanisme) : `transitions[{name, id: "obs_stinger_transition", settings{path, tp_type: 0, transition_point (ms), preload}}]` + `current_transition` = ce nom ; WebM VP9 avec `AlphaMode` | ✅ OBS 33.0.3 (lu par `GetCurrentSceneTransition`, enregistrement relu) |
| Filtres imbriqués dans `filters[]` de la source, mêmes champs qu'une source | 🔶 |

## Identifiants de types

| Type | Statut |
|---|---|
| `monitor_capture` (`settings.monitor_id` = `\\?\DISPLAY#…#{e6f07b5f-…}`, obtenu via `EnumDisplayDevicesW(..., EDD_GET_DEVICE_INTERFACE_NAME)`) | ✅ |
| `monitor_capture` : `method` 0 = automatique, 1 = DXGI, 2 = WGC ; `capture_cursor` | ✅ liste lue dans OBS 33.0.3, image reçue |
| `crop_filter` (`relative`, `left`, `top`, `right`, `bottom`), `mask_filter_v2` (`type` = `mask_alpha_filter.effect`, `image_path`, `stretch`, `opacity`) | ✅ rendu mesuré au pixel |
| Profil `[Output]` : `DelayEnable`, `DelaySec`, `DelayPreserve`, lus au démarrage du stream ; modifiables par `SetProfileParameter` | ✅ 5 s et 15 s mesurées sur un serveur RTMP local |
| `dshow_input` (`video_device_id` = `Nom:chemin encodé`, ex. `#22` dans le chemin) | ✅ — format d'encodage non documenté ⇒ **repris tel quel** des collections existantes |
| `wasapi_input_capture`, `wasapi_output_capture` | ✅ |
| `browser_source` : `is_local_file`, `local_file`, `width`, `height`, `fps_custom`, `fps`, `css`, `shutdown`, `restart_when_active`, `reroute_audio` | 🔶 |
| `game_capture` (`capture_mode = any_fullscreen`, `capture_cursor`, `allow_transparency`) | 🔶 |
| `wasapi_process_output_capture` (`window` = `titre:classe:exe`, `priority` 2 = EXE) | 🔶 |
| `ffmpeg_source` (`is_local_file=false`, `input`, `input_format`, `reconnect_delay_sec`, `hw_decode`…) | 🔶 |
| `color_source_v3`, `text_gdiplus_v3`, `image_source` | 🔶 |
| Filtres : `noise_suppress_filter_v2` (`method`), `noise_gate_filter`, `compressor_filter`, `limiter_filter`, `expander_filter`, `gain_filter`, `color_filter_v2`, `chroma_key_filter_v2`, `sharpness_filter_v2` + leurs clés | 🔶 |

## obs-websocket v5

| Élément | Statut |
|---|---|
| Config : `plugin_config\obs-websocket\config.json` (`server_enabled`, `server_port`, `auth_required`, `server_password`) | ✅ fichier présent, 🔶 clés (non lues pendant l'analyse : contient le mot de passe) |
| Hello/Identify/Identified, auth base64(sha256), op 6/7, `eventSubscriptions = 0` | protocole officiel documenté ; testé contre un faux serveur |
| `SetCurrentProgramScene{sceneName}`, `GetCurrentProgramScene`, `GetSceneCollectionList`, `SetInputMute`, `SetInputVolume{inputVolumeDb}`, `GetStreamStatus`, `GetStats` | documenté ; 🔶 test réel (serveur désactivé sur la machine d'analyse) |

| `GetProfileList` (`currentProfileName`), `SetCurrentProfile{profileName}`, `SetCurrentSceneCollection{sceneCollectionName}`, `GetSceneList` (`scenes[].sceneName`, ordre bas → haut) | documenté ; utilisé par la vérification post-injection de l'UI ; 🔶 test réel |

## Lancement d'OBS : `--profile` / `--collection` (constat du 2026-12-21)

| Élément | Statut |
|---|---|
| OBS lit sa ligne de commande dans la **page de code ANSI** : un nom accentué (`Compétitif`) arrive corrompu (`Comp�titif`), OBS ne trouve pas le profil et retombe **sans erreur** sur le précédent | ✅ constaté dans le log OBS 33.0.3 (v0.1 : « injecté » mais aucune scène visible) |
| Correctif : noms de profil et de collection **repliés en ASCII** (`util::ascii_fold` : `LiveSetup - FPS Competitif`) | ✅ vérifié : log `Command Line Arguments: --profile LiveSetup - FPS Competitif …`, 4 scènes chargées |
| Les noms de **scènes et sources** (dans le JSON, UTF-8) gardent leurs accents | ✅ |
| Filet de sécurité : si obs-websocket est actif, l'UI vérifie la sélection après relance et la corrige via `SetCurrentProfile` / `SetCurrentSceneCollection` | 🔶 chemin non exercé sur la machine d'analyse (serveur désactivé) |

## Activation d'obs-websocket (option Auto-Context)

| Élément | Statut |
|---|---|
| Écrit **OBS fermé** : `server_enabled=true`, port conservé (défaut 4455), mot de passe conservé ou généré (24 caractères, `BCryptGenRandom`) si l'authentification est requise et qu'aucun n'existe ; `first_load=false` | 🔶 clés à confirmer en conditions réelles ; testé sur dossier factice |
| Ce fichier n'entre **pas** dans les snapshots (il contient le mot de passe) : un rollback ne désactive pas le serveur | choix assumé, documenté |

## Webcam : `video_device_id` de `dshow_input` (constat du 2026-12-21)

- Format : `Nom:Chemin`, avec `#` → `#22` et `:` → `#3A` dans chaque partie (`encode_dstr` du plugin win-dshow).
- ✅ L'identifiant construit par LiveSetup à partir de DirectShow (`FriendlyName` + `DevicePath` de la catégorie *Video Input Device*) est identique, caractère pour caractère, à celui écrit par OBS 33.0.3 pour une Logitech C920.
- Les caméras virtuelles (chemin sans `\\?\`, ex. *OBS Virtual Camera*) ne sont jamais choisies automatiquement.

## Chat et alertes Twitch (overlays `chat` / `alerts`)

- ✅ Vérifié le 2026-12-22 sur une chaîne active : connexion IRC anonyme `wss://irc-ws.chat.twitch.tv:443`, `PASS SCHMOOPIIE` + `NICK justinfan<nombre>`, `CAP REQ :twitch.tv/tags twitch.tv/commands`. `ROOMSTATE` arrive à l'entrée, et n'arrive pas si la chaîne n'existe pas.
- 🔶 À vérifier : tags `USERNOTICE` utilisés (`msg-id` = sub, resub, subgift, submysterygift, raid, giftpaidupgrade… ; `msg-param-cumulative-months`, `msg-param-sub-plan`, `msg-param-mass-gift-count`, `msg-param-recipient-display-name`, `msg-param-displayName`, `msg-param-viewerCount`) et `bits` sur `PRIVMSG`.
- Les follows ne passent pas par l'IRC. Le daemon relit `GET /helix/channels/followers` toutes les 5 s quand OBS est ouvert (`livesetup-core/src/twitch.rs`), avec l'autorisation du streamer : « Device Code Grant Flow », client public, permission `moderator:read:followers`. Le champ `total` de la même réponse alimente la barre d'objectif. OBS fermé, l'interface relit ce total elle-même ; un verrou de fichier évite deux renouvellements de jeton en même temps. Sinon, widget tiers.
- TikTok : aucune API publique ne donne le nombre de followers sans application validée par TikTok. LiveSetup le demande donc à la main.
- 🔶 À vérifier avec un vrai identifiant d'application : l'enchaînement complet (code, jeton, renouvellement), testé seulement sur un faux serveur.
- Sources `chat` / `alerts` : `shutdown` et `restart_when_active` à `false` pour garder la connexion d'une scène à l'autre ; `reroute_audio` à `false` (le carillon sort sur la sortie audio Windows, capturée par « Audio Bureau »).

## Format vertical

- Canvas et sortie 1080×1920 (`BaseCX/BaseCY` = 1080/1920 dans `basic.ini`).
- Les écrans plein cadre utilisent `zoom: .5625` en orientation portrait : nécessite le zoom CSS standardisé de Chromium ≥ 128. ✅ OBS 33.0.3 embarque CEF/Chromium 150.
- 🔶 Zones d'interface TikTok LIVE (en-tête, boutons, saisie) : valeurs approximatives, à confirmer sur un vrai live.

## Multistream & Dual-Preview (v0.5.0) — à vérifier en test réel

- ✅ `--multi` (2e instance sans avertissement), `GetStreamServiceSettings` / `SetStreamServiceSettings` (obs-websocket v5).
- 🔶 Réglages `rtmp_custom` `{ server, key, use_auth }` et `rtmp_common` `{ service: "Restream.io", server, key }` d'OBS 33.
- 🔶 Sélection enregistrée dans `user.ini` à la fermeture d'une instance `--multi` ; serveur obs-websocket de la 2e instance (même port → inactif).
- 🔶 Origine WebSocket envoyée par le CEF d'obs-browser pour une page `local_file` (bus local).
- 🔶 Plugins : DLL `vertical-canvas` (Aitum Vertical), `obs-multi-rtmp` ; chargement depuis `<config OBS>\plugins` sous Windows.
- ✅ Journal d'OBS : section « Loaded Modules: », lignes « Failed to load module file ».
- Jamais écrit : `service.json`, configuration des plugins (sauf une sortie vide ajoutée à Aitum Vertical quand il n'en a aucune).
Détails : [MULTISTREAM.md](MULTISTREAM.md).