# LiveSetup v1.0 — partie 2 : Mode Live + Auto-Bitrate

## 1. Plan d'intégration

| Brique | Fichier | Rôle |
|---|---|---|
| Santé du stream | `livesetup-core/src/health.rs` (déplacé depuis le daemon) | Deltas d'images perdues réseau / encodage / rendu → niveau + **cause** + phrase débutant (`Report::human`) |
| Raccourcis | `livesetup-core/src/hotkeys.rs` | Format texte (`F9`, `Ctrl+Shift+M`), analyse → `RegisterHotKey`, garde-fous (pas de lettre seule, pas de doublon) |
| Pause / Reprendre | `livesetup-core/src/live.rs` | Scène Pause du style (`auto_context.json` → `pause_scene`), retour à la scène d'avant (mémoire partagée daemon ⇄ interface : `state\pause_return.txt`) |
| Auto-Bitrate | `livesetup-core/src/autobitrate.rs` | Paliers 6000 / 4500 / 3500 / 2500 kb/s sur 75 % de l'envoi mesuré, jamais au-dessus du style ; lecture de la sortie curl |
| Requêtes OBS | `livesetup-core/src/obsws.rs` | `GetSceneList`, `GetSpecialInputs`, `GetInputMute`, `ToggleInputMute`, `StartStream`, `StopStream` |
| Config | `config.rs` (`bitrate_kbps`, `hotkeys`), `inject.rs` (débit effectif + `pause_scene`), `share.rs` (`hotkeys` optionnel) | — |
| Daemon | `livesetup-daemon/src/main.rs`, `engine.rs` | `WM_HOTKEY` → action ; (ré)enregistrement des touches ; état `state\hotkeys.json` ; entrée de menu « Mode Live… » ; confirmation 4 s dans l'infobulle |
| Commandes UI | `livesetup-ui/src/live.rs` | `live_state`, `live_scene`, `live_toggle_mute`, `live_pause`, `live_stream`, `live_set_hotkeys`, `easy_upload_test`, `easy_upload_known` |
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
- `MOD_NOREPEAT` : garder la touche enfoncée ne déclenche qu'une fois ;
- la Pause n'agit que sur la collection LiveSetup (même garde-fou que les scènes automatiques).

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
4. « Pause » puis « Reprendre » : retour sur la scène d'avant.

**C. Raccourcis**
1. Activer « Scènes auto » (le daemon doit tourner) ; dans le Mode Live, les deux badges doivent afficher « Actif ».
2. Dans un jeu ou une autre fenêtre : F9 → scène Pause ; F9 → retour ; F10 → micro coupé / rétabli.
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
| F9 / F10 dans les jeux | Une fois réservées par LiveSetup, ces touches n'arrivent plus au jeu. Certains jeux anti-triche ou en plein écran exclusif peuvent aussi bloquer les raccourcis globaux. |
| `StartStream` sans clé | OBS affiche sa propre erreur si aucune clé n'est configurée : LiveSetup montre « OBS a refusé ». |
