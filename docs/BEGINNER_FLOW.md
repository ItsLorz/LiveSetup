# Parcours « Débutant Zéro-Stress » (v0.6)

Objectif : un débutant configure un stream **Twitch seul**, **TikTok seul** ou **Twitch + TikTok** en moins de 2 minutes, sans jargon et sans écran cassé.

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
| `crates/livesetup-ui/ui/easy.js` | Étapes 1, 3 et 4, écran final, fenêtre de réparation |
| `crates/livesetup-ui/ui/app.js` | Étape 2 (look + aperçu), navigation, Auto-Context |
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
| Pastille « Multistream » dans l'en-tête | Supprimée : Mode Avancé (étape 4, replié) et lien sur l'écran final |

## 4. Correctif des aperçus de l'étape 2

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
1. Installe OBS 33.0.3.
2. Ouvre-le une fois, puis ferme-le.
3. Ferme toute ancienne fenêtre de LiveSetup avant de lancer la nouvelle version.

### A. Twitch seul
1. Étape 1 : choisis Twitch et FPS Compétitif.
2. Étape 2 : vérifie que les 3 vignettes s'affichent, puis se figent après environ 3 s. Le survol en anime une seule. L'aperçu 16:9 est entier sans défilement.
3. Étape 3 : « Tester mon micro & ma webcam ».
   - 🔶 WebView2 demande l'autorisation : accepte.
   - La barre bouge quand tu parles. L'image de la webcam apparaît, sauf si OBS l'utilise : un message le dit.
4. Étape 4 :
   - colle une clé Twitch invalide → message clair ;
   - colle la vraie clé → « Twitch : clé enregistrée » ;
   - « Tester » → test de débit d'environ 10 s (rien n'est diffusé) et message humain.
5. « Préparer et lancer mon OBS » : OBS s'ouvre sur le profil « LiveSetup - FPS Competitif » et ses 4 scènes.
6. Dans OBS, ouvre Paramètres → Stream : 🔶 Service « Twitch », serveur « Auto », clé remplie.

### B. TikTok seul
1. Étape 1 : choisis TikTok. L'aperçu de l'étape 2 est en 9:16, zones TikTok activables.
2. Étape 4 : saisis l'URL du serveur et la clé de TikTok LIVE Producer.
   - 🔶 L'accès dépend de ton compte TikTok.
   - 🔶 L'URL et la clé changent à chaque live.
3. Lance. Dans OBS, Paramètres → Stream doit afficher « Personnalisé », avec l'URL et la clé. La sortie doit être en 1080×1920.

### C. Twitch + TikTok
1. Étape 1 : choisis Twitch + TikTok.
   - Vérifie la pastille et la note : vert, orange (avec saisie du débit) ou rouge (avec boutons « Twitch seul / TikTok seul »).
2. Sans Aitum Vertical :
   - la checklist affiche « Module vertical à installer (guidé, 1 clic) » et le lancement est bloqué ;
   - « Installer (guidé) » télécharge le module, vérifie sa taille et son SHA-256, ferme OBS proprement, puis lance l'installeur.
   - 🔶 Windows demande l'autorisation (UAC) : accepte, puis Suivant.
   - Le module est ensuite détecté.
3. Saisis les deux clés, puis « Préparer et lancer ».
   - Les scènes 9:16 sont écrites avec les 16:9, OBS s'ouvre, elles sont vérifiées (`easy_vertical_check`), puis les clés sont branchées.
   - 🔶 La clé TikTok passe dans le dock par `CallVendorRequest` aitum-vertical-canvas `update_stream_server` / `update_stream_key`.
   - Si ça échoue, l'écran final affiche « Copier l'URL du serveur » et « Copier la clé ».
4. Sans clé TikTok (choix par défaut tant qu'aucune clé n'est enregistrée) : l'étape 1 demande si le compte a 1 000 abonnés (exigé par TikTok). La préparation n'ouvre plus LIVE Studio : c'est « Lancer mon live » qui le fait.
   - Avec une clé : « J'ai une clé de stream », puis « Récupérer ma clé sur TikTok » (`tiktok_key_wait`). Le presse-papiers n'est lu que pendant cette attente ; seules une adresse `rtmp(s)://` et une clé `stream-…` sont reconnues. 🔶 Forme de la clé à confirmer avec un vrai compte ; sinon, « Coller à la main ».
5. Relance la configuration (étape 4) : tes propres scènes verticales et leur canvas doivent être conservés ; celles de LiveSetup sont remplacées.

### Lancer mon live
1. À l'accueil, ou sur l'écran final : « Lancer mon live » (`ui/golive.js`). OBS s'ouvre sur la configuration de LiveSetup et l'écran d'attente s'affiche (`golive_prepare`).
2. Les clés sont envoyées, puis micro et caméra sont vérifiés. Rien n'est diffusé.
3. « Passer en direct » lance le live. « EN DIRECT » ne s'affiche que si OBS confirme la diffusion dans les 10 secondes.
4. TikTok par LIVE Studio : après Twitch, « Ajouter TikTok ». La fenêtre « Image pour TikTok » (`tiktok_image.rs`) s'ajoute par « Capture de fenêtre ». 🔶 Son ajout dans LIVE Studio reste à confirmer.
   - L'ordre compte : la caméra du module vertical, allumée avant toute autre sortie, empêche le live de démarrer (`pause_camera` dans `tiktok.rs`).

### D. Retour arrière en 1 clic
1. Après A, B ou C, clique sur « Revenir à mon ancien OBS », à l'étape 4 ou sur l'écran final.
2. OBS est fermé proprement s'il est ouvert. Il refuse s'il est en live ou en enregistrement.
3. La sauvegarde « avant injection » est restaurée. L'état courant est lui-même sauvegardé dans l'Historique.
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
