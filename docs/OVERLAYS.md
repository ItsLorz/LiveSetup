# Overlays : architecture, contrat commun, thème 3D Studio

> Légende : ✅ vérifié sur la machine de dev (OBS 33.0.3, CEF/Chromium 150) · 🔶 VERIFY : à confirmer lors des tests réels.

## 1. Architecture

```
templates/overlays/
├── _base/                 structure commune à tous les thèmes
│   ├── *.html             9 éléments : starting_soon, brb, ending, just_chatting, webcam_frame, info_bar, chat, alerts, backdrop
│   ├── base.css           mise en page 16:9 + portrait 9:16 (zoom .5625, zones TikTok)
│   ├── overlay-api.js     contrat window.LiveSetupOverlay (chargé avant tout le reste)
│   ├── livesetup.js       horloge, compte à rebours, rotation des réseaux
│   ├── twitch.js chat.js alerts.js   seuls scripts autorisés à joindre Internet (IRC Twitch anonyme)
│   └── theme.js           point d'entrée de thème vide (module ES)
├── _vendor/               Three.js r188 (MIT), modules ES aplatis, copiés seulement pour les thèmes WebGL
├── studio/                3D Studio : theme.css, theme.js, studio-scene.js, studio-assets.js
├── eclipse/              Éclipse : theme.css, theme.js, eclipse-sky.js (WebGL2), pages dédiées
├── tryhard/              FPS Tryhard : theme.css, theme.js (télémétrie, glitch), info_bar.html (bande / plaque)
scripts/blender/studio_assets.py   génération headless des assets 3D
```

**Génération** (`crates/livesetup-core/src/overlay.rs`) : `_base` + fichiers du thème (le thème peut remplacer un fichier de base) + `_vendor` si `ThemeInfo.webgl`. Les `.html` / `.css` sont templatés (`{{var}}` échappé, `{{{var}}}` brut) ; les `.js` sont copiés tels quels. Sortie : un dossier plat, écrit de façon atomique. Tout est embarqué dans l'exécutable ; `LIVESETUP_ASSETS=<repo>` lit les fichiers du disque pour itérer sans recompiler.

**Chargement dans une page** :

```html
<link rel="stylesheet" href="base.css"><link rel="stylesheet" href="theme.css">
<script type="importmap">{"imports":{"three":"./three.module.js"}}</script>
<body data-element="starting_soon"> …
<script src="overlay-api.js"></script>      <!-- contrat -->
<script src="livesetup.js"></script>        <!-- + chat/alertes selon l'élément -->
<script type="module" src="theme.js"></script>
```

**Injection OBS** : une source Navigateur par élément, fichier local (`is_local_file`), à la taille exacte de son emplacement. 60 i/s pour Starting Soon / Pause / Fin / Just Chatting et pour tout le look Éclipse (`ThemeInfo.smooth`), 30 i/s pour ce qui reste à l'écran pendant la partie avec les autres looks. Les sources plein cadre redémarrent à l'activation (`restart_when_active`) : l'entrée 3D est rejouée à chaque passage sur la scène. Une source n'a qu'une taille (celle de son premier emplacement) : chaque overlay garde les mêmes dimensions dans toutes les scènes (test `overlay_sources_keep_one_size_across_scenes`), donc rendu à l'échelle 1, texte net. CSS personnalisé = CSS par défaut d'obs-browser (fond `rgba(0,0,0,0)`) : l'alpha reste garanti. Permissions de page (`webpage_control_level`) : 1 « lecture du statut d'OBS » pour les overlays LiveSetup, 0 pour un widget tiers. ✅ OBS 33.0.3 : `GetInputDefaultSettings(browser_source)` renvoie ce CSS par défaut et `webpage_control_level` = 1. 🔶 OBS charge les fichiers locaux via `http://absolute/…` : modules ES et import map fonctionnent dans CEF 150, à confirmer dans le journal OBS (les erreurs console y sont reportées).

## 2. Contrat `window.LiveSetupOverlay` (v2)

Ajouts de la v2 (le tableau ci-dessous reste valable) : `config` (pseudo, couleurs, réseaux, format), `configure(config)`, `setSafeZones(true)` (ou `?safe`), `setState('starting' | 'live' | 'pause' | 'ending' | 'webcam')`, `loop((dt, t) => …)` (boucle partagée, arrêtée quand la source est masquée), `motion.reduced`, et `setPaused` réservé aux aperçus. `<body data-state>` suit la phase.

- **Méthodes acceptées de l'extérieur** : `OVERLAY_METHODS` (`obsws.rs`) ; le test `overlay_methods_match_the_js_contract` la compare à `overlay-api.js`.
- **Arguments simples** : la requête `emit_event` d'obs-browser ne garde que les tableaux d'objets (constaté dans OBS 33.0.3) ; LiveSetup envoie donc aussi les arguments en texte JSON (`argsJson`).
- **`setSafeZones`** ne concerne que les sources plein cadre (`body.scr`).
- **État envoyé** : `scene` par OBS (`obsSceneChanged`), `live` / `streamStart` par le daemon, `mic` par le daemon et le Mode Live.

### Design system (`_base/base.css`)

| Jeton | Valeur (canvas 1080p) |
|---|---|
| `--u` | 1 px de référence : 16:9 → `100vh/1080`, 9:16 → `100vw/1080` |
| `rem` (écrans plein cadre) | 10 px de référence, identique en 720p, 1080p et 1080×1920 |
| Marges sûres | 96 px horizontales / 72 px verticales (16:9), 72 px (9:16) |
| Grille | 12 colonnes de 122 px, gouttière 24 px |
| Zones sûres | `.ls-safezones` : titre / action en 16:9, interface TikTok en 9:16 (15 % haut, 38 % bas, boutons à droite) |


| Membre | Effet |
|---|---|
| `element`, `format` | élément courant ; `horizontal` / `vertical` d'après la taille de la source |
| `setState({ scene, live, … })` | fusionne l'état, pose `body[data-scene]`, émet `state` (le thème 3D joue sa sortie au changement de scène) |
| `setTheme({ accent, accent2, bg, text, pseudo })` | met à jour les variables CSS (`#RRGGBB` uniquement) et le pseudo, émet `theme` (matériaux et lumières 3D recolorés à chaud) |
| `setCountdown(sec)` | relance le compte à rebours (0 à 7200 s) |
| `triggerAlert({ kind, kicker, name, detail, msg, test })` | affiche une alerte dans la file (`kind` : sub, gift, raid, bits ; textes tronqués) ; `test: true` (boutons de LiveSetup) : jamais retenue comme dernière alerte |
| `on(ev, fn)` / `off(ev, fn)` | abonnement : `state`, `theme`, `countdown`, `alert` |

Branchements, tous locaux et limités aux 4 méthodes ci-dessus :

1. **OBS (obs-browser)** : `obsSceneChanged` → `setState({ scene })` ; `obsStreamingStarted/Stopped` → `live`. ✅ événements documentés d'obs-browser.
2. **obs-websocket v5** 🔶 :
   ```json
   { "op": 6, "d": { "requestType": "CallVendorRequest", "requestId": "1",
     "requestData": { "vendorName": "obs-browser", "requestType": "emit_event",
       "requestData": { "event_name": "livesetup",
         "event_data": { "method": "triggerAlert", "args": [{ "kind": "raid", "name": "Lorzkr", "detail": "42 viewers" }] } } } } }
   ```
   La page reçoit `window` → événement `livesetup` (`detail` objet ou chaîne JSON, les deux sont acceptés).
3. **Aperçu de l'application** : `iframe.contentWindow.postMessage({ livesetup: { method, args } }, '*')`, accepté seulement depuis la fenêtre parente. L'étape 2 s'en sert : couleurs appliquées à chaud par `setTheme` (aucun rechargement, la 3D ne clignote pas), boutons « Tester une alerte » (`triggerAlert`, 4 types à tour de rôle), « Changer de scène » (`setState`, puis rechargement comme `restart_when_active`), « Fin du compte à rebours » (`setCountdown(10)`).
4. **Depuis LiveSetup vers OBS** (`ObsClient::overlay_call`, même requête que ci-dessus, méthodes limitées à `OVERLAY_METHODS`) : écran final → « Envoyer une alerte test » / « Relancer le compte à rebours » ; Auto-Context (daemon) → `setState({ live, streamStart })` au début et à la fin du live (`streamStart` = heure actuelle − `outputDuration` de `GetStreamStatus`), un seul appel par changement d'état. Les sources masquées (arrêtées) ne reçoivent rien.

### Bus local (v0.5.0, Dual-Preview)

Dans OBS (`window.obsstudio`), chaque page s'abonne aussi à `ws://127.0.0.1:4466/overlay` (daemon) : c'est le seul chemin qui atteint une 2e instance « OBS Vertical ». Chaque appel porte un `id` : reçu deux fois (bus + obs-websocket), il n'est exécuté qu'une fois. Détails, sécurité et points à vérifier : [MULTISTREAM.md](MULTISTREAM.md).

## 3. Thème « 3D Studio »

- **Rendu** (`studio-scene.js`) : `WebGLRenderer({ alpha: true, premultipliedAlpha: true })`, fond effacé à alpha 0, tone mapping ACES, environnement `RoomEnvironment` passé dans `PMREMGenerator` (HDRI procédural, aucun fichier). Matériaux `MeshPhysicalMaterial` : chrome (clearcoat), anodisé (couleur 1), gemme irisée facettée ; lumières rim aux couleurs 1 et 2.
- **Mouvement** : micro-parallaxe (orbite de Lissajous ±0,35 unité), bokeh dont la taille et la douceur dépendent de l'écart au plan de netteté (profondeur de champ simulée, sans post-traitement), entrée 3D (dézoom + rotation sur 2,2 s), chorégraphie par écran (Starting Soon : gyroscope ; Pause : respiration lente ; Fin : ouverture), sortie 0,8 s sur changement de scène.
- **Cadre webcam** : caméra orthographique au pixel près, biseau extrudé (ou `LS_Frame_16x9` de Blender si la source est en 16:9), liseré couleur 2, reflet qui fait le tour. Centre vide : la webcam reste intacte. Mélange normal (pas d'additif) au-dessus de la webcam.
- **Replis déterministes** : pas de WebGL 2, échec de chargement ou `?nogl` → `body.no-webgl` et décor CSS équivalent (anneaux en `conic-gradient` masqué, biseau CSS). Pas de `studio-assets.js` Blender → géométrie procédurale identique. Aucune ressource réseau.
- **Coût** : rendu plafonné à 60 i/s (30 pour le cadre webcam et le fond vertical) ; pire image mesurée 7,3 ms à 1920×1080 (GPU de dev, Chromium).

## 4. Thème « Éclipse »

- **Idée** : une éclipse solaire qui raconte le live. Avant le live, la lune glisse vers le soleil et le compte à rebours s'affiche dedans ; la totalité tombe à zéro. Pause = totalité, temps de pause dans le disque. Fin = la lune s'écarte, anneau de diamant.
- **Rendu** (`eclipse-sky.js`) : un seul contexte WebGL2 et un seul shader (couronne, chromosphère, étoiles, grain anti-banding), aux couleurs 1 et 2. Libéré à la fermeture de la page.
- **Just Chatting** : horizon de planète éclairé par la couronne, sous l'écran et la caméra.
- **Cadre webcam** : anneau de lumière et point lumineux qui en fait le tour, centre vide. Chat à croissants, alertes en éclipse, bandeau avec phase de lune.
- **Repli** : sans WebGL2 (`?nogl`), éclipse en dégradés CSS. « Réduire les animations » est respecté.

### Caméra : fenêtre et masque

Chaque look décrit la fenêtre de son cadre (marge + coins ronds ou coupés) dans `camframe.rs` ; `cam-shape.js` fait le même calcul pour les aperçus (test de parité). Dans OBS, chaque scène avec cadre contient un groupe « Caméra · <scène> » :

1. la caméra remplit le groupe sans déformation (`OBS_BOUNDS_SCALE_OUTER` + `bounds_crop`), avec 4 px de marge de chaque côté ;
2. le filtre « Fenêtre du cadre » (`crop_filter`) retire cette marge ;
3. le filtre « Masque du cadre » (`mask_filter_v2`) découpe la forme exacte, image générée par LiveSetup.

La marge est nécessaire : OBS recadre au pixel entier de la caméra, l'image agrandie peut sinon finir un ou deux pixels avant le bord.

## 5. Thème « FPS Tryhard »

- **Anti-occlusion** (`ThemeInfo.hud_safe`, `layout::adapt(preset, format, thème)`) : thème FPS Tryhard + preset taggé `fps` (`layout::is_fps` ; un preset partagé l'active avec `tags = ["fps"]`) + 16:9. Dans les scènes avec capture de jeu et webcam en incrustation, webcam, cadre et bandeau quittent les zones d'interface communes aux FPS (`layout::HUD_ZONES`) ; chat et alertes prennent leur emplacement HUD dans toutes les scènes (une source = une taille) :

  | Zone évitée | Fraction de l'écran (x, y, l, h) | | Élément | Emplacement |
  |---|---|---|---|---|
  | minimap | 0, 0, 0,25, 0,40 | | webcam + cadre | 0,815, 0,34, 0,17, 0,216 |
  | killfeed | 0,70, 0, 0,30, 0,30 | | bandeau (plaque) | 0,815, 0,566, 0,17, 0,07 |
  | score | 0,35, 0, 0,30, 0,10 | | chat | 0,012, 0,42, 0,20, 0,40 |
  | viseur | 0,40, 0,38, 0,20, 0,24 | | alertes | 0,33, 0,12, 0,34, 0,17 |
  | vie / munitions | 0, 0,85, 1, 0,15 | | | |

  🔶 Zones approximatives (interfaces par défaut de Valorant, CS2, Apex, Overwatch, Fortnite) : à confirmer jeu par jeu ; une interface déplacée par le joueur n'est pas détectée. Le test `hud_safe_theme_keeps_fps_hud_clear` vérifie l'absence de chevauchement. L'aperçu de l'étape 2 utilise les mêmes emplacements et dessine ces zones en pointillés. Écrans plein cadre et format vertical : placement habituel.
- **Look** : découpes angulaires (`clip-path`), typographie Bahnschrift condensée (livrée avec Windows), radar (anneaux + faisceau tournant + échos), balayage laser toutes les 7 s, compte à rebours `T-` sur plaque biseautée, barre de progression segmentée, cadre webcam biseauté, même découpe que le masque d'OBS.
- **Bandeau** : bande pleine largeur (≥ 8:1) ou plaque de télémétrie sur 2 lignes sous la webcam (scènes de jeu), choisie par `@media (max-aspect-ratio: 8/1)` d'après la taille de la source.
- **Micro-télémétrie** (valeurs réelles uniquement) : durée du live (`UP`, exacte avec `setState({ streamStart })` ou `obsStreamingStarted` ; `UP≈` si le live était déjà lancé, via `obsstudio.getStatus` 🔶 niveau d'accès « lecture du statut ») ou durée de session, débit du chat (messages/min mesurés par la source Chat), dernière alerte. Partage entre sources via `localStorage` de l'origine des fichiers locaux 🔶 à confirmer dans OBS ; sinon « — ».
- **Glitch** : 0,34 s (décalage RVB + tranches), uniquement à l'arrivée sur une scène, au changement de scène (`state`), en fin de compte à rebours et à l'entrée d'une alerte. Jamais en continu, jamais sur le cadre webcam.
- **Coût mesuré** (Chromium, 1920×1080) : pire image 7,2 ms sur les 6 pages ; fond `rgba(0,0,0,0)` sur toutes les pages.

## 6. Script Blender

Blender n'est pas requis : le thème fonctionne sans. Pour régénérer les assets (Blender 3.6 LTS à 4.x) :

```powershell
& "C:\Program Files\Blender Foundation\Blender 4.2\blender.exe" --background --factory-startup --python scripts\blender\studio_assets.py
```

Options après `--` : `--out DIR` (défaut `templates/overlays/studio`), `--renders DIR` (défaut `scripts/blender/out`), `--png`, `--webm`, `--samples N`. Exemple avec passes pré-rendues :

```powershell
& "C:\Program Files\Blender Foundation\Blender 4.2\blender.exe" --background --factory-startup --python scripts\blender\studio_assets.py -- --png --webm
```

Sorties : `studio-assets.js` (glb en base64, remplacé de façon atomique), `scripts/blender/out/studio.glb`, et en option `studio_emblem_16x9.png`, `studio_emblem_9x16.png`, `studio_emblem_loop.webm` (VP9 + alpha, boucle de 4 s à 60 i/s, utilisable en source Média OBS). Le `.glb` est sans Draco (GLTFLoader embarqué sans décodeur). Ensuite `cargo build --release` pour embarquer le nouveau fichier.

🔶 VERIFY(Blender) : la ligne `[LiveSetup] OK : 5 maillages…` doit s'afficher ; contrôler l'export WebM RGBA de la version installée. La chaîne de lecture (import map → GLTFLoader aplati → maillages nommés → biseau 16:9) est validée avec un glb de test.

## 7. Checklist de validation

Test réel du 2026-12-21 : OBS 33.0.3, obs-websocket 5.7.6, obs-browser 2.27.6 (CEF 150), RTX 4060 Ti, preset FPS Compétitif injecté en vertical puis en horizontal. Outils : `livesetup-cli obs …` (lecture seule), `obs-shot` (`GetSourceScreenshot`, PNG avec alpha), `obs-overlay`, `obs-scene`.

| Point | Comment vérifier | État |
|---|---|---|
| Alpha réel (cadre webcam, chat, alertes) | captures OBS en PNG : centre du cadre webcam A = 0, alertes 100 % transparentes au repos, carte d'alerte nette sur damier, bandeau translucide | ✅ OBS (3 thèmes) |
| 16:9 et 9:16 | écrans en 1920×1080 et 1080×1920 ; zones TikTok dégagées en portrait | ✅ |
| Repli sans WebGL | `?nogl` et Chrome sans GPU : même composition, jamais noir | ✅ |
| Éclipse | WebGL2 dans la source navigateur (Just Chatting 16:9 et 9:16) ; 40 rechargements : tas stable, aucun contexte perdu | ✅ OBS + Chromium |
| Caméra dans le cadre | comparaison pixel par pixel, 3 looks × 2 formats, sources 640×480, 1920×1080, 720×1280 et 500×500 : 0 pixel hors du cadre, 0 trou | ✅ OBS 33.0.3 |
| WebGL 3D Studio | anneaux PBR et gemme en vrai 3D dans la source, biseau webcam 3D | ✅ OBS (CEF 150, accélération matérielle) |
| DPR / DPI | OBS rend à l'échelle 1 et à la taille exacte de l'emplacement ; aperçu de l'application à 125 / 150 % : mise en page identique (unités `vh`), texte net, 3D en `setPixelRatio(min(dpr, 2))` | ✅ Chromium 125 / 150 % |
| Une taille par source | chaque overlay a les mêmes dimensions dans toutes les scènes (4 presets × 2 formats × 3 thèmes) ; injection test : chat 384×432 et alertes 653×184 partout | ✅ test + injection |
| Permissions de page | overlays LiveSetup : 1 (lecture du statut) ; widget tiers : 0 | ✅ OBS (`GetInputSettings`) |
| Pilotage depuis OBS | `CallVendorRequest` obs-browser `emit_event` → alerte test, début / fin du live | ✅ OBS (alerte affichée, durée du live exacte) |
| Aperçu = OBS | mêmes fichiers générés, mêmes emplacements (`layout.rs` ↔ `LAYOUT` de `app.js`), couleurs à chaud sans rechargement | ✅ WebView2 |
| 60 i/s | `GetStats` : 60 i/s, rendu moyen 0,29 à 0,36 ms (Starting Soon 3D, verre, HUD), 0 image manquée sur 18 523 | ✅ OBS |
| Anti-occlusion FPS | scène Jeu en 16:9 avec FPS Tryhard : minimap, killfeed, score, viseur, vie/munitions dégagés | ✅ test, aperçu et rendu OBS ; 🔶 en partie (interfaces de jeu personnalisées) |
| Glitch FPS Tryhard | seulement au changement de scène et sur alerte ; jamais au repos ni sur la webcam | ✅ Chromium |
| Télémétrie partagée | bandeau : débit du chat, dernière alerte et durée du live remontés depuis les autres sources | ✅ OBS (`localStorage` partagé entre sources ; UP exact via `setState({ streamStart })`) |
| Charge en jeu | sources de jeu à 30 i/s ; sources masquées arrêtées (`shutdown`) sauf chat / alertes | ✅ réglages injectés |
| Rollback | dossier OBS factice (`LIVESETUP_OBS_CONFIG`) : injection, ré-injection par-dessus, puis restauration du snapshot initial → fichiers LiveSetup retirés, `global.ini` identique octet pour octet, état injecté conservé en snapshot | ✅ CLI |
| Journal OBS | aucune erreur `[obs-browser]` / console après injection ; 4 scènes chargées sans avertissement | ✅ OBS |
