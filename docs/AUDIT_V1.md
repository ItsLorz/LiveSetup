# Audit LiveSetup v1.0 — 22 décembre 2026

Lecture complète du code (core, daemon, multistream, interface, overlays, presets, scripts).
P0 = perte de configuration, sécurité, action dangereuse. P1 = bug fonctionnel, cas limite, performance. P2 = finition.
L'état de chaque correction est en fin de document.

## P0 — Bloquants

| # | Fichier | Cause racine | Correctif |
|---|---|---|---|
| P0-1 | `core/src/inject.rs`, `core/src/util.rs` (`write_dir_atomic`) | Le dossier du profil LiveSetup est remplacé par `basic.ini` + marqueur seulement. Chaque nouvelle injection efface `service.json` (clé de stream) et les réglages d'encodeur. | Reprendre les fichiers non gérés du profil existant, octet pour octet, dans le dossier préparé. |
| P0-2 | `core/src/backup.rs` (`recover`) | La reprise n'est pas idempotente : si elle échoue à mi-chemin (fichier verrouillé), la suivante croit que la cible n'existait pas et **supprime** les profils ou les scènes déjà remis en place. | Noter dans le journal si la cible existait (`had_target`). Ne jamais supprimer une cible qui existait. |
| P0-3 | `ui/easy.js`, `ui/src/easy.rs` (`easy_apply_keys`) | La clé est envoyée dès qu'OBS répond, même si le profil actif n'est pas celui de LiveSetup : le service de diffusion d'un **profil personnel** peut être écrasé. | Vérifier côté Rust que le profil actif est celui de LiveSetup, sinon refuser. |
| P0-4 | `core/src/process.rs` et ses appelants | `WM_CLOSE` est envoyé sans vérifier qu'OBS diffuse ou enregistre. Si la confirmation de sortie d'OBS est désactivée, un live est coupé. | Interroger OBS avant toute fermeture. Refuser si un live ou un enregistrement est en cours, ou si l'état est inconnu et la confirmation désactivée. |
| P0-5 | `ui/live.js` (`wire`) | Un écouteur est ajouté au tiroir à chaque ouverture du Mode Live. Dès la 2ᵉ ouverture, un clic sur « Micro » bascule deux fois : le micro semble coupé et ne l'est pas. | Brancher les écouteurs une seule fois. |
| P0-6 | `core/src/backup.rs` (snapshots) | `service.json` (clé de stream) est copié **en clair** dans 20 sauvegardes au plus. | Chiffrer ce fichier (DPAPI) dans les sauvegardes, restauration à l'identique, anciennes sauvegardes toujours lisibles. |

## P1 — Bugs fonctionnels, cas limites, performance

### OBS et intégrité
| # | Fichier | Cause racine | Correctif |
|---|---|---|---|
| P1-1 | `backup.rs`, `inject.rs` | La reprise d'une restauration interrompue s'exécute avant de vérifier qu'OBS est fermé. | Contrôler OBS d'abord quand un journal existe. |
| P1-2 | `inject.rs` (mode compagnon 9:16) | En cas d'échec avec OBS ouvert, **toute** la configuration est restaurée sous OBS. | Ne restaurer que les fichiers du 9:16. |
| P1-3 | `inject.rs` | Si le retour arrière échoue aussi, l'erreur d'origine est perdue ; OBS fermé par LiveSetup n'est pas rouvert. | Message complet et réouverture d'OBS. |
| P1-4 | `util.rs` | Aucun nouvel essai sur un verrou passager de Windows (antivirus, indexation). | Nouveaux essais courts sur les erreurs 5, 32 et 33. |
| P1-5 | `util.rs` | Échec du nettoyage de l'ancien dossier après un échange réussi = fausse erreur et retour arrière inutile. Résidus `.ls-*` visibles dans OBS comme profils en double. | Nettoyage sans erreur, réparation et ménage au démarrage d'une opération. |
| P1-6 | `backup.rs` | Un journal illisible bloque toute opération pour toujours ; dossiers partiels laissés après un échec. | Mise de côté du journal, nettoyage des partiels. |
| P1-7 | `inject.rs` | Les scènes du dock vertical sont lues avant la fermeture d'OBS : les derniers changements sont perdus. | Relire la collection après la fermeture. |
| P1-8 | `ui/src/main.rs` (`verify_obs`), `easy.rs` | OBS accepte la connexion avant d'avoir fini de charger et refuse les premières requêtes. D'où « OBS affiche « » » et « OBS a refusé le réglage Twitch ». | Attendre qu'OBS soit prêt, puis réessayer. |

### Daemon, raccourcis, audio
| # | Fichier | Cause racine | Correctif |
|---|---|---|---|
| P1-9 | `daemon/engine.rs` | Une règle est marquée « appliquée » même si OBS n'est pas connecté : jeu lancé avant OBS = scène jamais changée. | Ne la retenir que si elle a été exécutée. |
| P1-10 | `daemon/engine.rs` | Mot de passe refusé = plus aucun essai ; dossier OBS cherché au démarrage seulement. | Essais lents, reprise au redémarrage d'OBS, nouvelle détection. |
| P1-11 | `daemon/engine.rs`, `bus.rs` | Un overlay ouvert entre deux relevés affiche un état micro neutre pendant 20 s ; erreurs de protocole ignorées. | Le bus renvoie le dernier état à chaque nouvel overlay. |
| P1-12 | `bus.rs` | Connexions mortes gardées : au bout de 64, les nouveaux overlays sont refusés. | Purge à chaque nouvelle connexion. |
| P1-13 | `daemon/main.rs` | Le journal grossit sans limite (rotation au démarrage seulement, message répété toutes les 20 s). | Rotation à l'écriture, messages répétés ignorés. |
| P1-14 | `ui/app.js` (étape 3) | Un micro débranché est effacé de la configuration sans rien dire ; un appareil branché après l'ouverture n'est jamais vu. | Appareil gardé et marqué « débranché », nouvelle détection à l'arrivée et au branchement. |

### Multistream, débit, coupures
| # | Fichier | Cause racine | Correctif |
|---|---|---|---|
| P1-15 | `ui/src/easy.rs`, `multistream.rs`, `relay.rs` | Le test de clé Twitch envoie 6 Mb/s, donc mesure 6 Mb/s au mieux. Ce plafond est enregistré comme débit réel et **baisse la qualité à 3,5 Mb/s** même en fibre. | Ne pas enregistrer une mesure plafonnée par le test. |
| P1-16 | `ui/src/easy.rs` | Toute erreur du test devient « Twitch a refusé cette clé », même sans Internet. | Distinguer réseau, clé et outil manquant. |
| P1-17 | `relay.rs` | Une coupure Internet d'une minute épuise les 6 essais : plateforme abandonnée et clé accusée à tort. | Une panne réseau ne compte pas comme un refus ; compteur remis à zéro au live suivant. |
| P1-18 | `relay.rs` | Pas de délai d'attente en sortie : envoi figé après une coupure. SRT envoyé dans le mauvais conteneur. | Délai de 10 s ; MPEG-TS pour SRT. |
| P1-19 | `relay.rs`, `ui/src/multistream.rs` | Un relais qui ne démarre pas renvoie vers un terminal. | Publier la vraie raison et l'afficher. |
| P1-20 | `ui/src/live.rs` | Connexion lente = délai dépassé = « le serveur ne répond pas ». | Utiliser la mesure partielle. |
| P1-21 | `_base/twitch.js` | Après une coupure, la connexion au chat peut rester morte sans être fermée ; reconnexion en boucle chaque seconde si le serveur raccroche. | Surveillance par ping, délai remis à zéro après 30 s stables. |
| P1-22 | `scripts/package.ps1` | `livesetup-relay.exe` absent de l'archive distribuée : relais inutilisable. | L'ajouter. |

### Interface, sécurité, performance
| # | Fichier | Cause racine | Correctif |
|---|---|---|---|
| P1-23 | `core/config.rs`, `ui/app.js` | `config.toml` illisible = fenêtre vide, sans réparation. | Copie du fichier abîmé, reprise des réglages lisibles, message. |
| P1-24 | `core/secrets.rs` | Validation des liens trop souple (`utilisateur@hôte`, `\`, adresses locales). | Validation stricte de l'hôte. |
| P1-25 | `ui/app.js` | En quittant l'étape 2, les aperçus 3D restent chargés (contextes WebGL, mémoire). | Les décharger. |
| P1-26 | `ui/app.js`, `layout.rs` | L'aperçu utilise toujours les positions du style FPS : faux pour les autres styles. | Positions fournies par le même code que l'injection. |
| P1-27 | `multistream/target.rs` | Trouvé pendant les corrections : choisir « Sur un VPS » sans adresse rendait `multistream.toml` invalide. | Adresse vide acceptée, signalée au pré-vol. |

## P2 — Finition

| # | Fichier | Point |
|---|---|---|
| P2-1 | `overlay.rs` | Une URL collée dans « Tes réseaux » donne `twitch.tv/https://…`. |
| P2-2 | `destination.rs` | Messages d'erreur : « key » et « clé » trop larges, promesse « configuration intacte » pas toujours vraie. |
| P2-3 | `detect/gpu.rs` | Tampon mal aligné (comportement non défini en Rust). |
| P2-4 | `ini.rs`, `paths.rs` | Un `.ini` non UTF-8 est ignoré sans message. |
| P2-5 | `hotkeys.rs`, daemon | F12 seule est réservée par Windows ; une touche occupée n'est jamais réessayée. |
| P2-6 | `daemon/main.rs` | Icône créée trop tôt à l'ouverture de session = arrêt du daemon. |
| P2-7 | `_base/alerts.js` | Un abonnement offert peut être masqué si un lot précédent est incomplet. |
| P2-8 | `ui/live.js` | Relevé chaque seconde même fenêtre masquée. |
| P2-9 | `secrets.rs`, `obsws.rs` | Commentaires périmés ou mal placés. |

## Vérifié et jugé correct

- `global.ini` n'est jamais écrit par l'injection ; `user.ini` seulement par le Dual-Preview (4 clés, OBS fermé, avec contrôle).
- L'import `.livesetup` ne contient aucun chemin de fichier, refuse les champs inconnus et les secrets, et limite la taille.
- Clés chiffrées par DPAPI, jamais renvoyées à la page sauf « Copier la clé », à la demande.
- L'installeur du module vertical est vérifié (taille et SHA-256).

## À vérifier en réel sur OBS 33.x

- Clés du module Aitum Vertical (`update_stream_server`, `update_stream_key`).
- Nom de la clé `ConfirmOnExit` (section `General`) dans `user.ini` / `global.ini`.
- Raccourcis dans les jeux qui bloquent les touches globales (`RIDEV_NOHOTKEYS`) : réglé en v1.1 par un crochet clavier bas niveau. Reste à essayer avec un anti-triche.
- La musique jouée sur la même sortie que le jeu reste captée par « Audio Bureau », donc présente dans la rediffusion : l'interface l'indique.

## État des corrections

Les 6 P0, les 27 P1 et les 9 P2 sont corrigés dans le code.

| Contrôle | Résultat |
|---|---|
| Tests automatiques | 137 réussis, 0 échec |
| `clippy -D warnings` | aucun avertissement |
| Daemon isolé, faux OBS (serveur obs-websocket de test) | 0 à 0,1 % d'un cœur, 1,9 Mo privés, 12 Mo d'ensemble de travail ; reconnexion après arrêt brutal ; jeu lancé avant OBS bien appliqué |
| Interface isolée, 1920×1080, 2560×1440 et 1100×720 | aucun débordement, aucune erreur JavaScript |
| Mode Live ouvert 4 fois | un clic = une action |
| Sortie de l'étape 2 | 0 aperçu encore chargé |
| Aperçu, 4 styles × 2 formats | positions fournies par le code d'injection |
| `config.toml` abîmé | réparé, original gardé, message affiché |

### Essais dans le vrai OBS 33.0.3 (22 décembre 2026, look FPS Tryhard, 16:9, hors live)

| Essai | Résultat |
|---|---|
| « Préparer et lancer » deux fois de suite | 11 s chacune, OBS fermé proprement puis rouvert ; `service.json` identique du début à la fin (P0-1) |
| Préparation, puis retour arrière, pendant un enregistrement | refusés tous les deux, enregistrement intact (P0-4) |
| Mode Live rouvert 4 fois, puis 1 clic sur Micro | une seule bascule (P0-5) |
| F9 et F10 (touches simulées, sur le bureau) | une action par appui |
| OBS fermé puis rouvert | reconnexion en 16 s, F10 fonctionne |
| Daemon réel, 15 s | CPU non mesurable, 1,9 Mo privés, 11,6 Mo d'ensemble de travail |
| Retour à la sauvegarde d'avant les essais | 53 fichiers sur 53 identiques ; clé chiffrée dans les sauvegardes (P0-6) |

### Non vérifié

- Un vrai live : clé acceptée par Twitch, coupure Internet, arrêt brutal d'OBS, protection contre la fermeture pendant un live.
- Relais, test de clé et test de débit : `ffmpeg` et `mediamtx` ne sont pas installés sur ce PC ; seuls des processus factices ont servi.
- Raccourcis dans un jeu en plein écran, micro réellement débranché, Twitch + TikTok, look 3D Studio (Liquid Glass a depuis été remplacé par Éclipse).
### Comportements voulus

- Après une simple reconnexion à OBS, la scène choisie à la main n'est pas changée.
- Les overlays déjà installés ne reçoivent les corrections du chat et des alertes qu'au prochain « Préparer et lancer mon OBS ».

## Checklist de validation finale

```powershell
cargo +stable-x86_64-pc-windows-msvc test --workspace --target-dir target\v7
cargo +stable-x86_64-pc-windows-msvc clippy --workspace --all-targets --target-dir target\v7 -- -D warnings
cargo +stable-x86_64-pc-windows-msvc build --release --workspace --target-dir target\v7
powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -SkipBuild -TargetDir target\v7
```

Tests manuels sur OBS 33.x (hors live) :

1. **Lancement et clé** : « Préparer et lancer mon OBS » deux fois de suite. OBS s'ouvre sur la configuration LiveSetup, et la clé Twitch est toujours là la 2ᵉ fois (OBS → Paramètres → Stream).
2. **Protection du live** : démarre un *enregistrement* dans OBS, puis relance « Préparer et lancer ». LiveSetup refuse et l'enregistrement continue.
3. **Mode Live et raccourcis** : ouvre et ferme le Mode Live trois fois, clique une fois sur Micro (il reste coupé), puis essaie F9 et F10 dans un jeu en plein écran.
4. **Reconnexion et micro** : ferme OBS brutalement (Gestionnaire des tâches), rouvre-le : F10 remarche en moins de 30 s. Débranche puis rebranche le micro USB : il reste choisi à l'étape 3 et OBS le reprend.
5. **Retour arrière** : Historique → restaure la sauvegarde d'avant. Tes anciens profils, scènes et réglages de diffusion sont revenus.
