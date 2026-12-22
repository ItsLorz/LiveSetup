# Overlays « studio » — partie 2 : pack FPS Tryhard

Habillage de diffusion e-sport : Bahnschrift (DIN livrée avec Windows), plaques encre pleines,
coupes à 45°, filets de 1 px, repères de calibrage, micro-télémétrie en **valeurs réelles uniquement**.
Même design system que la partie 1 (`base.css` : grille 12 colonnes, marges sûres, `1rem` = 10 px de
référence 1080p, décalage d'entrée 80 ms, `tabular-nums`, micro-labels en capitales).

## Fichiers (`templates/overlays/tryhard/`)

| Fichier | Rôle |
|---|---|
| `starting_soon.html` | **Match Briefing** : titre + compte à rebours `T-mm:ss` (barre segmentée, échelle 000–100), carte Briefing (joueur, statut Standby, heure locale, canaux). |
| `brb.html` | **Tech Pause** : chrono de pause réel (`data-countup`), barre « standby », carte Statut avec l'heure de début de la pause. |
| `ending.html` | **Post-Match Summary** : durée du live (`UP`, ou `UP≈`, ou `SESSION` à défaut), heure de fin, canaux, signature « GG WP ». |
| `webcam_frame.html` | Cadre compact : filet 1 px, crochets d'angle, graduations, **biseaux pleins** (OBS ne rogne pas la vidéo), plaque pseudo, **statut micro**. |
| `backdrop.html` | Fond 9:16 : grille tactique, règle graduée, crochets de visée autour de la bande de jeu. |
| `info_bar.html` | Bande ultra-fine (16:9 hors jeu, 9:16) ; plaque compacte 2 lignes sous la webcam en disposition HUD. |
| `theme.css` / `theme.js` | Style et comportements du pack (réécrits). |

Les 5 nouveaux HTML sont embarqués dans `embedded_theme_files("tryhard")` (`overlay.rs`).

## Zones sûres

- **16:9, scène de jeu (disposition HUD)** : minimap, killfeed, score, viseur et bande vie/munitions
  (15 % du bas) ne sont jamais couverts. La webcam et sa plaque sont à droite, entre 34 % et 64 % de la hauteur.
  *Décision* : le « bandeau ultra-fin » n'est **pas** posé en bas de l'écran de jeu (zone munitions) ;
  il devient une plaque compacte collée sous la webcam. Partout ailleurs, il reste une bande de 1 ligne.
- **9:16** : contenu dans une colonne unique entre 15 % et 62 % de la hauteur, à gauche de la colonne des
  boutons TikTok (x > 86 %). Vérifiable avec `setSafeZones(true)` ou la case « Zones sûres » de la galerie.

## Télémétrie (aucune valeur inventée)

| Libellé | Source |
|---|---|
| `UP` | `setState({ streamStart })` envoyé par le daemon, ou l'événement `obsStreamingStarted`. |
| `UP≈` | Live déjà lancé au chargement (`obsstudio.getStatus`). |
| `SESSION` | Depuis la première apparition d'une page du pack ; au-delà de 30 min d'absence, nouvelle session. |
| `CHAT` | Messages par minute mesurés par la source Chat (stockage local partagé). |
| `DERNIER` | Dernière alerte réelle affichée (les alertes de test sont exclues). |
| `RENDU` | Images/s réellement rendues par la page (rAF). |
| Règles graduées | Coordonnées en px du canvas de référence 1080p. |

## Statut du micro

Le contrat `setState` accepte `{ mic: true | false | null }`. Le cadre webcam affiche :
`MIC ON` (couleur secondaire), `MIC OFF` (plaque rouge, icône barrée clignotante) ou `MIC` (neutre, sans info).

Qui l'envoie :
- **daemon** (`engine.rs`) : relève l'état de la source micro toutes les **3 s** (`MIC_EVERY`) et publie tout
  changement via `self.overlay("setState", …)` (bus local `ws://127.0.0.1:4466/overlay` + obs-websocket) ;
  rappel de l'état sur le bus toutes les **20 s** (`MIC_RESYNC`) pour les sources rechargées ;
  la touche *Couper le micro* publie l'état immédiatement ;
- **Mode Live de l'interface** (`live.rs`, `live_toggle_mute`) : publie `setState({ mic })` après le basculement.

## Glitch

`.tg-glitch` : **160 ms**, découpage par tranches + séparation chromatique (couleurs du thème).
Déclenché uniquement à l'arrivée sur une scène, au changement de scène, à la fin du compte à rebours et à
l'entrée d'une alerte. Jamais en boucle, jamais sur la webcam, désactivé avec « réduire les animations ».
Le radar et le balayage laser en boucle de l'ancien pack sont supprimés.

## Mesures (WebView2, 1920×1080, Match Briefing)

144 i/s (fréquence de l'écran), pire image 7,2 ms, tas JS ~1,1–1,6 Mo stable sur 20 s, fond transparent.

## À vérifier dans OBS (VERIFY)

- Alpha réel des sources navigateur (fond `transparent`) dans OBS 33.
- `obsstudio.getStatus` : demande le niveau d'accès « lecture du statut d'OBS » de la source.
- Partage du `localStorage` entre sources navigateur (Chat → bandeau).
- Nom de la source micro relevée par le daemon dans la collection de l'utilisateur.
- Rendu à 720p et avec mise à l'échelle Windows ≠ 100 %.
