# Multistream & Dual-Preview — architecture, contrats, tests (itération 1, v0.5.0)

Légende : ✅ vérifié (documentation officielle ou test réel), 🔶 **à vérifier en test réel**
(rien n'est inventé : chaque point 🔶 est un comportement d'OBS, d'un plugin ou d'un service
que le code suppose et que seul un essai sur la machine du streamer confirme).

## 1. Architecture

```
                         ┌──────────────── livesetup-ui (LiveSetup.exe, à la demande) ────────────────┐
                         │ tiroir « Multistream & Dual-Preview » · LiveSetup.exe --obs-vertical <id>  │
                         └──────┬───────────────────────────┬───────────────────────────┬─────────────┘
                                │ multistream.toml (sans clé) │ secrets DPAPI             │ spawn
                                ▼                             ▼                           ▼
 ┌────────── livesetup-core ──────────┐   ┌──────── livesetup-multistream ────────┐   livesetup-relay.exe run
 │ obs::plugins  détection DLL         │   │ target      cibles, clés, URL, masquage│   (superviseur, Job Windows)
 │ dual          dock / 2e instance,   │   │ mediamtx    mediamtx.yml local / VPS   │     ├─ mediamtx.exe (127.0.0.1)
 │               lanceur, garde VRAM,  │   │ preflight   upload, 16:9+9:16, ports,  │     └─ ffmpeg -c copy × N cibles
 │               rétablissement user.ini│   │             VRAM, binaires             │
 │ inject        companion (9:16 sans  │   │ obs_service Restream / relais → OBS    │   state/relay-status.json
 │               fermer OBS) + snapshot│   │ multirtmp   journal OBS, guide         │        ▲ lu toutes les 5 s
 │ bus           WebSocket 127.0.0.1   │   │ net         test d'ingest, HTTP local  │        │
 │ obsws         emit_event + id       │   │ relay       superviseur, backoff       │   livesetup-daemon (tray)
 │ detect::gpu   VRAM (DXGI 1.4)       │   │ status      état publié (sans secret)  │   ├─ bus des overlays :4466
 └─────────────────────────────────────┘   └────────────────────────────────────────┘   └─ infobulle « Multistream 2/3 »
```

Coût au repos : rien de nouveau ne tourne si le multistream est coupé. Le daemon gagne un
thread d'écoute (bus) qui dort sur `accept()`, et relit un petit JSON toutes les 5 s **uniquement**
quand le relais tourne. Le superviseur du relais dort 500 ms entre deux tours ; ffmpeg en
`-c copy` ne décode ni ne réencode rien.

## 2. Contrats

### 2.1 Overlays : même contrat, trois chemins

`window.LiveSetupOverlay` (`setState`, `setTheme`, `setCountdown`, `triggerAlert`) est inchangé.
Un appel arrive par :

| Chemin | Atteint | Utilisé par |
|---|---|---|
| obs-websocket `CallVendorRequest` → obs-browser `emit_event` ✅ (OBS 33.0.3) | l'OBS principal | UI, daemon |
| **bus local** `ws://127.0.0.1:4466/overlay` (nouveau) | **toutes** les instances (dont OBS Vertical) | UI, daemon |
| `postMessage` | l'aperçu de l'application | UI |

Message (8 Kio max) : `{ "method": "triggerAlert", "args": [ … ], "id": "a1b2c3d4" }`. La page
ignore un `id` déjà reçu (32 derniers) : l'UI et le daemon envoient **le même id** sur les deux
premiers chemins (`livesetup_core::bus::dispatch`), l'alerte ne s'affiche qu'une fois.

Sécurité du bus : 127.0.0.1 uniquement ; abonnement autorisé sans `Origin`, avec `null`,
`file://` ou `http://absolute` (pages locales d'OBS) — un site web ouvert dans un navigateur est
refusé (403) ; publication réservée à LiveSetup (`/publish?token=…`, jeton aléatoire
`state/bus.token`, aucune origine navigateur acceptée) ; méthodes limitées aux 4 du contrat ;
64 abonnés max.

🔶 Origine envoyée par le CEF d'obs-browser pour une source `local_file` (supposée `null` ou
`file://`, comme Chromium) — si la page d'OBS est refusée, le journal d'OBS montre une erreur
WebSocket 403 au chargement de la source.

### 2.2 `multistream.toml` (dossier de données, **sans aucune clé**)

```toml
mode = "relay"            # off | relay | restream | multi_rtmp
upload_kbps = 20000       # mesuré (test Twitch) ou déclaré
vertical_live = false     # le 9:16 part-il en direct en même temps ?
[relay]
host = "local"            # local | vps
vps_url = ""              # rtmp://mon-vps:1935 (retiré des exports)
rtmp_port = 1935
api_port = 9997
[[targets]]
id = "twitch"             # a-z 0-9 -, 24 max
name = "Twitch"
platform = "twitch"       # twitch | youtube | kick | custom
ingest = "rtmp://live.twitch.tv/app"   # rtmp:// rtmps:// srt://, sans identifiants
enabled = true
feed = "horizontal"       # horizontal (16:9) | vertical (9:16)
```

Secrets DPAPI (`state/secrets/*.dpapi`, compte Windows courant) : `ms-key-<id>`,
`ms-restream-key`, `ms-vps-publish` (mot de passe de publication vers le VPS, généré),
`ms-obs-service-backup` (service de diffusion d'OBS avant remplacement — il contient ta clé).

### 2.3 État du relais `state/relay-status.json`

`{ pid, running, updated_unix, source_ready, vertical_ready, error, targets: [{ id, name, state,
bitrate_kbps, speed, uptime_s, restarts, retry_in_s, last_error, suspect_key }] }` —
`state` ∈ `waiting | connecting | live | retrying | failed | disabled`. Plus vieux que 10 s =
relais arrêté. `last_error` est masqué (`***` à la place de la clé).

### 2.4 Commandes

`livesetup-relay run | stop | status | test [id] | bandwidth <id> [kb/s] | config | vps-bundle <dossier>`
· `LiveSetup.exe --obs-vertical <preset>` (lanceur sans fenêtre) · `LiveSetup.exe --open multistream`
(menu du daemon).

## 3. Dual-Preview 16:9 + 9:16

| | Dock vertical détecté | Aucun plugin (repli multi-instance) |
|---|---|---|
| Détection | DLL `vertical-canvas.dll` ✅ (buildspec du plugin) dans `%ProgramData%\obs-studio\plugins\vertical-canvas\` (à plat ou `bin\64bit`, 🔶 selon l'installateur), `<OBS>\obs-plugins\64bit` ou `<config OBS>\plugins` | — |
| Automatisé | **scènes 9:16 complètes** écrites dans la collection, OBS fermé, sur le canevas « Aitum Vertical » (`obs/vertical.rs`) et reliées aux scènes 16:9 (`settings.canvas`) ; clé et serveur envoyés par le vendor obs-websocket ; départ et arrêt du live TikTok ; sync des overlays | profil + collection 1080×1920 **sans fermer OBS**, lanceur `OBS Vertical.cmd`, garde VRAM/NVENC, sync des overlays, rétablissement de la sélection principale |
| Manuel | rien. Afficher le dock « Vertical » est facultatif (aperçu) | placer la fenêtre OBS Vertical ; clé de stream 9:16 |
| Pourquoi manuel | aucune requête de création de scène dans le vendor `aitum-vertical-canvas`, d'où l'écriture dans la collection ; la disposition des docks d'Aitum (`DockState`, binaire Qt) n'est **jamais** écrite | — |

Aitum Vertical, d'après son code source (dépôt Aitum/obs-vertical-canvas, v1.6.9 du 2026-12-08) :
`plugin_config/vertical-canvas/config.json` contient les clés de stream du 9:16 (`stream_outputs`,
`stream_key`). Une seule exception à « jamais touché » : si aucune sortie n'existe, LiveSetup y ajoute une sortie **vide**, OBS fermé, avec une copie `.livesetup-bak` (sans elle, le plugin ignore la clé envoyée). Une sortie existante n'est jamais modifiée. LiveSetup **ne le copie plus dans les snapshots**
(les entrées `plugin-*` des snapshots v0.5.0 sont ignorées au rollback, pour ne jamais supprimer une
configuration installée après le snapshot). Le plugin refuse de se charger si « Aitum Stream Suite »
est présent, et interroge `api.aitum.tv` au démarrage (vérification de mise à jour). Les scènes
d'Aitum peuvent réutiliser une source existante (`obs_scene_add`) : dans OBS 33.0.3, menu **+ de
« Vertical Sources » → Navigateur web → « 9:16 · … »** (sous-menu, pas de case à cocher). ✅
(2026-12-21) Une source Navigateur s'affiche dans le canevas vertical, et `emit_event` (obs-websocket)
l'atteint : une seule alerte test s'est affichée simultanément en 16:9 et en 9:16, sans le daemon.

Écriture « compagnon » (`ApplyOptions::companion`) : OBS peut rester ouvert, car il n'a ouvert
ni ce profil ni cette collection ; **refus** sinon (OBS l'écraserait en fermant). Snapshot avant
écriture, `auto_context.json` du 16:9 conservé, pas de relance, pas de WebSocket.

2e instance : `obs64.exe --multi --profile … --collection …` ✅ (`--multi` : option documentée
d'OBS). ✅ (constaté le 2026-12-21) La 2e instance enregistre **sa** sélection dans `user.ini` dès
son ouverture ; si l'OBS principal ferme après elle, il réécrit la sienne. Sinon, le lanceur attend sa fin puis, si aucun OBS ne tourne et que `user.ini` désigne le
profil 9:16, rétablit les 4 clés `[Basic]` (Profile, ProfileDir, SceneCollection,
SceneCollectionFile) — contrôle « seules ces lignes changent » avant écriture, copie
`user.ini.livesetup-bak`, **jamais** global.ini (OBS < 32 : message, rien d'écrit).
✅ La 2e instance partage la config obs-websocket : « Listen failed » sur 4455 dans son journal
→ pas de pilotage WebSocket de l'instance verticale, d'où le bus.

⚠ **Limite constatée (OBS 33.0.3, obs-browser 2.27.6)** : ouverte **en même temps** que l'OBS
principal, la 2e instance journalise `[obs-browser]: CEF failed to initialize. Exit code: 24`
(cache CEF `plugin_config/obs-browser` déjà verrouillé) → **toutes ses sources Navigateur restent
noires**, overlays 9:16 compris, donc le bus n'a rien à piloter. Ouverte seule, elle démarre CEF
normalement. `dual::multi_instance_cef_failed` lit le journal et l'UI l'affiche (`dual.cef`).
Pour un 9:16 avec overlays **à côté** du 16:9 : Aitum Vertical (mode dock). OBS n'a pas d'option
de ligne de commande documentée pour séparer ce cache : rien n'est contourné.

Garde VRAM : compteur Windows `\GPU Adapter Memory(*)\Dedicated Usage` (PDH, tous processus) ✅.
Le budget DXGI 1.4 (`QueryVideoMemoryInfo`) a été abandonné : il ne compte que le processus
appelant (7,2 Go « libres » affichés pour 4,7 Go réellement occupés). Coût mesuré d'une
2e instance : **+58 Mo** de VRAM et 181 Mo de RAM, sans sources Navigateur actives ; estimation
conservée à 700 Mo pour une instance avec overlays et encodage 🔶 ;
refus sous 800 Mo libres, avertissement sous 1,4 Go. NVENC : 2 sessions simultanées 🔶 (limite
des GeForce relevée au fil des pilotes NVIDIA).

## 4. Multistream Engine

| Mode | Flux | Upload PC | Encodages | LiveSetup fait | Reste manuel |
|---|---|---|---|---|---|
| Relais local | OBS → MediaMTX 127.0.0.1 → ffmpeg ×N | × N cibles | 1 | config MediaMTX, superviseur, reconnexion, métriques, service OBS | installer `mediamtx.exe` + `ffmpeg.exe` dans `%APPDATA%\LiveSetup\bin` |
| Relais VPS | OBS → VPS → ffmpeg ×N | × 1 | 1 | `mediamtx.yml`, `push.sh`, `keys.env.example`, mot de passe de publication, service OBS | déposer les fichiers, remplir `keys.env` **sur le VPS** |
| Restream | OBS (service natif) → Restream | × 1 | 1 | clé chiffrée, service `Restream.io` d'OBS | choisir les plateformes dans Restream (leurs CGU) |
| obs-multi-rtmp | plugin dans OBS | × N | 1 à N | détection, chargement constaté dans le journal, alerte débit, snapshot de sa config, guide, « Copier la clé » | ajouter les cibles dans le dock « Multiple output » |

LiveSetup ne contourne aucune plateforme : chaque cible reçoit le flux sur son serveur
d'ingestion officiel avec la clé fournie par le streamer ; Restream est utilisé via son service
OBS standard.

### 4.1 Relais local — cycle de vie (`relay.rs`)

1. `mediamtx.yml` régénéré dans `state/relay/` (RTMP + API sur 127.0.0.1, RTSP/HLS/WebRTC/SRT
   coupés, publication/lecture réservées à `127.0.0.1`/`::1`), MediaMTX lancé dans un Job Windows
   « kill on close » (les enfants meurent avec le superviseur).
2. Toutes les 2 s : `GET /v3/paths/list` 🔶 (champ `ready` des `items`) → flux
   `livesetup/main` (16:9) / `livesetup/vertical` (9:16) prêts ?
3. Flux prêt → `ffmpeg -rw_timeout 10000000 -i rtmp://127.0.0.1:1935/livesetup/main -map 0 -c copy
   -f flv -flvflags no_duration_filesize <ingest>/<clé>` par cible ; métriques par
   `-progress pipe:1 -stats_period 2` ✅ (`bitrate`, `speed`, `total_size`).
4. ffmpeg arrêté → backoff 2, 4, 8, 15, 30, 60 s (remis à zéro après 60 s en direct). Échec
   « rapide » (< 8 s) ×3 → `suspect_key` (« clé refusée ? ») ; ×6 → `failed`, plus de tentative
   (on ne martèle pas la plateforme). MediaMTX arrêté → relancé avec le même backoff.
5. `state/relay.stop` → arrêt propre en < 1 s.

OBS publie vers `rtmp://127.0.0.1:1935/livesetup`, clé `main` (9:16 : `vertical`) ; VPS :
`rtmp://<vps>:1935/livesetup`, clé `main?user=livesetup&pass=…` ✅ (identifiants RTMP en
paramètres de requête, documentation MediaMTX).

### 4.2 Branchement d'OBS (`obs_service.rs`)

`GetStreamServiceSettings` ✅ → sauvegarde **chiffrée** (sauf si c'est déjà un service posé par
LiveSetup) → `SetStreamServiceSettings` ✅ ; OBS persiste lui-même `service.json` (LiveSetup
n'écrit jamais ce fichier). Refusé si `GetStreamStatus.outputActive`. « Rétablir » repose le
service d'origine tel quel.
- Relais : `rtmp_custom` `{ server, key, use_auth: false }` 🔶 (noms de champs du service
  personnalisé d'OBS 33).
- Restream : `rtmp_common` `{ service: "Restream.io", server: "rtmp://live.restream.io/live", key }`
  🔶 (nom exact de l'entrée dans `rtmp-services/services.json` de l'OBS installé).

### 4.3 Tests de connexion

- « Tester la connexion » : DNS + 3 connexions TCP (latence médiane) + poignée de main RTMP
  (C0/C1 → S0 = 3) ✅ — **aucune clé envoyée, rien de publié**. Constat 2026-12-21 :
  `live.twitch.tv` 6 ms, serveur RTMP OK. rtmps:// : TCP seulement ; srt:// : non testable sans
  publier.
- « Tester le débit » (Twitch) : mire x264 ~12 s vers `…/<clé>?bandwidthtest=true` ✅ (paramètre
  Twitch : rien n'est diffusé) ; mesure le débit réellement écoulé et valide la clé.

## 5. Pré-vol (`preflight.rs`)

Budget d'upload = débit OBS (lu dans le profil : `[SimpleOutput] VBitrate + ABitrate` ✅, ou
`streamEncoder.json` `bitrate` + `[AdvOut] Track1Bitrate` en mode Avancé) × flux sortants
× 1,05 (surcoût RTMP/TCP) :

| Mode | Flux sortants du PC |
|---|---|
| Relais local / Multi-RTMP | une par cible (+ la sortie principale en Multi-RTMP) |
| Relais VPS / Restream / désactivé | une par format diffusé (16:9, + 9:16 si « en direct ») |

≤ 75 % de l'upload : OK · ≤ 90 % : avertissement · au-delà : **bloquant**. Upload inconnu :
avertissement. 16:9 + 9:16 en direct : avertissement (2 encodages) ou bloquant si aucune sortie
verticale n'est préparée. Ports 1935 / 9997 / 4466 : occupés par un autre programme →
bloquant pour le relais local (le daemon / relais LiveSetup ne compte pas comme conflit).
VRAM < 300 Mo libres (+ 700 si 9:16) : avertissement. Binaires manquants, plugin absent ou non
chargé, aucune cible : bloquant.

## 6. Plan de tests et cas limites

| Cas | Comportement attendu | Couverture |
|---|---|---|
| Coupure d'une cible | ffmpeg relancé avec backoff ; les autres cibles continuent ; badge « Reconnexion dans N s » ; tray ⚠ | `relay::worker_restarts_dead_target_and_skips_missing_key`, `backoff_*` ; 🔶 réel : couper le Wi-Fi 20 s pendant un relais |
| Clé invalide | refus de forme à la saisie (espace, `/`…) ; avertissement de format (Twitch `live_`, YouTube 5 groupes, Kick `sk_` 🔶) ; en direct : 3 échecs rapides → « clé refusée ? », 6 → échec définitif ; test Twitch : erreur explicite | `target::validation_and_ids`, `backoff_*` ; UI vérifiée (refus « abcd efgh ») |
| Clé absente | cible « Clé manquante », aucun ffmpeg lancé | `worker_…_skips_missing_key` |
| Saturation upload | > 90 % bloquant, > 75 % avertissement ; vitesse ffmpeg < 1 visible par cible | `preflight::upload_saturation_blocks` |
| 16:9 + 9:16 en parallèle | avertissement 2 encodages, budget cumulé | `dual_parallel_is_flagged…` |
| Absence de plugin vertical | repli multi-instance, garde VRAM, lanceur | `plugins::finds_plugins…` (liste vide), UI vérifiée |
| VRAM saturée | lancement d'OBS Vertical refusé avec message | `dual::vram_guard_levels` |
| OBS a ouvert la collection 9:16 | préparation refusée avant tout snapshot | `inject::companion_vertical_keeps_main_setup_and_rolls_back` |
| Rollback OBS 33.0.3 | le snapshot pris avant la préparation 9:16 restaure exactement profils/scènes ; global.ini et user.ini intacts | même test + constat UI sur OBS factice (global.ini identique octet pour octet) |
| Sélection volée par OBS Vertical | 4 clés rétablies dans user.ini, rien d'autre ; jamais global.ini | `dual::restore_selection_only_touches_four_keys_in_user_ini` |
| Clés au repos | aucune clé en clair dans le dossier de données | `target::config_roundtrip_never_contains_keys` + constat UI |
| Bus : site web malveillant | abonnement refusé (403), publication sans jeton refusée | `bus::overlays_receive_published_calls_and_intruders_are_refused` |
| Doublon bus + obs-websocket | une seule alerte | constat Chromium (bout en bout) |
| Ports occupés | bloquant (relais local) | `preflight::missing_binaries_busy_ports_and_plugins` |
| obs-multi-rtmp incompatible | « non chargé par OBS » d'après le journal | `multirtmp::reads_loaded_and_failed_modules` |

Constat bout en bout 2026-12-21 (sans OBS) : UI → `obs_overlay` → bus du daemon → page
`alerts.html` 9:16 réelle (file://, Chromium) : alertes affichées, doublon ignoré, alerte de test
non retenue.

### À faire en test réel (OBS 33.0.3) — 🔶

1. ✅ **Bus + obs-websocket** (2026-12-21) : alerte test affichée par l'OBS principal. ✅ Bus reçu
   dans OBS (OBS Vertical ouvert seul) : 3 pages connectées à 127.0.0.1:4466 (origine du CEF
   acceptée), alerte affichée une seule fois malgré le double envoi bus + obs-websocket.
2. ✅ **OBS Vertical** (2026-12-21) : pas d'avertissement « déjà lancé », +58 Mo VRAM ; les deux
   ordres de fermeture laissent `user.ini` sur la sélection principale (`obs-vertical.log` :
   « sélection rétablie : true » quand OBS Vertical ferme en dernier). ⚠ sources Navigateur noires
   en parallèle (ci-dessus).
3. ✅ **Aitum Vertical 1.6.9** (2026-12-21) : l'installateur copie la DLL dans
   `%ProgramData%\obs-studio\plugins\vertical-canvas\vertical-canvas.dll` (à plat, chargée par OBS)
   **et** dans `<OBS>\obs-plugins\64bit` (ignorée : « Skipping legacy plugin… already loaded »).
   « Préparer le 9:16 » OBS ouvert → 8 sources créées, aucune source existante modifiée, global.ini et
   user.ini identiques ; ajout dans le canevas via le sous-menu ; alerte test visible dans les deux
   canevas. Les scènes d'Aitum sont sauvées par OBS dans la collection (clé `canvases` + scènes au
   niveau des `sources`) — format non documenté, toujours non écrit par LiveSetup.
   🔶 Restant : scènes liées 16:9 ↔ 9:16 suivies par l'Auto-Context.
4. **Relais local** : `mediamtx.exe` ≥ 1.9 + `ffmpeg.exe` dans `%APPDATA%\LiveSetup\bin`,
   2 cibles, live de 10 min ; couper une cible (mauvaise clé) → les autres restent en direct.
5. **Service OBS** : « Brancher OBS » puis « Rétablir » → Paramètres → Stream identique à avant.
6. **Restream** : nom `Restream.io` reconnu par OBS 33 (Paramètres → Stream affiche Restream).
7. **obs-multi-rtmp** : section « Loaded Modules » du journal ; emplacement de sa configuration.
