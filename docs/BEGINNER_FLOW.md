# Parcours de LiveSetup (v2.0)

Objectif : un débutant configure un stream **Twitch seul**, **TikTok seul** ou **Twitch + TikTok** une seule fois, puis le lance en un clic tous les jours.

- **Première fois** : quatre étapes (plateforme, comptes, look, vérification), puis « Préparer mon OBS ».
- **Ensuite** : l'accueil. « Lancer mon live » met OBS à jour s'il le faut (`outdated()` dans `app.js`), puis ouvre le lancement. Chaque réglage s'ouvre seul depuis l'accueil (`editStep`), « Enregistrer » y ramène.

Zéro régression, ce qui est conservé :
- la détection du matériel (GPU/NVENC/écrans/audio) ;
- la sauvegarde atomique d'OBS avec retour arrière ;
- le chiffrement local des clés (DPAPI) ;
- les 5 looks en 16:9 et 9:16 ;
- le mode Multistream / Dual-Preview, accessible en Mode Avancé.

## 1. Organisation du code

| Fichier | Rôle |
|---|---|
| `crates/livesetup-core/src/destination.rs` | Machine à états, feux vert/orange/rouge, checklist, table de traduction, validation des clés |
| `crates/livesetup-core/src/obs/collection.rs` | `carry_foreign_canvases` : la scène « Vertical Scene » du dock Aitum survit à une nouvelle injection |
| `crates/livesetup-ui/src/easy.rs` | Commandes `easy_*` : état, clés, test de débit, branchement des clés dans OBS, retour arrière, installation guidée |
| `crates/livesetup-ui/ui/home.js` | Accueil : état, points à réparer, titre et catégorie Twitch, `launch()` |
| `crates/livesetup-ui/ui/easy.js` | Étapes 1 (plateforme), 2 (comptes) et 4 (vérification), préparation d'OBS (`prepare`), actions de réparation (`doAction`) |
| `crates/livesetup-ui/ui/golive.js` | « Lancer mon live » : OBS, clés, vérification, direct |
| `crates/livesetup-ui/ui/help.js` | « Aide » : `guide_check`, pannes courantes, essais dans OBS |
| `crates/livesetup-ui/ui/twitch.js`, `src/twitch.rs` | Compte Twitch : clé, titre, catégorie, followers. Fenêtre de connexion unique |
| `crates/livesetup-ui/ui/app.js` | Étape 3 (look + aperçu), navigation, scènes automatiques |
| `crates/livesetup-ui/ui/multistream.js` | Mode Avancé · Multistream & Dual-Preview (inchangé sur le fond) |
| `templates/overlays/**` | Mode vignette `?thumb`, pause (`setPaused`), repli si contexte WebGL perdu |

## 2. Machine à états

```
             ┌───────────── choix de l'utilisateur (étape 1) ─────────────┐
             ▼                          ▼                                  ▼
       twitch_only               tiktok_only                    Twitch + TikTok
   (16:9, rtmp_common)     (9:16, rtmp_custom)                         │
                                                       feasibility(GPU, VRAM, débit, OBS)
                                                  ┌────────────┼──────────────┐
                                                vert         orange          rouge
                                                  │            │               │
                                                  ▼            ▼               ▼
                                          simulcast_guided  simulcast_guided  fallback_safe
                                                         (+ boutons « Twitch   (effectif : Twitch,
                                                            seul / TikTok      lancement bloqué tant
                                                            seul »)            qu'on n'a pas choisi
                                                                               une seule plateforme)
```

Règles des feux, définies dans `feasibility()` :

| Mesure | Orange | Rouge |
|---|---|---|
| Débit nécessaire / débit d'envoi connu (×1,05) | > 75 % | > 90 % |
| Débit d'envoi inconnu (Twitch + TikTok uniquement) | oui | — |
| Encodeur matériel | non-NVENC (AMF/QSV) | aucun (x264) |
| VRAM libre | < 1 200 Mo | < 500 Mo |
| VRAM totale | < 4 Go | — |
| Version d'OBS (dock vertical) | — | < 31 |
| Une seule plateforme sans encodeur matériel | orange | — |

Pour Twitch + TikTok, le lancement est bloqué tant que le module vertical n'est pas installé. La checklist propose alors « Installer (guidé) », ou de passer à une seule plateforme.

## 3. Table de traduction du pré-vol

Elle est définie dans `destination::TABLE`. Le détail technique reste disponible derrière « Que s'est-il passé ? ».

| Identifiant | Niveau | Phrase affichée | Bouton |
|---|---|---|---|
| obs.version | fail | Ton OBS est trop ancien pour ce style | Mettre OBS à jour |
| obs.version | warn | Version d'OBS récente : tout devrait marcher, vérifie juste tes scènes après le lancement | — |
| obs.version | ok | OBS est à jour | — |
| obs.install | * | OBS n'est pas installé sur ce PC | Installer OBS |
| obs.running | * | OBS est ouvert : il sera fermé proprement puis rouvert, tout seul | — |
| obs.config | * | OBS n'a encore jamais été ouvert sur ce PC | Comment faire ? |
| obs.plugins.custom | * | Une source vient d'un module ajouté à OBS : vérifie-la après le lancement | — |
| obs.plugins | fail | Ton OBS est incomplet (des modules manquent) | Mettre OBS à jour |
| obs.plugins | ok | Tous les modules d'OBS nécessaires sont là | — |
| encoder.cpu | * | Sans encodeur sur la carte graphique, le 60 images/s peut saccader | — |
| encoder | ok | Ta carte graphique encode la vidéo : zéro impact sur tes FPS | — |
| encoder | * | Ta carte graphique n'encode pas la vidéo : le processeur s'en charge | — |
| video.canvas | ok | Image réglée sur ton écran | — |
| video.ratio | * | Ton écran n'a pas un format standard : l'image sera adaptée | — |
| video.output | * | Résolution d'envoi ajustée automatiquement | — |
| video.base | * | Écran non détecté : image en 1920×1080 | — |
| video.fps | * | Ton écran affiche moins d'images que le stream : rien de grave | — |
| video.webcam.saved | * | Ta webcam habituelle n'est pas détectée | Choisir mon matériel |
| video.webcam | ok | Webcam détectée | — |
| video.webcam | * | Webcam pas encore choisie : tu pourras la choisir dans OBS | Choisir mon matériel |
| video.monitor | * | Écran à capturer : OBS prendra l'écran principal | — |
| format.vertical | * | Format vertical : webcam en haut, jeu au centre, chat en bas | — |
| audio.calibration | * | Micro et son pas encore vérifiés | Choisir mon matériel |
| audio.monitoring | * | Casque introuvable : le son par défaut de Windows sera utilisé | Choisir mon matériel |
| audio.* | * | Un périphérique audio a changé : le son par défaut de Windows sera utilisé | Choisir mon matériel |
| overlays | fail | Ton look contient une valeur invalide (couleur ou pseudo) | Corriger mon look |
| overlays | ok | Overlays prêts | — |
| chat | warn | Ajoute ton pseudo Twitch pour afficher ton chat et tes alertes | Corriger mon look |
| chat | ok | Chat et alertes branchés sur ta chaîne | — |
| widgets | * | Ton widget personnel remplace l'overlay correspondant | — |
| names.* | * | Un profil OBS porte déjà ce nom et n'a pas été créé par LiveSetup | Comment faire ? |
| disk | fail | Disque presque plein | Comment faire ? |
| disk | warn | Peu d'espace disque libre | Comment faire ? |
| disk | ok | Espace disque suffisant | — |
| collection.canvas | * | Ta scène verticale du dock est conservée | — |
| collection | * | Impossible de préparer tes scènes | Réessayer |
| websocket | * | Pilotage automatique d'OBS : activé pendant la configuration | — |
| ms.upload | fail | Ta connexion est trop juste pour diffuser sur les deux plateformes | Passer en Twitch seul |
| ms.upload | warn | Débit d'envoi à vérifier | Tester ma connexion |
| ms.upload | ok | Ta connexion suit | — |
| ms.bin.* (mediamtx/ffmpeg) | * | Module de double-diffusion requis | Installer (guidé) |
| ms.port.* (1935/9997/4466) | fail | Un autre programme bloque la double-diffusion | Réessayer |
| ms.port.* | ok | Connexions locales disponibles | — |
| ms.vram | warn | Mémoire de la carte graphique un peu juste pour deux vidéos | Passer en Twitch seul |
| ms.vram | ok | Mémoire de la carte graphique suffisante | — |
| ms.dual | fail | Le format vertical reste à préparer | Installer (guidé) |
| ms.dual | * | Deux vidéos en même temps : surveille la fluidité en jeu | — |
| ms.targets | * | Aucune plateforme connectée | Connecter Twitch |
| ms.multirtmp | fail | Module de diffusion multiple absent ou incompatible | Installer (guidé) |
| ms.* | * | Diffusion : réglage avancé | — |
| dual.cef | * | Dans un 2e OBS, les overlays restent noirs : utilise le format vertical synchronisé | Installer (guidé) |
| dual.vram | fail | Mémoire de la carte graphique insuffisante pour deux vidéos | Passer en Twitch seul |
| dual.vram | warn | Mémoire de la carte graphique un peu juste pour deux vidéos | — |
| dual.vram | ok | Mémoire de la carte graphique suffisante | — |
| dual.encoder | warn | Pas d'encodeur sur la carte graphique pour la 2e vidéo | Passer en Twitch seul |
| dual.* | * | Format vertical : vérification | — |
| *(inconnu)* | fail | Titre générique + « Réessayer » | Réessayer |

Remarques :
- Les phrases positives sont réservées au niveau `ok` (l'`info` en hérite). Un avertissement ou un échec n'affiche jamais « suffisant », « prêt », « branché »…
- Le test `humanize_never_leaks_jargon_in_title` garantit qu'aucun titre ne contient mediamtx, ffmpeg, dpapi, websocket, les ports, cef, pdh, dxgi ou obs-browser.
- Les erreurs des commandes passent par `easy_explain` → `humanize_error`, qui renvoie une phrase courte, un bouton, et le message brut replié.

Correspondance avec les textes de l'ancienne interface :

| Avant | Maintenant |
|---|---|
| 0/8 clés chiffrées (DPAPI) | Twitch : à connecter · TikTok : à connecter (checklist) |
| mediamtx.exe / ffmpeg.exe manquant | Module de double-diffusion requis → Installer (guidé) |
| Aitum Vertical non détecté | Module vertical à installer (guidé, 1 clic), ou « Format vertical synchronisé : prêt » |
| Pastille « Multistream » dans l'en-tête | Supprimée : Mode Avancé (« Mon matériel », replié, ou « Aide ») |

## 4. Correctif des aperçus du look

Causes réelles :
1. **Surcharge GPU et contextes WebGL.** Chaque vignette 3D Studio exécutait un rendu Three.js complet (1920×1080, densité de pixels jusqu'à 2, anticrénelage, 60 i/s). Avec les contextes de l'aperçu principal et un jeu en cours, WebView2 atteint sa limite de contextes WebGL et perd le plus ancien : le canvas devient noir, sans aucun repli.
2. **Mise en page.** L'aperçu principal était placé sous les 3 cartes. En 1080p, il fallait défiler et le 9:16 était rogné en hauteur.

Correctifs :
- **Mode vignette (`?thumb`) :**
  - densité de pixels 0,4, sans anticrénelage, `powerPreference: low-power`, 24 i/s ;
  - pause automatique après 2,6 s (`setPaused`, qui gèle aussi les animations CSS) ;
  - seule la vignette survolée s'anime.
- **`webglcontextlost` :** la boucle s'arrête et le décor CSS (`body.no-webgl`) prend le relais. L'écran n'est plus jamais noir.
- **`pagehide` :** le contexte est libéré explicitement (`forceContextLoss`), ce qui évite l'accumulation quand on change de look plusieurs fois.
- **Nouvelle mise en page :** les looks sont dans une colonne de gauche qui défile seule, l'aperçu à droite remplit la hauteur disponible.
  - Le canvas est dimensionné en unités de conteneur (`cqw` / `cqh`) : 16:9 et 9:16 sont toujours entiers.
  - Mesures réelles : 1200×840 → 16:9 en 752×423, 9:16 en 283×504 ; 1920×1009 → 16:9 en 1168×657, 9:16 en 380×675. Aucun défilement.

## 5. Plan de test sur un OBS 33.0.3 neuf

Préparation :
1. Installe OBS 33.0.3, ouvre-le une fois, puis ferme-le.
2. Ferme toute ancienne fenêtre de LiveSetup avant de lancer la nouvelle version.

### A. Twitch seul
1. « Commencer », puis Twitch et FPS Compétitif.
2. Comptes : « Se connecter avec Twitch ». 🔶 Twitch liste trois autorisations (clé, titre et catégorie, followers) ; la carte affiche ensuite quatre coches.
   - Sans compte : « Continuer sans connecter Twitch », pseudo, puis clé collée. Une clé invalide donne un message clair.
3. Look : l'aperçu 16:9 est entier sans défilement. Une seule vignette s'anime, au survol.
4. Vérification : la barre du micro passe au vert, l'image de la webcam apparaît, la connexion est testée.
5. « Préparer mon OBS » : OBS s'ouvre sur le profil « LiveSetup - FPS Competitif », puis l'accueil s'affiche.
6. Accueil : change le titre et la catégorie. 🔶 Ils sont visibles sur ta page Twitch.
7. Dans OBS, Paramètres → Stream : 🔶 service « Twitch », serveur « Auto », clé remplie.

### B. TikTok seul
1. Plateforme : TikTok. L'aperçu du look est en 9:16, zones TikTok activables.
2. Comptes, par clé : saisis l'URL du serveur et la clé de TikTok LIVE Producer.
   - 🔶 L'accès dépend de ton compte TikTok.
   - 🔶 L'URL et la clé changent à chaque live.
3. Lance. Dans OBS, Paramètres → Stream doit afficher « Personnalisé », avec l'URL et la clé. La sortie doit être en 1080×1920.

### C. Twitch + TikTok
1. Plateforme : Twitch + TikTok.
   - Vérifie la pastille et la note : vert, orange (avec saisie du débit) ou rouge (avec boutons « Twitch seul / TikTok seul »).
2. Sans Aitum Vertical :
   - la checklist affiche « Module vertical à installer (guidé, 1 clic) » et le lancement est bloqué ;
   - « Installer (guidé) » télécharge le module, vérifie sa taille et son SHA-256, ferme OBS proprement, puis lance l'installeur.
   - 🔶 Windows demande l'autorisation (UAC) : accepte, puis Suivant.
   - Le module est ensuite détecté.
3. Saisis les deux clés, puis « Préparer mon OBS ».
   - Les scènes 9:16 sont écrites avec les 16:9, OBS s'ouvre, elles sont vérifiées (`easy_vertical_check`), puis les clés sont branchées.
   - 🔶 La clé TikTok passe dans le dock par `CallVendorRequest` aitum-vertical-canvas `update_stream_server` / `update_stream_key`.
   - Si ça échoue, l'accueil affiche « Copier l'URL du serveur » et « Copier la clé ».
4. Sans clé TikTok (choix par défaut tant qu'aucune clé n'est enregistrée) : l'étape « Plateforme » demande si le compte a 1 000 abonnés (exigé par TikTok). La préparation n'ouvre plus LIVE Studio : c'est « Lancer mon live » qui le fait.
   - Avec une clé : « J'ai une clé de stream », puis « Récupérer ma clé sur TikTok » (`tiktok_key_wait`). Le presse-papiers n'est lu que pendant cette attente ; seules une adresse `rtmp(s)://` et une clé `stream-…` sont reconnues. 🔶 Forme de la clé à confirmer avec un vrai compte ; sinon, « Coller à la main ».
5. Relance « Préparer mon OBS » (Aide) : tes propres scènes verticales et leur canvas doivent être conservés ; celles de LiveSetup sont remplacées.

### Lancer mon live
1. À l'accueil : « Lancer mon live » (`ui/golive.js`). OBS est mis à jour si tes réglages ont changé, puis s'ouvre sur la configuration de LiveSetup et l'écran d'attente s'affiche (`golive_prepare`).
2. Les clés sont envoyées, puis tout est vérifié (`guide_check`) : ce qui manque s'affiche avec un bouton. Rien n'est diffusé.
3. « Passer en direct » lance le live. « EN DIRECT » ne s'affiche que si OBS confirme la diffusion dans les 10 secondes. Le Streamdeck s'ouvre ensuite tout seul.
4. TikTok par LIVE Studio : après Twitch, « Ajouter TikTok ». La fenêtre « Image pour TikTok » (`tiktok_image.rs`) s'ajoute par « Capture de fenêtre ». 🔶 Son ajout dans LIVE Studio reste à confirmer.
   - L'ordre compte : la caméra du module vertical, allumée avant toute autre sortie, empêche le live de démarrer (`pause_camera` dans `tiktok.rs`).

### D. Retour arrière en 1 clic
1. Après A, B ou C, ouvre « Aide », puis « Revenir en arrière ».
2. OBS est fermé proprement s'il est ouvert. Il refuse s'il est en live ou en enregistrement.
3. La sauvegarde « avant injection » est restaurée. L'état courant est lui-même sauvegardé.
4. Rouvre OBS : profil et scènes d'origine, `global.ini` intact.

## 6. 🔶 Points à vérifier en conditions réelles

| Point | Pourquoi |
|---|---|
| Autorisation micro/caméra de WebView2 (`getUserMedia`) | Le dialogue est géré par WebView2 ; selon la version, l'autorisation peut être mémorisée ou redemandée |
| Twitch `rtmp_common` avec `server: "auto"` | Valeur attendue par OBS 30+ pour l'ingest automatique ; à confirmer dans Paramètres → Stream |
| TikTok `rtmp_custom` + éligibilité LIVE Producer | L'URL et la clé sont propres à chaque session et l'accès est soumis à conditions par TikTok |
| Requêtes vendor Aitum `update_stream_server` / `update_stream_key` (index 0) | Présentes dans le code du plugin 1.6.9, jamais testées en réel ici ; repli manuel prévu |
| Conservation de `canvases` + scènes `canvas_uuid` ≠ principal | Format relevé dans ta collection ; à confirmer après une ré-injection, avec le dock ouvert |
| Installeur Aitum via `ShellExecuteExW` (UAC) | Il faut cliquer sur Oui ; l'attente est limitée à 15 min |
| Pause des vignettes / perte de contexte WebGL | Le comportement dépend du pilote GPU et de la version de WebView2 |
| Test de débit Twitch (ffmpeg, `?bandwidthtest=true`) | Nécessite le module ffmpeg ; sinon, test de connexion simple |
