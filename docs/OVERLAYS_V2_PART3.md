# Overlays « studio » — partie 3 : pack 3D Studio + Blender

Plateau de rendu produit : emblème Three.js (anneaux métal, gemme irisée, PBR, environnement
studio local) posé sur un sol avec ombre de contact. La typo éditoriale (Segoe UI Variable Display)
suit le design system commun (grille 12 colonnes, marges sûres, `1rem` = 10 px de référence,
micro-labels, chiffres tabulaires, décalage d'entrée 80 ms, grain anti-banding déterministe).

## Fichiers (`templates/overlays/studio/`)

| Fichier | Rôle |
|---|---|
| `starting_soon.html` | Texte + compte à rebours (chiffres fins, unités Min/Sec, barre) sur les colonnes 1-6, plateau 3D sur 7-12, réseaux en pied. |
| `brb.html` | Chrono de pause réel + heure de début de la pause. |
| `ending.html` | Liste des réseaux dans la colonne de texte, plateau 3D à droite. |
| `webcam_frame.html` | Plaque pleine aux 4 coins (OBS ne rogne pas la vidéo), biseau métal Three.js, plaque pseudo, **statut micro** (`setState({ mic })`). |
| `theme.css` | Mise en page 16:9 et 9:16 (dessinées séparément), chat, alertes, bandeau, fond vertical. |
| `theme.js` | Grain, ajustement du titre, position du halo et du sol, statut micro, chargement du rendu 3D. |
| `studio-scene.js` | Rendu Three.js : l'emblème se cale sur `[data-stage]`, ombre de contact, mode « réduire les animations ». |
| `studio-assets.js` | Maillages Blender (.glb base64) ou `null` (géométrie procédurale identique). |

Les 4 nouveaux HTML sont embarqués dans `embedded_theme_files("studio")` (`overlay.rs`).
Le fond vertical et le bandeau utilisent les fichiers communs, habillés par `theme.css`.

## Mises en page

- **16:9** : texte sur les colonnes 1-6, plateau sur 7-12. La légende du plateau porte le numéro d'écran (01 Avant-live, 02 Pause, 03 Fin).
- **9:16** : plateau en haut, texte dessous, réseaux au pied. Tout se trouve entre 15 % et 62 % de la hauteur, à gauche des boutons TikTok (contrôlé avec `setSafeZones(true)`).
- **Fond vertical** : petit emblème à droite du chat, sous le bandeau, hors de la bande de jeu.

## Rendu 3D

- Three.js r188 embarqué, environnement PMREM local, alpha prémultiplié.
- Les écrans plein cadre tournent à 60 i/s ; le fond vertical et le cadre webcam à 30 i/s.
- Pause quand la source est masquée, contexte libéré à la fermeture.
- Repli CSS si WebGL 2 est absent ou si le contexte est perdu (`?nogl` pour le tester) : anneaux CSS au même endroit, jamais d'écran noir.
- « Réduire les animations » : pas d'entrée en profondeur, rotation 4× plus lente, caméra fixe.

## Blender : `blender/render_3d_assets.py`

```powershell
blender --background --factory-startup --python blender/render_3d_assets.py -- --passes --webm
```

- Régénère `studio-assets.js` (.glb en base64). La géométrie vient de `scripts/blender/studio_assets.py`, une seule définition partagée.
- `--passes` : une pose par écran (starting, pause, ending), en PNG RGBA 16 bits sur fond transparent, avec un cache alpha en niveaux de gris. Le script vérifie que la couverture alpha est entre 0 et 1.
- `--webm` : boucle de 4 s à 60 i/s, alpha VP9.
- `--engine cycles` : ajoute l'ombre de contact (shadow catcher).
- Écrit un `manifest.json` (fichiers, tailles, version de Blender, moteur).

Le script n'a **pas** été exécuté ici, car Blender n'est pas installé sur cette machine. Sans lui,
le rendu temps réel utilise la géométrie procédurale équivalente.

## Mesures (WebView2, 1920×1080, Starting Soon, WebGL actif)

144 i/s (fréquence de l'écran), pire image 7,1 ms, tas JS ~9 Mo stable sur 20 s, fond transparent.

## À vérifier (VERIFY)

- **OBS** : alpha réel du canvas WebGL dans OBS 33, accélération GPU des sources navigateur, rendu en 720p et avec une mise à l'échelle Windows différente de 100 %.
- **Blender** : nom du moteur Eevee (4.2+), `is_shadow_catcher`, encodage WebM VP9 + RGBA.
