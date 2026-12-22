# Plan de tests — itération 1

Recette courte avant publication : `docs/E2E_CHECKLIST.md`.

## 1. Tests automatisés (`cargo test`)

Exécutés sur des dossiers OBS **factices** en `%TEMP%` — ils ne lisent ni n'écrivent jamais la vraie config.

| Domaine | Ce qui est prouvé |
|---|---|
| `ini` | aller-retour octet pour octet, `set` chirurgical, BOM + CRLF conservés, échappement `\\`/`\n` |
| `paths` | `[Locations]` honoré, sélection lue dans `user.ini` (OBS 31+) |
| `preset` | 4 presets livrés valides, secrets refusés même imbriqués, références orphelines et fautes de frappe = erreurs |
| `obs::profile` / `collection` | clés attendues, i/s non standard, chaque élément de scène → UUID de source existant, audio globaux, repli `default`, dB → linéaire, aucun secret dans le JSON |
| `overlay` | aucun placeholder résiduel, aucune URL distante, pseudo échappé (XSS), couleur invalide refusée, remplacement atomique du dossier |
| `backup` | snapshot → mutations → restauration **identique octet pour octet** ; snapshot falsifié refusé *avant* toute modification ; garde « OBS ouvert » ; reprise après crash entre deux renames ; rotation |
| `inject` | dry-run n'écrit rien ; injection ne modifie aucun fichier OBS existant ; aucun lien d'overlay cassé ; ré-injection idempotente ; rollback → état vierge exact ; profil homonyme étranger jamais écrasé |
| `daemon` | règles (Alt-Tab, casse), anti-rebond, santé (deltas, seuils, remise à zéro), client obs-websocket contre un faux serveur (sous-protocole, auth, événements parasites ignorés, erreurs code 600) |

## 2. Recette sur un OBS vierge (manuel, ~20 min)

### Préparation sans risque
1. Installer OBS 33.x sur une **VM** ou un compte Windows de test, le lancer une fois puis le fermer (création de `%APPDATA%\obs-studio`).
2. Copie de référence : `robocopy %APPDATA%\obs-studio C:\ref\obs-studio /E` puis
   `Get-ChildItem C:\ref\obs-studio -Recurse -File | Get-FileHash > C:\ref\hashes.txt`.

### Scénario principal
| # | Action | Résultat attendu |
|---|---|---|
| 1 | `livesetup-cli detect` | OBS + version, GPU, écrans (Hz, DPI), entrées/sorties audio, modules `core\*` listés |
| 2 | `livesetup-cli plan fps-competitif` | rapport sans `FAIL`, liste des fichiers ; **aucun fichier modifié** (re-hasher : identique) |
| 3 | OBS ouvert, `livesetup-cli inject fps-competitif` (sans `--close-obs`) | refus « OBS est en cours d'exécution », rien d'écrit |
| 4 | `livesetup-cli inject fps-competitif --close-obs` | OBS se ferme **normalement** (pas de boîte « arrêt inattendu » au relancement), snapshot créé, OBS relancé sur « LiveSetup - FPS Compétitif » |
| 5 | Dans OBS : Paramètres → Sortie / Vidéo / Audio | Simple, NVENC (ou repli), 6000 kb/s, p5, 1080p60, Lanczos, périphérique d'écoute = casque mappé |
| 6 | Scènes | 4 scènes dans l'ordre ; positions/tailles conformes (webcam bas-droite, bandeau en haut) |
| 7 | Sources navigateur | « Écran Starting Soon » s'affiche, pas de 404, `Fichier local` coché |
| 8 | Mixeur | Micro (4 filtres : bruit RNNoise, gate, compresseur, limiteur), Audio Bureau −4 dB, Discord −8 dB |
| 9 | Fermer/rouvrir OBS | profil + collection toujours sélectionnés (persistance par OBS), positions conservées après la migration `pos_rel` |
| 10 | Profil « Sans nom » et sa collection | **inchangés** (comparer aux hashes de référence) |
| 11 | `livesetup-cli snapshots` puis `rollback <id> --close-obs` | OBS revient à l'état de référence : re-hasher → identique à `hashes.txt` (hors `logs\`, `.sentinel\`, `crashes\`) |

### Daemon
| # | Action | Résultat attendu |
|---|---|---|
| D1 | Activer obs-websocket, lancer `livesetup-daemon --probe` | version OBS/obs-websocket, GetStats, collection et scène courantes |
| D2 | Lancer `livesetup-daemon --console` | icône violette ; journal « connecté à OBS » |
| D3 | Lancer `cs2.exe` (ou renommer un exe de test) | après ~2,5 s : scène « Jeu », Discord −10 dB |
| D4 | Alt-Tab vers Discord pendant le jeu | **pas** de bascule |
| D5 | Quitter le jeu | ≤ 10 s + anti-rebond : scène « Pause » |
| D6 | Tray → Mode manuel, relancer le jeu | contexte journalisé, aucune action |
| D7 | Passer en live (serveur de test), limiter le débit réseau | icône orange/rouge, infobulle avec % de pertes |
| D8 | Gestionnaire des tâches pendant 10 min de jeu | daemon ≈ 0 % CPU, < 15 Mo |

## 3. Checklist des cas limites

- [ ] OBS minimisé dans la zone de notification au moment de `--close-obs` (fenêtre principale masquée)
- [ ] OBS en live / en enregistrement + `ConfirmOnExit=true` : la confirmation s'affiche, LiveSetup expire sans rien écrire
- [ ] OBS installé hors `Program Files` ; mode portable (`portable_mode.txt`)
- [ ] `[Locations]` pointant vers un autre disque (profils sur D:)
- [ ] Profil utilisateur avec accents / espaces / chemin OneDrive (`%APPDATA%` redirigé)
- [ ] Micro mappé débranché à l'injection → repli par nom puis `default` (WARN)
- [ ] Pilote audio réinstallé (ID d'endpoint changé, même nom)
- [ ] Pas de GPU compatible / pilote NVIDIA absent → repli x264 + WARN 60 i/s
- [ ] Écran principal ultra-large (3440×1440) → WARN ratio ; 4K + mise à l'échelle 150 %
- [ ] Profil « LiveSetup_fps-competitif » créé à la main par l'utilisateur → FAIL, jamais écrasé
- [ ] Une collection existante porte déjà le nom « LiveSetup - … » → FAIL
- [ ] Disque < 100 Mo → FAIL ; dossier `obs-studio` en lecture seule
- [ ] Coupure (kill du CLI) pendant `rollback` → au lancement suivant, `livesetup-cli recover` rétablit l'état d'avant
- [ ] Snapshot modifié à la main → restauration refusée (intégrité)
- [ ] Deux injections successives de presets différents → deux profils distincts, l'Auto-Context suit le dernier
- [ ] Mot de passe obs-websocket changé pendant que le daemon tourne → arrêt des tentatives, reprise via « Recharger »
- [ ] OBS 30.x / 31.x / 32.x : `user.ini` absent (≤ 30) ; dossier `obs-plugins\64bit` (≤ 32)
- [ ] Jeux à anticheat (Valorant/Vanguard) : l'écran est-il bien diffusé en plein écran exclusif ? sinon passer le jeu en « fenêtré plein écran »
- [ ] Champs marqués 🔶 dans `docs/OBS_FORMAT_NOTES.md` : cocher chacun une fois observé dans OBS
