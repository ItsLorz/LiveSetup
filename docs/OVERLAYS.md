# Overlays : architecture, contrat commun, looks

> Légende : ✅ vérifié sur la machine de dev (OBS 33.0.3, CEF/Chromium 150) · 🔶 VERIFY : à confirmer lors des tests réels.

## 1. Architecture

```
templates/overlays/
├── _base/                 structure commune à tous les thèmes
│   ├── *.html             9 éléments : starting_soon, brb, ending, just_chatting, webcam_frame, info_bar, chat, alerts, backdrop
│   ├── base.css           mise en page 16:9 + portrait 9:16 (zoom .5625, zones TikTok)
│   ├── overlay-api.js     contrat window.LiveSetupOverlay (chargé avant tout le reste)
│   ├── goal.html goal.js  barre d'objectif (tous les looks)
│   ├── livesetup.js       horloge, compte à rebours, rotation des réseaux
│   ├── twitch.js chat.js alerts.js   seuls scripts autorisés à joindre Internet (IRC Twitch anonyme)
│   └── theme.js           point d'entrée de thème vide (module ES)
├── relax-deluxe/          Relax Deluxe : theme.css, theme.js, alert-fx.js (alertes), pages dédiées
├── holo-topo/             HOLO VIP : theme.css, theme.js, holo-topo.js (relief), holo-form.js (anneau WebGL2), pages dédiées
├── black-white/          Black and White : theme.css, theme.js, ink.js (pinceau), alert-brush.js (alertes), font.css (police), pages dédiées
├── team-ngp/             Team NGP : theme.css, theme.js, ink.js (pinceau), ngp-art.js (logo, dégradé), mascot.js (mascotte), neon.js (cadre webcam, plaque du pseudo), pages dédiées
├── girly/                Girly : theme.css, theme.js, girly-art.js (formes en relief), cat-*.js (un chaton par fichier), font.css (police), pages dédiées ; `chatons/` = détourages HD d'origine, non chargés
crates/livesetup-ui/ui/stinger.js             registre des transitions et lecture dans l'aperçu
crates/livesetup-ui/ui/ribbon.js              « Neon Ribbon » (Relax Deluxe)
crates/livesetup-ui/ui/holo-wave.js           « Holo Wave » (HOLO VIP)
crates/livesetup-ui/ui/ink-slash.js           « Ink Slash » (Black and White), avec ink.js, copie de celui du look
crates/livesetup-ui/ui/brush-slash.js         « NGP Brush Slash » (Team NGP), avec ink.js et ngp-art.js, copies de ceux du look
crates/livesetup-ui/ui/paw-bloom.js           « Paw Stamp & Bloom » (Girly), avec girly-art.js, copie de celui du look
crates/livesetup-ui/ui/transition-worker.js   encode la transition en WebM transparent pour le Stinger d'OBS
scripts/make-wide-font.mjs                    dessine la police large de Black and White (font.css)
scripts/make-bubble-font.mjs                  dessine la police ronde de Girly (font.css) ; true-type.mjs écrit les deux fichiers
```

**Génération** (`crates/livesetup-core/src/overlay.rs`) : `_base` + fichiers du thème (le thème peut remplacer un fichier de base). Les `.html` / `.css` sont templatés (`{{var}}` échappé, `{{{var}}}` brut) ; les `.js` sont copiés tels quels. Sortie : un dossier plat, écrit de façon atomique. Tout est embarqué dans l'exécutable ; `LIVESETUP_ASSETS=<repo>` lit les fichiers du disque pour itérer sans recompiler.

**Chargement dans une page** :

```html
<link rel="stylesheet" href="base.css"><link rel="stylesheet" href="theme.css">
<body data-element="starting_soon"> …
<script src="overlay-api.js"></script>      <!-- contrat -->
<script src="livesetup.js"></script>        <!-- + chat/alertes selon l'élément -->
<script type="module" src="theme.js"></script>
```

**Injection OBS** : une source Navigateur par élément, fichier local (`is_local_file`), à la taille exacte de son emplacement. 60 i/s partout (jamais plus que la cadence du stream) ; une page immobile n'est pas redessinée. Les sources plein cadre redémarrent à l'activation (`restart_when_active`) : l'entrée est rejouée à chaque passage sur la scène. Une source n'a qu'une taille (celle de son premier emplacement) : chaque overlay garde les mêmes dimensions dans toutes les scènes (test `overlay_sources_keep_one_size_across_scenes`), donc rendu à l'échelle 1, texte net. CSS personnalisé = CSS par défaut d'obs-browser (fond `rgba(0,0,0,0)`) : l'alpha reste garanti. Permissions de page (`webpage_control_level`) : 1 « lecture du statut d'OBS » pour les overlays LiveSetup, 0 pour un widget tiers. ✅ OBS 33.0.3 : `GetInputDefaultSettings(browser_source)` renvoie ce CSS par défaut et `webpage_control_level` = 1. 🔶 OBS charge les fichiers locaux via `http://absolute/…` : modules ES et import map fonctionnent dans CEF 150, à confirmer dans le journal OBS (les erreurs console y sont reportées).

## 2. Contrat `window.LiveSetupOverlay` (v2)

Ajouts de la v2 (le tableau ci-dessous reste valable) : `config` (pseudo, couleurs, réseaux, format), `configure(config)`, `setSafeZones(true)` (ou `?safe`), `setState('starting' | 'live' | 'pause' | 'ending' | 'webcam')`, `loop((dt, t) => …)` (boucle partagée, arrêtée quand la source est masquée), `motion.reduced`, et `setPaused` réservé aux aperçus. `<body data-state>` suit la phase.

- **Méthodes acceptées de l'extérieur** : `OVERLAY_METHODS` (`obsws.rs`) ; le test `overlay_methods_match_the_js_contract` la compare à `overlay-api.js`.
- **Arguments simples** : la requête `emit_event` d'obs-browser ne garde que les tableaux d'objets (constaté dans OBS 33.0.3) ; LiveSetup envoie donc aussi les arguments en texte JSON (`argsJson`).
- **`setSafeZones`** ne concerne que les sources plein cadre (`body.scr`).
- **État envoyé** : `scene` par OBS (`obsSceneChanged`), `live` / `streamStart` par le daemon, `mic` par le daemon et le Streamdeck.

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
| `setState({ scene, live, … })` | fusionne l'état, pose `body[data-scene]`, émet `state` (un look peut jouer sa sortie au changement de scène) |
| `setTheme({ accent, accent2, bg, text, pseudo })` | met à jour les variables CSS (`#RRGGBB` uniquement) et le pseudo, émet `theme` (décor recoloré à chaud) |
| `setCountdown(sec)` | relance le compte à rebours (0 à 7200 s) |
| `triggerAlert({ kind, kicker, name, detail, msg, test })` | affiche une alerte dans la file (`kind` : follow, sub, gift, tip (don), raid, bits ; textes tronqués) ; `test: true` (boutons de LiveSetup) : jamais retenue comme dernière alerte |
| `setGoal({ followers })` / `setGoal({ tiktok })` / `setGoal({ title, now, max })` | total de followers Twitch, total TikTok (pages 9:16 seulement), gardés et partagés entre les scènes ; ou valeurs directes de la barre d'objectif |
| `on(ev, fn)` / `off(ev, fn)` | abonnement : `state`, `theme`, `countdown`, `alert`, `goal` |

Branchements, tous locaux et limités aux méthodes ci-dessus :

1. **OBS (obs-browser)** : `obsSceneChanged` → `setState({ scene })` ; `obsStreamingStarted/Stopped` → `live`. ✅ événements documentés d'obs-browser.
2. **obs-websocket v5** 🔶 :
   ```json
   { "op": 6, "d": { "requestType": "CallVendorRequest", "requestId": "1",
     "requestData": { "vendorName": "obs-browser", "requestType": "emit_event",
       "requestData": { "event_name": "livesetup",
         "event_data": { "method": "triggerAlert", "args": [{ "kind": "raid", "name": "Lorzkr", "detail": "42 viewers" }] } } } } }
   ```
   La page reçoit `window` → événement `livesetup` (`detail` objet ou chaîne JSON, les deux sont acceptés).
3. **Aperçu de l'application** : `iframe.contentWindow.postMessage({ livesetup: { method, args } }, '*')`, accepté seulement depuis la fenêtre parente. L'étape 2 s'en sert : couleurs appliquées à chaud par `setTheme` (aucun rechargement ni clignotement), boutons « Tester une alerte » (`triggerAlert`, 4 types à tour de rôle), « Tester la transition » (Relax Deluxe) ou « Changer de scène » (`setState`, puis rechargement comme `restart_when_active`), « Fin du compte à rebours » (`setCountdown(10)`).
4. **Depuis LiveSetup vers OBS** (`ObsClient::overlay_call`, même requête que ci-dessus, méthodes limitées à `OVERLAY_METHODS`) : écran final → « Envoyer une alerte test » / « Relancer le compte à rebours » ; Auto-Context (daemon) → `setState({ live, streamStart })` au début et à la fin du live (`streamStart` = heure actuelle − `outputDuration` de `GetStreamStatus`), un seul appel par changement d'état. Les sources masquées (arrêtées) ne reçoivent rien.

### Bus local (v0.5.0, Dual-Preview)

Dans OBS (`window.obsstudio`), chaque page s'abonne aussi à `ws://127.0.0.1:4466/overlay` (daemon) : c'est le seul chemin qui atteint une 2e instance « OBS Vertical ». Chaque appel porte un `id` : reçu deux fois (bus + obs-websocket), il n'est exécuté qu'une fois. Détails, sécurité et points à vérifier : [MULTISTREAM.md](MULTISTREAM.md).

## 3. Look « Relax Deluxe »

- **Idée** : calme, chaleureux, moderne. Nuit bleutée, poussière qui dérive, grand cadre arrondi à filet lumineux, et une grande courbe pleine qui respire dans un coin (en bas à droite ; en bas à gauche pour la fin).
- **4 ambiances** (`ThemeInfo.palettes`) : Electric Cyan, Sunset Amber, Neon Berry, Mint Pulse. La couleur principale reste libre.
- **Titres sur deux lignes** : « / » dans le texte marque la coupure (`Le live / commence bientôt.`). Les autres looks l'affichent comme une espace. Changer de look remplace seulement les textes jamais personnalisés (`ThemeInfo.texts`).
- **Barre d'objectif** (`goal.js`) : dans la page pour Starting Soon, Pause et Fin ; source « Barre d'objectif » ailleurs (`layout::add_goal`). Présente dans tous les looks. Pages 16:9, followers : dernier total connu écrit dans la page, puis vrai total envoyé par le programme de fond quand Twitch est lié (rejoué par `setGoal` à chaque page qui s'ouvre). Pages 16:9, subs : nombre de départ + subs vus par la page des alertes. Pages 9:16 : followers TikTok saisis dans LiveSetup (`Branding::for_format`), modifiables en direct ; le total Twitch n'y est jamais affiché.
- **Alertes** (`alert-fx.js`) : le texte se construit et se défait par blocs, sur un seul canevas actif pendant l'apparition et la disparition. Effets au choix : Bloom, Color Split, CRT / Scanlines, VHS Slice, Ghost Rift.
- **Webcam** : contour fin, coins arrondis, courbe en bas à droite. La caméra est découpée par le masque commun (voir plus bas).

### Transitions animées

`transition::KINDS` : « Neon Ribbon » (Relax Deluxe), « Holo Wave » (HOLO VIP), « Ink Slash » (Black and White), « NGP Brush Slash » (Team NGP) et « Paw Stamp & Bloom » (Girly). Un seul dessin par transition, `draw(ctx, w, h, t, couleurs)`, sert à l'aperçu et à OBS ; `load()`, facultatif, décode ses images avant la première.

1. **Fabrication** : au clic sur « Préparer et lancer mon OBS », si le fichier n'existe pas encore pour ces couleurs et ce format, l'interface dessine chaque image (84 ou 72) et les encode en WebM VP9 transparent (WebCodecs dans un Worker, deux pistes : couleur et transparence). Quelques secondes, aucun outil externe, aucun réseau.
2. **Cache** : `%LOCALAPPDATA%\LiveSetup\transitions\<clé>.webm`. La clé dépend des couleurs, du format et du dessin ; les 8 derniers sont gardés.
3. **OBS** : l'injection copie `transition.webm` à côté des overlays et déclare dans la collection un `obs_stinger_transition` nommé « LiveSetup - <transition> », choisi comme transition courante. OBS le joue à chaque changement de scène, quelle qu'en soit l'origine (clic, raccourci, Stream Deck, LiveSetup).
4. **Synchronisation** (`tp_type` 0) : l'écran est entièrement couvert autour de la coupure, avec une marge qui absorbe un léger retard de lecture. `preload` garde le fichier en mémoire. Un test compare ces nombres au dessin.

   | Transition | Durée | Coupure (`transition_point`) | Écran couvert |
   |---|---|---|---|
   | Neon Ribbon | 1400 ms | 620 ms | 400 à 830 ms |
   | Ink Slash | 1200 ms | 550 ms | 456 à 672 ms |
   | Holo Wave | 1500 ms | 720 ms | 600 à 870 ms |
   | NGP Brush Slash | 1400 ms | 660 ms | 504 à 840 ms |
   | Paw Stamp & Bloom | 1400 ms | 660 ms | 518 à 840 ms |
5. **Repli** : pas de fichier (outil en ligne de commande, échec d'encodage) → OBS garde son fondu. L'option se coupe dans « Plus d'options ».

## 4. Thème « HOLO VIP »

- **Idée** : éditorial, topographique, holographique. Noir profond, blanc pur, gris techniques ; la couleur n'existe que dans la lumière. Elle part des couleurs 1 et 2, puis file vers le magenta et le pêche. Signature : bloc blanc au coin coupé avec `↗`.
- **Relief** (`holo-topo.js`) : courbes de niveau tracées une seule fois (Canvas 2D). Le reflet iridescent est un dégradé qui glisse derrière ces mêmes lignes utilisées en masque : seul un `transform` est animé.
- **Anneau de chrome liquide** (`holo-form.js`, Starting Soon / Pause / Fin) : un contexte WebGL2, une grille déformée, un MatCap chromatique procédural. Sans bibliothèque ni texture. Résolution adaptative (100 → 75 → 50 %), libéré à la fermeture de la page.
- **Boucle vidéo à la place de l'anneau** : pose `holo-loop.webm` ou `holo-loop.mp4` dans le dossier des overlays du style (`…\LiveSetup\overlays\<preset>\`). Cadrage carré, fond noir (mélange « screen ») ou transparent. Le fichier est conservé à chaque « Préparer », et copié dans chaque sauvegarde : vise moins de 30 Mo. L'aperçu de l'application montre toujours l'anneau.
- **Titres** : `theme.js` coupe le texte de l'utilisateur en 1 à 3 lignes, à la plus grande taille qui tient ; première ligne en contour, le reste plein.
- **Cadre webcam** : filet blanc, barre inférieure biseautée (pseudo, LIVE, micro coupé), filet iridescent. La caméra s'arrête au-dessus de la barre (`Shape.foot`).
- **Chat** : lignes sombres translucides, dernier message en bloc blanc. **Alertes** : le carré `↗` déroule son bandeau, le nom descend, un reflet parcourt la bordure.
- **Transition** (`ui/holo-wave.js`) : deux reliefs, une phase de lumière et les courbes de niveau sont calculés une fois à la taille affichée ; chaque pixel lit ensuite sa couleur dans une table, selon sa distance au front de la vague. Coût constant par image, sans WebGL. Couleurs 1 et 2, puis magenta et pêche.
- **Repli** : sans WebGL2 (`?nogl`), anneau SVG animé. « Réduire les animations » est respecté.

### Caméra : fenêtre et masque

Chaque look décrit la fenêtre de son cadre (marge, barre éventuelle en bas, coins ronds ou coupés) dans `camframe.rs` ; `cam-shape.js` fait le même calcul pour les aperçus (test de parité). Dans OBS, chaque scène avec cadre contient un groupe « Caméra · <scène> » :

1. la caméra remplit le groupe sans déformation (`OBS_BOUNDS_SCALE_OUTER` + `bounds_crop`), avec 4 px de marge de chaque côté ;
2. le filtre « Fenêtre du cadre » (`crop_filter`) retire cette marge ;
3. le filtre « Masque du cadre » (`mask_filter_v2`) découpe la forme exacte, image générée par LiveSetup.

La marge est nécessaire : OBS recadre au pixel entier de la caméra, l'image agrandie peut sinon finir un ou deux pixels avant le bord.

## 5. Thème « Black and White »

- **Anti-occlusion** (`ThemeInfo.hud_safe`, `layout::adapt(preset, format, thème)`) : thème Black and White, Team NGP ou Girly + preset taggé `fps` (`layout::is_fps` ; un preset partagé l'active avec `tags = ["fps"]`) + 16:9. Dans les scènes avec capture de jeu et webcam en incrustation, webcam, cadre et bandeau quittent les zones d'interface communes aux FPS (`layout::HUD_ZONES`) ; chat et alertes prennent leur emplacement HUD dans toutes les scènes (une source = une taille) :

  | Zone évitée | Fraction de l'écran (x, y, l, h) | | Élément | Emplacement |
  |---|---|---|---|---|
  | minimap | 0, 0, 0,25, 0,40 | | webcam + cadre | 0,815, 0,34, 0,17, 0,216 |
  | killfeed | 0,70, 0, 0,30, 0,30 | | bandeau (plaque) | 0,815, 0,566, 0,17, 0,07 |
  | score | 0,35, 0, 0,30, 0,10 | | chat | 0,012, 0,42, 0,20, 0,40 |
  | viseur | 0,40, 0,38, 0,20, 0,24 | | alertes | 0,33, 0,12, 0,34, 0,17 |
  | vie / munitions | 0, 0,85, 1, 0,15 | | | |

  🔶 Zones approximatives (interfaces par défaut de Valorant, CS2, Apex, Overwatch, Fortnite) : à confirmer jeu par jeu ; une interface déplacée par le joueur n'est pas détectée. Le test `hud_safe_theme_keeps_fps_hud_clear` vérifie l'absence de chevauchement. L'aperçu de l'étape 2 utilise les mêmes emplacements sur une image de Counter-Strike 2 (`ui/gameplay.webp`) ; le killfeed, absent de l'image, est en pointillés. Écrans plein cadre et format vertical : placement habituel.
- **Palette** : noir `#050507`, blanc `#FFFFFF`. La couleur principale (blanche par défaut) ne teinte que le tiret du titre, une croix, une barre et des hachures.
- **Encre** (`ink.js`) : le bord arraché, les poils secs et les éclaboussures sont calculés une fois à la taille exacte de la page (Canvas 2D), puis trois calques glissent à des rythmes différents par `transform` : contour net, aucun calcul par image. Le même pinceau peint la transition et les alertes.
- **Police** (`font.css`) : capitales larges dessinées pour LiveSetup par `scripts/make-wide-font.mjs`, intégrées à la feuille de style. Une police choisie dans les réglages la remplace.
- **Titres** : `Le live / Commence / Bientôt` = petite ligne, puis grandes lignes. Sans « / », le texte est équilibré sur une à trois lignes.
- **Just Chatting 16:9** (`layout::INK_TALK_*`) : écran à gauche, caméra en haut à droite, chat encadré dessous, titre en bas. Les cotes du décor sont comparées à `theme.css` par un test.
- **Alertes** (`alert-brush.js`) : la brosse traverse en 0,38 s, le pseudo s'imprime derrière elle et part avec elle. Aucun calcul une fois l'alerte affichée.
- **Bandeau** : bande pleine largeur, ou plaque sur 2 lignes sous la webcam dans les scènes FPS (`@media (max-aspect-ratio: 10/1)`). La barre d'objectif se place dessous, hors du killfeed.
- « Réduire les animations » est respecté.

### Thème « Team NGP »

- **Idée** : esport officiel, 100 % français. Fond `#0A0B12`, dégradé `#3B82F6` → `#9146FF` → `#FF4FD8`. Les couleurs 1 et 2 viennent de LiveSetup ; celle du milieu est calculée (`NgpArt.mid`).
- **Pinceaux et mots géants** (DÉPART, PAUSE, DISCUSSION, MERCI) : dessinés une fois en Canvas 2D, posés en masque sur un dégradé qui glisse. Seuls `transform` et `opacity` sont animés.
- **Logo et mascotte** : images WebP écrites dans `ngp-art.js` et `mascot.js` (aucun fichier à charger). Contour lumineux de la mascotte calculé une fois, en deux calques qui battent. Le logo et la mascotte appartiennent à la team NGP.
- **Mise en page** : cotes `INK_*` partagées avec Black and White. Lancement et Fin : le chat est présent mais masqué (`layout::page_hides_chat`), la mascotte occupe sa place.
- **Titre** : « / » sépare les lignes ; la dernière porte le dégradé. Texte de fin : la partie après « / » s'affiche dans le bloc « Prochain live ».
- **Alertes** : textes reformulés en français dans `theme.js`, pseudo réduit s'il est long, mascotte sur les raids. Les 5 dernières (pseudo et type) sont gardées dans le stockage local de la page pour la liste « Derniers événements », jamais les alertes de test.
- **Cadre webcam et plaque du pseudo** (`neon.js`) : cotes relevées sur les modèles de la team, dessin unique en Canvas 2D, puis `opacity` et `transform` seulement (halos, flammes, lumière qui parcourt les filets). Mêmes équerres autour de l'écran partagé et du chat. Couleur vive : `NgpArt.hot`, rouge du logo avec la palette NGP, couleur 2 sinon. L'image de la webcam s'arrête sous le bord noir, 4 coins coupés (`camframe.rs`). Plaque sous la webcam, bande étroite ailleurs ; les textes rétrécissent au lieu d'être coupés.
- **Transition** : lames de néon, trois vagues de peinture, impact du logo, puis écran tranché en deux.

### Thème « Girly »

- **Idée** : girly et chatons, 100 % français. Rose `#F06292`, lavande `#C084FC`, prune `#231922` pour les fonds de widgets. Tous les pastels sont calculés depuis les couleurs 1 et 2 (`GirlyArt.tints`).
- **Chatons** : onze images WebP écrites dans `cat-*.js` (aucun fichier à charger), une par page ou par alerte ; chaque page ne charge que les siennes. Les éléments qui volent autour (cœurs, étoiles, diamants) sont des images séparées. Le carton est en couches : le chaton passe entre le fond et la face avant. Originaux détourés en double définition dans `girly/chatons/`.
- **Relief** (`girly-art.js`) : pattes, oreilles, cœurs et étoiles dessinés une fois en Canvas 2D. Seuls `transform` et `opacity` sont animés.
- **Pause** : le titre choisit le chaton. « Je reviens », « Retour » ou « BRB » : carton ; sinon, chaton endormi. La case « Pause : chaton dans son carton » écrit ce titre.
- **Mise en page** : cotes `INK_*` partagées avec Black and White et Team NGP. Lancement et Fin : chat présent mais masqué, le chaton occupe sa place. Alertes plus grandes (`ALERTS_GIRLY`), entre le score et le viseur.
- **Cadre webcam** : oreilles au-dessus du liseré ; l'image s'arrête sous celui-ci (`Shape.head`, coins ronds). `GirlyArt.CAM` porte les mêmes nombres que `camframe.rs`, contrôlés par un test. Chaton « En direct » facultatif : `branding.cam_mascot`.
- **Rien de coupé** : chatons, rebonds et effets tiennent dans la page, et les bords des alertes s'estompent (`.al`, masque). Un effet ajouté doit rester dans cette zone.
- **Alertes** : textes reformulés en français dans `theme.js`. Les dernières sont gardées dans le stockage local de la page pour « Derniers événements », jamais les alertes de test.
- **Transition** : tampon de patte à ressort, fleur pastel qui couvre l'écran, fermeture sur la patte.

## 6. Checklist de validation

Test réel du 2026-12-21 : OBS 33.0.3, obs-websocket 5.7.6, obs-browser 2.27.6 (CEF 150), RTX 4060 Ti, preset FPS Compétitif injecté en vertical puis en horizontal. Outils : `livesetup-cli obs …` (lecture seule), `obs-shot` (`GetSourceScreenshot`, PNG avec alpha), `obs-overlay`, `obs-scene`.

| Point | Comment vérifier | État |
|---|---|---|
| Alpha réel (cadre webcam, chat, alertes) | captures OBS en PNG : centre du cadre webcam A = 0, alertes 100 % transparentes au repos, carte d'alerte nette sur damier, bandeau translucide | ✅ OBS (3 thèmes) |
| 16:9 et 9:16 | écrans en 1920×1080 et 1080×1920 ; zones TikTok dégagées en portrait | ✅ |
| Repli sans WebGL | `?nogl` et Chrome sans GPU : même composition, jamais noir | ✅ |
| HOLO VIP | 40 rechargements : aucun contexte perdu, tas stable ; écrans à la cadence de l'écran (144 i/s) ; caméra : 7 tailles de cadre, 0 pixel dehors, 0 trou | ✅ Chromium · 🔶 à revoir dans OBS |
| Caméra dans le cadre | comparaison pixel par pixel, 3 looks × 2 formats, sources 640×480, 1920×1080, 720×1280 et 500×500 : 0 pixel hors du cadre, 0 trou | ✅ OBS 33.0.3 (avant HOLO VIP) |
| Relax Deluxe : transition | deux changements de scène enregistrés par OBS puis relus image par image, 16:9 et 9:16 : la scène change volet fermé, aucun éclair, 60 i/s | ✅ OBS 33.0.3 |
| Black and White | preset FPS en 16:9 et Let's Play en 9:16, injectés dans un OBS portable : « Ink Slash » transition courante, scène changée écran couvert (enregistrement relu image par image), 60 i/s, 0 image manquée, caméra exactement dans son cadre ; pages à la cadence de l'écran (144 i/s) | ✅ OBS 33.0.3 · 🔶 jeu réel et caméra réelle |
| Relax Deluxe : overlays | alertes 100 % transparentes au repos ; caméra : 0 pixel hors du cadre, 0 trou (16:9 et 9:16) ; total de followers partagé entre les scènes | ✅ OBS 33.0.3 |
| DPR / DPI | OBS rend à l'échelle 1 et à la taille exacte de l'emplacement ; aperçu de l'application à 125 / 150 % : mise en page identique (unités `vh`), texte net | ✅ Chromium 125 / 150 % |
| Une taille par source | chaque overlay a les mêmes dimensions dans toutes les scènes (4 presets × 2 formats × 3 thèmes) ; injection test : chat 384×432 et alertes 653×184 partout | ✅ test + injection |
| Permissions de page | overlays LiveSetup : 1 (lecture du statut) ; widget tiers : 0 | ✅ OBS (`GetInputSettings`) |
| Pilotage depuis OBS | `CallVendorRequest` obs-browser `emit_event` → alerte test, début / fin du live | ✅ OBS (alerte affichée, durée du live exacte) |
| Aperçu = OBS | mêmes fichiers générés, mêmes emplacements (`layout.rs` ↔ `LAYOUT` de `app.js`), couleurs à chaud sans rechargement | ✅ WebView2 |
| 60 i/s | `GetStats` : 60 i/s, rendu moyen 0,29 à 0,36 ms (Starting Soon 3D, verre, HUD), 0 image manquée sur 18 523 | ✅ OBS |
| Anti-occlusion FPS | scène Jeu en 16:9 avec Black and White : minimap, killfeed, score, viseur, vie/munitions dégagés | ✅ test, aperçu et rendu OBS ; 🔶 en partie (interfaces de jeu personnalisées) |
| Charge en jeu | sources masquées arrêtées (`shutdown`) sauf chat / alertes | ✅ réglages injectés |
| Rollback | dossier OBS factice (`LIVESETUP_OBS_CONFIG`) : injection, ré-injection par-dessus, puis restauration du snapshot initial → fichiers LiveSetup retirés, `global.ini` identique octet pour octet, état injecté conservé en snapshot | ✅ CLI |
| Journal OBS | aucune erreur `[obs-browser]` / console après injection ; 4 scènes chargées sans avertissement | ✅ OBS |
