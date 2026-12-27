# LiveSetup v1.0 — partie 2 : Mode Live + Auto-Bitrate

## 1. Plan d'intégration

| Brique | Fichier | Rôle |
|---|---|---|
| Santé du stream | `livesetup-core/src/health.rs` (déplacé depuis le daemon) | Deltas d'images perdues réseau / encodage / rendu → niveau + **cause** + phrase débutant (`Report::human`) |
| Raccourcis | `livesetup-core/src/hotkeys.rs`, `keywatch.rs` | Format texte des touches ; écoute globale (depuis la v1.1, voir « Raccourcis » plus bas) |
| Couper la caméra (remplace « Pause / Reprendre » depuis la v1.6) | `livesetup-core/src/camera.rs` | Masque la caméra et son cadre dans toutes les scènes, 16:9 et 9:16, puis relit OBS pour vérifier ; ce qui a été masqué est noté dans `state\camera-coupee.json`. Style « Live IRL » : la caméra est le flux du téléphone, son audio se coupe avec elle |
| Auto-Bitrate | `livesetup-core/src/autobitrate.rs` | Paliers 6000 / 4500 / 3500 / 2500 kb/s sur 75 % de l'envoi mesuré, jamais au-dessus du style ; lecture de la sortie curl |
| Requêtes OBS | `livesetup-core/src/obsws.rs` | `GetSceneList`, `GetSpecialInputs`, `GetInputMute`, `ToggleInputMute`, `StartStream`, `StopStream` |
| Config | `config.rs` (`bitrate_kbps`, `hotkeys`), `inject.rs` (débit effectif + `pause_scene`), `share.rs` (`hotkeys` optionnel) | — |
| Daemon | `livesetup-daemon/src/main.rs`, `engine.rs` | Touche → action ; écoute armée quand OBS est ouvert ; état `state\hotkeys.json` ; entrée de menu « Mode Live… » ; confirmation 4 s dans l'infobulle |
| Commandes UI | `livesetup-ui/src/live.rs` | `live_state`, `live_scene`, `live_toggle_mute`, `live_camera`, `live_stream`, `live_set_hotkeys`, `live_capture_key`, `live_capture_cancel`, `live_key_help`, `easy_upload_test`, `easy_upload_known` |
| Interface | `ui/live.js`, `index.html` (bouton d'en-tête, `#net-test`, `#done-live`), `style.css` | Panneau Mode Live, capture de touche, carte « Ta connexion » |

## 2. Comportements

**Mode Live** :
- relevé chaque seconde tant que le panneau est ouvert, sur une seule connexion obs-websocket gardée ouverte ;
- OBS fermé : aucune tentative réseau, message « OBS n'est pas ouvert » ;
- arrêter le live demande une confirmation ; démarrer, non (c'est un clic volontaire sur le gros bouton rouge) ;
- micro = source globale « Micro/Aux » d'OBS (`mic1`), celle que LiveSetup crée.

**Raccourcis** :
- gérés par le daemon, donc actifs même fenêtre fermée et en plein jeu ;
- changer un raccourci l'enregistre dans `config.toml` puis **redémarre le daemon** s'il tourne (il lit les touches au démarrage) ;
- garder la touche enfoncée ne déclenche qu'une fois ;
- scènes et caméra n'agissent que sur la collection LiveSetup (même garde-fou que les scènes automatiques) ;
- une scène choisie au clavier passe par `SetCurrentProgramScene` : OBS joue la transition active, celle du look.

**Écoute des touches (v1.1, `core/keywatch.rs`)** :

| Touche | Mécanisme |
|---|---|
| Clavier, pavé numérique, F13-F24, multimédia, touches étendues | crochet `WH_KEYBOARD_LL`, dans un thread à part |
| Mouse4 / Mouse5 | crochet `WH_MOUSE_LL`, posé seulement si un de ces boutons est choisi |
| Touches G Corsair (rapport HID 0x03, collections constructeur) | Raw Input `WM_INPUT`, `RIDEV_INPUTSINK` |
| Touche macro d'une autre marque, Consumer Control | Raw Input ; emplacement appris à la capture |
| Fenêtre lancée en administrateur, que le crochet ne voit pas | `RegisterHotKey` en secours, en mode « réservée » |

- Aucun polling : le thread dort entre deux touches. OBS fermé, aucun crochet n'est posé.
- « Réserver ces touches à LiveSetup » : la touche est avalée (appui, répétition et relâchement). Sinon elle continue vers le jeu. Une touche lue par Raw Input n'est jamais avalée : elle ne produit rien d'autre.
- Combinaison exacte : Alt+F4 ne déclenche pas F4. Exception : touches macro, F13-F24 et souris marchent aussi avec Maj ou Ctrl tenus.
- La capture tourne dans un second `LiveSetup.exe --capture-touche`, sans fenêtre, le temps d'un appui. Au premier plan, un processus qui reçoit du Raw Input ne voit plus aucune touche ordinaire par `WH_KEYBOARD_LL`. Il s'arrête si l'interface se ferme.
- Pendant une capture, ce processus tient le mutex `Local\LiveSetup.Capture` : le daemon laisse passer les touches.
- Le clavier est lu passivement, aucune commande ne lui est envoyée.

**Test de connexion** :
- sonde de 1 Mo, puis envoi dimensionné pour ~4 s (2 à 12 Mo) de données aléatoires vers `speed.cloudflare.com/__up`, par le `curl.exe` de Windows ;
- débit = octets / temps de transfert pur (hors DNS / TLS) ;
- le résultat écrit `bitrate_kbps` (palier supporté, vide si ≥ 6 Mb/s) et le débit d'envoi connu ; appliqué au prochain « Préparer et lancer mon OBS » ;
- la saisie manuelle et le test de clé Twitch appliquent la même règle.

## 3. Tests

- `cargo test --workspace` : **112 tests** (cœur 87, multistream 20, daemon 4, interface 1). Nouveaux : `hotkeys` (3), `autobitrate` (3), `live` (2), `health::cause…`, ajouts `share` (raccourcis).
- Copie isolée + **faux OBS** (serveur obs-websocket v5 local, `obs64.exe` = node) :
  - scènes, micro, Pause → Reprendre (retour sur « Discussion »), démarrer le live, voyant vert puis « Connexion internet instable », arrêt avec confirmation ;
  - raccourci « M » seul refusé avec message clair ;
  - test de connexion réel : 84,8 Mb/s mesurés, « Ça passe : qualité maximale ».
- **Pas testé ici** : l'enregistrement réel de F9 / F10 par le nouveau daemon (ton daemon v6 tournait et un seul daemon peut tourner à la fois).

## 4. Plan de test sur OBS 33.0.3

Avant : ferme LiveSetup v6 (fenêtre + icône près de l'horloge → Quitter), puis ouvre `target\v7\release\LiveSetup.exe`.

**A. Débit**
1. Étape 4 → « Tester ma connexion (5 s) ».
2. Note le résultat, puis « Préparer et lancer mon OBS ».
3. Dans OBS → Paramètres → Sortie : le débit vidéo doit être celui annoncé (6000 si « qualité maximale »).

**B. Mode Live**
1. Bouton « Mode Live » en haut.
2. Clique sur chaque scène : OBS doit suivre.
3. « Micro » : l'icône du micro dans le mélangeur d'OBS doit passer au rouge, puis revenir.
4. « Caméra » : l'image et son cadre disparaissent dans toutes les scènes, puis reviennent.

**C. Raccourcis**
1. Activer « Scènes auto » (le daemon doit tourner) ; dans le Mode Live, les badges affichent « Prêt », puis « Actif » dès qu'OBS est ouvert.
2. Dans un jeu ou une autre fenêtre : F1 à F5 → les cinq scènes ; F9 → caméra et cadre retirés ; F9 → remis ; F10 → micro coupé / rétabli.
3. Survole l'icône près de l'horloge : « Micro coupé » apparaît 4 s.
4. « Changer » → Ctrl+Shift+P : le badge redevient « Actif » après ~1 s.

**D. Santé (live de test)**
1. Démarre un live (Twitch, sans annoncer) depuis le Mode Live.
2. Vérifie le voyant vert, la durée et le débit (~6 Mb/s).
3. Lance un gros téléchargement : le voyant doit passer à « Connexion internet instable ».
4. « Arrêter le live » → confirmer.

## 5. Points 🔶 à vérifier

| Point | Pourquoi |
|---|---|
| `speed.cloudflare.com/__up` | Point de mesure public de Cloudflare, utilisé par leur site, mais pas documenté comme une API. Il a répondu HTTP 200 pendant le test. En cas d'échec, la saisie manuelle reste proposée. |
| Compteurs de santé | `GetStreamStatus.outputSkippedFrames` / `GetStats.renderSkippedFrames` : sémantique exacte sur OBS 33 (déjà marqué VERIFY dans `health.rs`). |
| `GetSpecialInputs.mic1` | Doit renvoyer « Micro » (source globale créée par LiveSetup). Si ton micro est ailleurs, le bouton Micro coupe `mic1` uniquement. |
| Raccourcis dans les jeux | Le crochet clavier marche dans les jeux en plein écran, mais un anti-triche peut refuser les crochets. Jeu en administrateur : seul le secours `RegisterHotKey` répond (pas les touches macro ni la souris). |
| Touches G | Le rapport HID 0x03 vient de ckb-next et du pilote Linux `hid-corsair`. Confirmé sur un K95 RGB Platinum, iCUE fermé : G1 à G6 captées directement (23/12/2026). Autres modèles Corsair à vérifier ; repli : F13 à F18 dans iCUE. |
| `StartStream` sans clé | OBS affiche sa propre erreur si aucune clé n'est configurée : LiveSetup montre « OBS a refusé ». |
