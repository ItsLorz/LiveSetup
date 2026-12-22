# Schéma de preset `livesetup/preset@1` (TOML)

Fichiers livrés : `presets/*.toml` (embarqués dans les binaires ; un fichier du même `meta.id`
dans le dossier `presets/` installé les remplace). Validation : `livesetup_core::preset::Preset::validate`.

**Règles transverses**
- Toute table sauf `settings` refuse les clés inconnues (une faute de frappe est une erreur).
- Clés interdites partout (insensible à la casse) : `key`, `stream_key`, `password`, `token`,
  `secret`, `auth`, `authentication`, `bearer`, `oauth`, `api_key`, `client_secret`, …
- Aucun identifiant matériel : on référence des **rôles** (`mic`, `game`, `chat`, `music`,
  `desktop`, `monitoring`) résolus par la calibration locale (`config.toml`, non partagé).
- Les noms de sources, entrées audio et scènes partagent un même espace de noms (contrainte OBS).

## Référence

```toml
schema = "livesetup/preset@1"               # obligatoire

[meta]
id = "fps-competitif"                       # kebab-case ASCII ; nomme le profil LiveSetup_<id>
name = "FPS Compétitif"                     # profil et collection : « LiveSetup - <name> »
version = "1.0.0"
description = "…"
author = "…"
tags = ["fps"]
min_obs = "30.0.0"                          # FAIL au pré-vol si OBS plus ancien
tested_obs = ["33.0.3"]                     # WARN si la branche majeure d'OBS n'y figure pas

[video]
base = "monitor"                            # "monitor" (écran principal) | [l, h]
output = [1920, 1080]                       # "base" | [l, h]
fps = 60                                    # 10,20,24,25,30,48,50,60 → FPSCommon ; sinon FPSInt
downscale = "lanczos"                       # bilinear | bicubic | lanczos | area

[output]
mode = "simple"                             # seul mode généré en itération 1
encoders = ["nvenc", "amd", "qsv", "x264"]  # préférence ; filtrée par la détection (GPU + module OBS)
                                            # valeurs : nvenc, nvenc_hevc, nvenc_av1, amd, amd_hevc, amd_av1, qsv, qsv_av1, x264
video_bitrate_kbps = 6000                   # 500..50000
audio_bitrate_kbps = 160
nvenc_preset = "p5"                         # → [SimpleOutput] NVENCPreset2
x264_preset = "veryfast"                    # → [SimpleOutput] Preset
recording_format = "hybrid_mp4"             # → RecFormat2
recording_quality = "Stream"                # Stream | Small | HQ | Lossless

[audio]
sample_rate = 48000
monitoring_role = "monitoring"              # rôle de sortie utilisé pour l'écoute (casque)

[[audio.inputs]]
role = "mic"                                # rôle résolu par la calibration
name = "Micro"                              # nom de l'entrée dans OBS (unique)
kind = "global_mic"                         # global_mic → AuxAudioDevice1..4
                                            # global_desktop → DesktopAudioDevice1..2
                                            # app_capture → wasapi_process_output_capture (exige app)
                                            # device_input / device_output → source audio de scène
app = "Discord.exe"                         # pour app_capture
volume_db = 0.0                             # converti en multiplicateur linéaire (OBS « volume »)
muted = false
monitoring = "off"                          # off | monitor_only | monitor_and_output
  [[audio.inputs.filters]]
  kind = "noise_suppress"                   # noise_suppress | noise_gate | compressor | limiter | expander | gain
  name = "Suppression du bruit"             # optionnel (unique par source, suffixé sinon)
  obs_id = "…"                              # optionnel : filtre tiers (bypass de la table)
  settings = { method = "rnnoise" }         # transmis tel quel à OBS

[overlay]
theme = "studio"                            # templates/overlays/<theme>/
elements = ["webcam_frame", "starting_soon", "brb", "ending", "info_bar"]

[[sources]]
name = "Capture Écran"
kind = "display_capture"                    # display_capture | game_capture | window_capture | webcam
                                            # overlay | browser | image | color | text | media
obs_id = "…"                                # optionnel : type de source tiers (non vérifiable au pré-vol)
overlay = "starting_soon"                   # pour kind = overlay (doit figurer dans overlay.elements)
settings = { capture_cursor = true }        # écran = celui choisi à l'étape Matériel
  [[sources.filters]]                       # mêmes champs que les filtres audio
  kind = "color_correction"                 # color_correction | chroma_key | sharpness | mask | …

[[scenes]]
name = "Jeu"
role = "game"                               # informatif ; « just_chatting » : caméra et écran placés ensemble
items = [                                   # ordre = empilement (premier = fond)
  { source = "Capture Écran", fit = "canvas" },                            # plein cadre
  { source = "Webcam", rect = [0.80, 0.735, 0.185, 0.235], scale = "cover" }, # fraction du canvas
  { source = "Pause", fit = "canvas", visible = false, locked = true },    # une scène peut en imbriquer une autre
]
# scale : fit (défaut, ratio conservé) | cover (remplit et recadre) | stretch

[auto_context]
debounce_ms = 2500                          # stabilité requise avant bascule
fallback_scene = "Pause"

[[auto_context.rules]]
name = "FPS lancé"
priority = 100                              # la règle vraie de plus haute priorité gagne
when = { process_running = ["cs2.exe"] }    # process_running | foreground_exe | window_title_contains | always
scene = "Jeu"                               # SetCurrentProgramScene
mute = ["Musique"]                          # SetInputMute
unmute = []
volume_db = { "Discord" = -10.0 }           # SetInputVolume (inputVolumeDb)
```

## Sémantique Auto-Context

- `process_running` reste vrai tant que le processus existe : **un Alt-Tab vers Discord ne fait
  pas quitter la scène de jeu**. `foreground_exe` réagit au premier plan (ex. navigateur).
- Les actions ne s'exécutent que si la collection active d'OBS est celle du preset injecté.
- La règle `always` ne fait que **refermer** un contexte automatique : elle ne s'applique ni au
  démarrage, ni après un rechargement, ni si l'utilisateur a changé de scène entre-temps.
- Mode manuel (tray ou interface, fichier `state\scenes-manuel`) : les contextes sont encore calculés
  et journalisés, aucune action n'est envoyée.
- Le changement de **profil** pendant un live est volontairement exclu (OBS le refuse et ce serait
  dangereux) : les règles agissent sur scènes et mix audio.
