# Checklist QA — overlays (Relax Deluxe, HOLO VIP, Black and White, Team NGP, Girly)

À dérouler pour chaque look, dans OBS 33 réel. Cocher seulement après l'avoir vu de ses yeux.
Outils : galerie (étape 2 → « Voir les looks en grand »), écran final → « Tester dans OBS »
(alerte, compte à rebours, **zones sûres**), Streamdeck (micro).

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
- [ ] Relax Deluxe : la courbe respire, la barre d'objectif est au-dessus de la webcam (en 9:16 : dans le bas de la caméra), le chat ne couvre ni le titre ni le minuteur.
- [ ] HOLO VIP : anneau de chrome en mouvement et lignes de relief traversées par la lumière ; dernier message du chat en blanc ; la caméra s'arrête au-dessus de la barre du cadre.
- [ ] Black and White : le bord d'encre bouge lentement sans couture, les contours restent nets par-dessus l'encre, le chat tient dans son cadre en Just Chatting.
- [ ] Team NGP : pinceaux et dégradé en mouvement continu, reflet sur le logo et la mascotte (il traverse tout, disparaît, puis revient ; jamais figé), mascotte qui respire sur Lancement et Fin, chat masqué sur ces deux scènes (l'œil d'OBS l'affiche) ; cadre webcam : les 4 coins de l'image coupés net, aucun pixel de caméra hors du cadre néon ; plaque : pseudo et lien entiers.
- [ ] Girly : le bon chaton sur chaque écran, animé, contours nets sans halo sombre ; titre « Je / reviens » → chaton dans son carton ; cadre webcam : aucun pixel de caméra hors du liseré, oreilles entières ; chaton « En direct » présent ou absent selon la case de l'étape 2.
- [ ] Canvas 1280×720 : textes nets, rien de coupé, proportions identiques au 1080p.
- [ ] Windows à 125 % / 150 % : même rendu (les sources ont une taille fixe en px de canvas).

## 3. Mises en page

- [ ] Starting Soon / Pause / Fin en 16:9 : alignement sur la grille (marges égales gauche/droite, haut/bas).
- [ ] Titre long (3 lignes max en 16:9, 2 en 9:16) : la taille se réduit, rien ne déborde.
- [ ] Réseaux vides : aucune case vide ni filet orphelin (Fin et pied de page).
- [ ] **9:16** (OBS Vertical / Aitum) : « Afficher les zones sûres » → aucun texte dans le haut (15 %),
      le bas (38 %) ni sous les boutons de droite.
- [ ] Black and White, Team NGP et Girly, scène Jeu 16:9 : minimap, killfeed, score, viseur, vie et munitions **jamais couverts**
      (bandeau = plaque compacte sous la webcam).

## 4. Comportements

- [ ] Compte à rebours : décompte à la seconde, barre de progression, état « C'est parti » à zéro.
- [ ] Pause : chrono qui monte depuis l'arrivée sur la scène, heure de début correcte.
- [ ] Chaque look : chaque changement de scène joue la transition du look ; la scène change **pendant** que l'écran est couvert, sans éclair ni image de l'ancienne scène à la fin.
- [ ] Alerte test : entrée, maintien, sortie. Black and White : le pseudo s'imprime derrière la brosse et part avec elle. Team NGP : tout est en français, un pseudo long rétrécit, la mascotte surgit sur un raid. Girly : un chaton différent pour follow, sub, don, bits et raid, message en entier.
- [ ] Délai : réglé hors live, il s'applique au lancement ; réglé en live, « Appliqué au prochain lancement » reste affiché jusqu'au redémarrage du flux.
- [ ] Micro : couper/rétablir dans OBS (ou F10, ou Streamdeck) → badge micro du cadre webcam à jour en ≤ 3 s.
      Nécessite le daemon à jour (relancer LiveSetup après mise à jour).
- [ ] Couleurs modifiées dans LiveSetup : mises à jour à chaud dans OBS (la transition, elle, change au prochain « Préparer et lancer mon OBS »).
- [ ] Windows → « Réduire les animations » : plus de mouvement de caméra, de glitch ni de parallaxe.

## 5. Performances

- [ ] OBS → Statistiques, 10 min en scène Starting Soon : pas d'images sautées dues au rendu.
- [ ] Gestionnaire des tâches : processus `obs-browser-page` stable en mémoire (pas de hausse continue).
- [ ] Source masquée (œil fermé) : animations en pause (CPU/GPU en baisse).

## 6. Hors ligne et déterminisme

- [ ] Câble réseau débranché : tous les overlays s'affichent à l'identique (aucune ressource distante).
- [ ] Deux rechargements de la même scène : image identique (grain, bokeh et poses à graine fixe).
