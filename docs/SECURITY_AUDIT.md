# Audit de sécurité et de fiabilité — 22 décembre 2026

Périmètre : cœur Rust, daemon, multistream, commandes Tauri, interface, overlays, presets, scripts.
Cet audit complète `AUDIT_V1.md` : seuls les défauts trouvés cette fois sont listés.

## Failles corrigées

| Gravité | Fichier / module | Faille | Correctif | Test de non-régression |
|---|---|---|---|---|
| **Critique** | `multistream/mediamtx.rs`, `net.rs`, `relay.rs` | L'API locale du relais MediaMTX n'avait pas de mot de passe. Un programme du PC, ou une page web visant `127.0.0.1`, pouvait lire ou modifier la diffusion. | Mot de passe aléatoire à chaque démarrage, un seul compte autorisé. API coupée sur la configuration VPS. | tests `mediamtx`, `net` (authentification) |
| **Critique** | `ui/easy.rs` (installeur Aitum) | L'installeur était vérifié, puis relancé par son chemin en administrateur : il pouvait être remplacé entre les deux. | Fichier verrouillé pendant la vérification **et** l'exécution, dans un dossier neuf (aucune DLL voisine). | taille et SHA-256 épinglés ; verrou relu, pas de test automatique |
| **Élevée** | `core/backup.rs` | Les adresses de widgets (StreamElements, Streamlabs) contiennent un jeton et restaient en clair dans les sauvegardes de scènes. | Tout le dossier des scènes est chiffré (DPAPI) dans les sauvegardes. | `widget_tokens_in_scenes_are_encrypted_in_snapshots` |
| **Élevée** | `core/backup.rs` | Un manifeste ou un journal de sauvegarde modifié pouvait faire écrire ou supprimer hors des dossiers d'OBS. | Noms, chemins relatifs et cibles contrôlés avant toute action. | `tampered_manifest_cannot_reach_other_folders` |
| **Élevée** | `core/external.rs`, `ui/*.rs` | `explorer` et `curl` étaient lancés par leur nom : un faux programme placé à côté pouvait partir à leur place. Même risque avec un `PATH` relatif pour `ffmpeg` et `mediamtx`. | Chemins Windows complets, entrées relatives du `PATH` ignorées, liens ouverts depuis une liste fermée. | tests `external`, `first_binary`, `help_links_are_a_closed_list` |
| **Élevée** | `ui/multistream.rs`, `ui/easy.rs`, `*.js` | « Copier la clé » renvoyait la clé à la page web de l'interface et la laissait dans l'historique du presse-papiers. | Copie faite en Rust, exclue de l'historique et du cloud, effacée après 60 s. | `page_never_reads_a_key` ; clé absente du DOM vérifiée |
| **Élevée** | `presets/just-chatting.toml` | Un navigateur au premier plan mettait **tout l'écran** à l'antenne (clé, mails…). | Règle retirée. La scène se choisit à la main. | `a_browser_never_starts_a_full_screen_scene` |
| **Moyenne** | `core/overlay.rs`, `tauri.conf.json` | Les pages d'overlays n'avaient pas de CSP. | CSP stricte : seuls le bus local, le chat Twitch et ses émoticônes sont joignables. CSP de l'app resserrée. | test `overlay` ; 3 looks dans OBS 33.0.3 : 0 refus |
| **Moyenne** | `core/obs/websocket.rs`, `paths.rs` | Port de pilotage déjà pris : OBS n'était plus pilotable, sans explication. Un port invalide était accepté. | Port libre choisi parmi 21 quand LiveSetup active le serveur. | tests `websocket`, `paths` |
| **Moyenne** | `daemon/engine.rs` | Port du bus d'overlays occupé au démarrage : alertes et compte à rebours muets jusqu'au redémarrage. | Nouvel essai toutes les 15 s. | relu, pas de test automatique |

## États faux ou bloquants corrigés

| Gravité | Fichier / module | Défaut | Correctif | Test |
|---|---|---|---|---|
| **Élevée** | `daemon/engine.rs` | Les scènes automatiques remplaçaient la scène choisie à la main (retour au bureau, démarrage, rechargement). | Le choix manuel gagne. Rien n'est forcé au démarrage. | `manual_scene_choices_are_respected` |
| **Élevée** | `ui/easy.js` | Test micro trop flatteur : WebView2 amplifiait la voix, puis OBS la coupait. | Traitements désactivés, seuils calés sur le filtre d'OBS, message « On t'entend à peine ». | 4 niveaux simulés |
| **Moyenne** | `daemon`, `core/live.rs`, `ui` | Mode manuel perdu au redémarrage et invisible dans l'interface. Décocher « Scènes automatiques » arrêtait aussi les raccourcis. | État unique partagé (`state\scenes-manuel`) : actives, en pause ou arrêtées. | `manual_mode_is_remembered`, `manual_mode_set_elsewhere_is_seen_before_acting` |
| **Moyenne** | `ui/live.rs`, `core/delay.rs` | Le délai disparaissait quand OBS était fermé. | Toujours visible. OBS fermé, il est écrit dans le profil LiveSetup uniquement. | `closed_obs_profile_keeps_every_other_setting` |
| **Moyenne** | `ui/easy.js` | Une nouvelle clé TikTok obligeait à relancer OBS. « Connecté » s'affichait sans vérification. | Envoi immédiat si OBS est prêt. Le libellé devient « Clé enregistrée ». | OBS 33.0.3, clé factice |
| **Moyenne** | `ui/live.js` | En double diffusion, rien ne montrait qu'une des deux cibles était arrêtée. | Alerte dans le Mode Live, lue auprès d'Aitum Vertical. | état « à l'arrêt » vérifié dans OBS |

## Espace Utilisateur : protections

| Sujet | Protection | Test |
|---|---|---|
| Image piégée ou énorme | Signature PNG / JPG / WEBP lue dans les octets, pas dans le nom. 20 Mo et 60 mégapixels au plus, dimensions lues avant décodage. | 5 fichiers piégés refusés dans l'app |
| Données cachées (position GPS, appareil) | L'image est redessinée, puis Rust reconstruit le fichier avec les seuls blocs d'image. | `profile` ; EXIF factice absent du résultat |
| Sortie du dossier | Aucun nom de fichier n'est transmis : Rust écrit toujours `%APPDATA%\LiveSetup\profile\avatar.webp`. | `profile` |
| Effacement accidentel | Résumé exact, puis second appui (OBS, récupérable) ou mot `EFFACER` (LiveSetup, définitif). Rust revérifie les deux et refuse un résumé périmé. | `a_reset_needs_the_right_confirmation` |
| Données d'OBS hors périmètre | Seuls les profils et scènes `LiveSetup_…` portant notre marque. `global.ini` jamais écrit, `user.ini` : les 4 lignes de sélection. | `obs_reset_removes_only_what_livesetup_created` ; OBS 33.0.3 portable |
| Fichier verrouillé en cours de route | Tout est d'abord mis de côté ; au premier échec, tout est remis en place. | `nothing_changes_while_obs_is_open_or_when_a_step_fails` |
| Lien ou jonction dans un dossier effacé | Le lien est retiré, sa cible n'est jamais suivie. | `deletion_never_leaves_its_folders` |

## Écoute du clavier (v1.1.0)

| Sujet | Protection | Test |
|---|---|---|
| Lecture de ce qui est tapé | Chaque touche est comparée aux touches choisies puis oubliée. Rien n'est écrit, journalisé ni envoyé ; le journal ne note que l'action lancée. | relu ; `one_press_fires_once_and_is_swallowed_whole` |
| Écoute permanente | Crochets et Raw Input retirés dès qu'OBS est fermé, ou si aucun raccourci n'en a besoin. | `keys_are_watched_only_while_obs_is_open` |
| Clavier ralenti ou bloqué | Thread séparé, prioritaire, sans disque ni réseau dans le crochet. Windows retire tout seul un crochet trop lent. | réponse en moins de 1 ms, crochet réel |
| Capture dans l'interface | Une seule à la fois, 20 s au plus, annulée si la fenêtre perd le focus. | essai dans l'app |
| Clavier endommagé | Lecture seule : aucune commande HID envoyée. | relu |

## Connexion Twitch (v2.0)

- Facultative, trois permissions : `moderator:read:followers` (total de followers), `channel:read:stream_key` (clé de stream) et `channel:manage:broadcast` (titre et catégorie, modifiés seulement sur « Enregistrer »). Autorisation par code : ni mot de passe, ni secret d'application.
- La clé de stream reçue va droit au stockage chiffré (DPAPI). La page sait seulement qu'elle existe. Une clé collée à la main n'est jamais remplacée.
- Jetons chiffrés (DPAPI), jamais dans `config.toml`, un preset, un fichier `.livesetup`, un journal ou la page de l'application.
- Envoyés seulement à `id.twitch.tv` et `api.twitch.tv`, en HTTPS (WinHTTP), sans suivre de redirection.
- Photo de profil Twitch : à la première liaison ou sur demande, téléchargée seulement depuis `https://static-cdn.jtvnw.net/`, 4 Mo au plus, puis redessinée par la page comme une photo choisie à la main.
- Le total de followers est gardé dans `twitch-followers.json` avec l'identifiant du compte (donnée publique, aucun jeton). Il n'est pas exporté avec une config partagée.
- « Déconnecter » efface les jetons et la clé venue de Twitch de ce PC, et révoque l'autorisation chez Twitch.

## Alertes de dons

- Facultatives. Le presse-papiers n'est lu que pendant l'attente ouverte par « Connecter » (5 min au plus), et seulement pour y reconnaître un jeton StreamElements ou Streamlabs. Il est vidé une fois le jeton enregistré.
- Jeton chiffré (DPAPI), jamais dans `config.toml`, un fichier `.livesetup`, un journal ou la page. Envoyé seulement à `astro.streamelements.com` ou `sockets.streamlabs.com`, en TLS (WinHTTP).
- Ces jetons donnent plus de droits que la lecture des dons (limite des deux services). « Déconnecter » l'efface du PC ; pour l'annuler partout, régénère-le sur leur site.

## Mises à jour (v1.0.1)

- GitHub n'est contacté que sur un clic, et rien ne s'installe sans confirmation.
- Téléchargement en HTTPS, seulement depuis `github.com` et `*.githubusercontent.com`, redirections comprises.
- L'installateur n'est lancé que si son SHA-256 est celui de `SHA256SUMS.txt`. Cela écarte un fichier abîmé, pas un compte GitHub piraté : les deux fichiers viennent de la même Release.
- Jamais de retour à une version plus ancienne, ni de mise à jour pendant un live, un enregistrement ou un multistream.

## Risques restants

- **Effacer n'est pas broyer** : la réinitialisation supprime les fichiers comme le ferait la Corbeille vidée. Un outil de récupération peut en retrouver des morceaux ; les clés, elles, y restent chiffrées. En cas de doute, régénère ta clé Twitch.

- **Clé visible dans la ligne de commande de `ffmpeg`** (multistream et test de débit) : un programme lancé avec ton compte Windows peut la lire. ffmpeg n'offre pas d'autre moyen fiable pour RTMP.
- **DPAPI protège contre les autres comptes et la copie du disque**, pas contre un logiciel malveillant lancé dans ta session.
- **OBS garde sa propre clé en clair** dans `service.json`. C'est son fonctionnement normal.
- **Exécutables non signés** : Windows SmartScreen peut avertir au premier lancement.
- **obs-websocket sans mot de passe** : LiveSetup n'écrase pas ce choix. « Tester ma config » le signale.

## Choix techniques

- **Lien Discord** : ouvert par une commande Rust à liste fermée, pas par le plugin `opener`. La page envoie seulement le nom `discord`, elle ne peut donc ouvrir aucune autre adresse. Il n'y a pas de version web, donc pas de `rel="noopener"` à poser.
- **Look HOLO VIP** : il remplace Éclipse, qui avait remplacé Liquid Glass. Sa politique de sécurité autorise en plus une vidéo **locale** (`media-src`), jamais une vidéo distante.
