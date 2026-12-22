# Checklist QA — overlays « studio » (3D Studio, Éclipse, FPS Tryhard)

À dérouler pour chaque look, dans OBS 33 réel. Cocher seulement après l'avoir vu de ses yeux.
Outils : galerie (étape 2 → « Voir les looks en grand »), écran final → « Tester dans OBS »
(alerte, compte à rebours, **zones sûres**), Mode Live (micro).

## 1. Installation

- [ ] Choisir le look à l'étape 2 : la vignette anime **seulement au survol**, la description correspond.
- [ ] « Préparer et lancer mon OBS » : aucune erreur, `global.ini` intact (sauvegarde horodatée présente).
- [ ] Dans OBS, les scènes existent : Starting Soon, Jeu, Just Chatting, Pause, Fin, + sources Chat et Alertes.
- [ ] Le dossier des overlays ne contient **aucune** clé de stream ni identifiant (`Select-String -Path *.html,*.js -Pattern "live_|stream_key"` ne trouve rien).

## 2. Rendu et transparence (OBS 33)

- [ ] Scène Jeu : autour de la webcam, du bandeau, du chat et des alertes, le jeu se voit (alpha réel, pas de fond noir).
- [ ] Cadre webcam : **aucun coin de la vidéo ne dépasse** du cadre (masque d'OBS), y compris en changeant la résolution de la caméra.
- [ ] Alt+Tab pendant un jeu : l'écran reste diffusé, sans image noire.
- [ ] Just Chatting : caméra et écran visibles ensemble, en 16:9 et 9:16.
- [ ] 3D Studio : l'emblème 3D est visible. Si la source affiche des anneaux plats en CSS, l'accélération GPU des sources navigateur est coupée (réglage OBS → Avancé) : le noter.
- [ ] Éclipse : couronne animée visible ; à zéro, la totalité tombe pile.
- [ ] Canvas 1280×720 : textes nets, rien de coupé, proportions identiques au 1080p.
- [ ] Windows à 125 % / 150 % : même rendu (les sources ont une taille fixe en px de canvas).

## 3. Mises en page

- [ ] Starting Soon / Pause / Fin en 16:9 : alignement sur la grille (marges égales gauche/droite, haut/bas).
- [ ] Titre long (3 lignes max en 16:9, 2 en 9:16) : la taille se réduit, rien ne déborde.
- [ ] Réseaux vides : aucune case vide ni filet orphelin (Fin et pied de page).
- [ ] **9:16** (OBS Vertical / Aitum) : « Afficher les zones sûres » → aucun texte dans le haut (15 %),
      le bas (38 %) ni sous les boutons de droite.
- [ ] FPS Tryhard, scène Jeu 16:9 : minimap, killfeed, score, viseur, vie et munitions **jamais couverts**
      (bandeau = plaque compacte sous la webcam).

## 4. Comportements

- [ ] Compte à rebours : décompte à la seconde, barre de progression, état « C'est parti » à zéro.
- [ ] Pause : chrono qui monte depuis l'arrivée sur la scène, heure de début correcte.
- [ ] Changement de scène dans OBS : transition d'entrée (Tryhard : glitch ≤ 160 ms, jamais en boucle).
- [ ] Alerte test : entrée, maintien, sortie ; n'apparaît **pas** dans « DERNIER » (Tryhard).
- [ ] Délai : réglé hors live, il s'applique au lancement ; réglé en live, « Appliqué au prochain lancement » reste affiché jusqu'au redémarrage du flux.
- [ ] Micro : couper/rétablir dans OBS (ou F10, ou Mode Live) → badge micro du cadre webcam à jour en ≤ 3 s.
      Nécessite le daemon à jour (relancer LiveSetup après mise à jour).
- [ ] Live démarré : Tryhard affiche `UP` avec la durée exacte ; live arrêté → `SESSION`.
- [ ] Couleurs modifiées dans LiveSetup : mises à jour à chaud dans OBS (3D Studio : anneaux et lumières incluses).
- [ ] Windows → « Réduire les animations » : plus de mouvement de caméra, de glitch ni de parallaxe.

## 5. Performances

- [ ] OBS → Statistiques, 10 min en scène Starting Soon : pas d'images sautées dues au rendu.
- [ ] Gestionnaire des tâches : processus `obs-browser-page` stable en mémoire (pas de hausse continue).
- [ ] Source masquée (œil fermé) : animations en pause (CPU/GPU en baisse).

## 6. Hors ligne et déterminisme

- [ ] Câble réseau débranché : tous les overlays s'affichent à l'identique (aucune ressource distante).
- [ ] Deux rechargements de la même scène : image identique (grain, bokeh et poses à graine fixe).

## 7. Blender (facultatif)

- [ ] `blender --background --factory-startup --python blender/render_3d_assets.py -- --passes --webm`
      → lignes `[LiveSetup] OK`, `studio-assets.js` régénéré, PNG RGBA + caches alpha, WebM avec alpha.
- [ ] Recharger 3D Studio : l'emblème utilise les maillages Blender (anneau extérieur à 24 encoches).
