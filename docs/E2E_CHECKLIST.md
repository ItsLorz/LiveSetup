# Checklist de test de bout en bout

À faire avant une publication, sur un vrai OBS 33.x. Durée : environ 25 minutes.
Pour les essais de live, utilise une clé de test ou un compte secondaire.

## 0. Première ouverture
- [ ] « Bienvenue », « Commencer », puis les 4 étapes. Aucune connexion n'est imposée.
- [ ] Plateforme : la question des 1 000 abonnés apparaît pour TikTok et Twitch + TikTok ; « Non » propose Twitch.
- [ ] Comptes : « Se connecter avec Twitch » (code, annulation, sans Internet). Pseudo, photo, clé, chat et followers arrivent seuls. Sans compte ni pseudo, « Continuer » l'explique.
- [ ] Look : Relax Deluxe, HOLO VIP, Black and White, Team NGP et Girly s'affichent, sans vignette noire. Ambiances et « Tester la transition » fonctionnent.
- [ ] Vérification : voix normale → « on t'entend bien » ; chuchotement → « à peine » ; micro coupé → « on ne t'entend pas ». L'image de la webcam bouge ; cache fermé → « image noire ».
- [ ] « Préparer mon OBS » : OBS se ferme, se rouvre sur le profil LiveSetup, la clé y est, l'accueil s'affiche.

## 1. Accueil de tous les jours
- [ ] Au lancement suivant, l'accueil s'ouvre directement. Le logo de l'en-tête y ramène de partout.
- [ ] Titre et catégorie : la modification est visible sur ta page Twitch en moins d'une minute.
- [ ] Compte lié avec une version 1.x : l'autorisation est proposée, sans bloquer le live.
- [ ] Changer de look puis « Lancer mon live » : OBS se met à jour une seule fois, puis le lancement s'ouvre.
- [ ] Débrancher la webcam ou le micro : l'accueil le dit en moins de 10 s après un retour sur la fenêtre.
- [ ] « Lancer mon live » : OBS fermé puis ouvert, micro coupé (bouton « Activer »), clé manquante, puis « Passer en direct ». Le Streamdeck s'ouvre tout seul et propose « Afficher Jeu ».
- [ ] Fermer puis rouvrir LiveSetup pendant le live : l'accueil dit « Tu es en direct », le Streamdeck est ouvert.
- [ ] TikTok par clé : « Récupérer ma clé sur TikTok », copier l'URL puis la clé ; LiveSetup revient devant et OBS reçoit la clé. Copier autre chose entre-temps est sans effet.
- [ ] Une clé collée à la main n'est jamais remplacée par celle de Twitch. « Déconnecter » efface la clé venue de Twitch.

## 2. Aide
- [ ] « Vérifier maintenant » OBS fermé, puis ouvert, puis avec le micro coupé : le bon point change, son bouton répare.
- [ ] « Revenir en arrière » : OBS retrouve ses anciens profils et scènes.
- [ ] Essais dans OBS : alerte, compte à rebours, zones TikTok (elles s'effacent au bout de 10 s).

## 3. Scènes automatiques
- [ ] Lancer un jeu → scène de jeu. Le quitter → scène prévue par le style.
- [ ] Pendant le jeu, choisir une autre scène dans OBS, puis quitter le jeu : la scène choisie reste.
- [ ] Mettre en pause dans LiveSetup : la coche de l'icône près de l'horloge suit. Et inversement.
- [ ] En pause, F9 et F10 marchent encore.

## 3 bis. Raccourcis (Streamdeck)
- [ ] OBS fermé : badges « Prêt », F5 actualise la page du navigateur. OBS ouvert : badges « Actif ».
- [ ] En jeu, plein écran : F1 à F5 changent de scène avec la transition du look.
- [ ] LiveSetup au premier plan, clavier à touches macro branché : « Changer » → Num4 seul : accepté, Verr Num allumé ou éteint. « Changer » → M : avertissement jaune, accepté.
- [ ] Touche déjà utilisée : « L'utiliser ici » la déplace, « Annuler » ne change rien.
- [ ] Réservation désactivée : le jeu reçoit aussi la touche.
- [x] K95 RGB Platinum, iCUE fermé : « Changer » → G1 à G6 captées directement.
- [ ] Même essai avec iCUE ouvert. Sinon F13 à F18 dans iCUE.
- [ ] OBS ouvert : G1 à G5 changent de scène, G6 coupe le micro.
- [ ] Souris : Mouse4 capté ; le pointeur reste fluide en jeu.
- [ ] Jeu lancé en administrateur : F1 à F5 répondent (touches réservées).

## 3 ter. Test de connexion automatique
- [ ] Connecter Twitch : « Analyse de ta connexion en cours… » apparaît, l'appli reste utilisable, puis un résultat clair.
- [ ] OBS fermé : dans OBS > Paramètres > Sortie et Vidéo, le débit, la taille et les FPS correspondent au résultat affiché.
- [ ] Sans Internet : « Test impossible pour l'instant », rien n'est bloqué et les réglages d'avant sont gardés.
- [ ] Pendant un live : le test est refusé.

## 3 quater. Chat dans OBS
- [ ] « Préparer mon OBS » : la fenêtre « Chat Twitch » est à droite, lisible, sur ta chaîne ; tes autres fenêtres sont toujours là.
- [ ] La déplacer ou la fermer, préparer à nouveau : elle reste comme tu l'as laissée.
- [ ] Écrire dans le chat après connexion à Twitch dans la fenêtre ; relancer OBS : toujours connecté.
- [ ] Option coupée dans « Mon matériel », préparer : la fenêtre disparaît.

## 4. Streamdeck
- [ ] Délai réglé OBS fermé, puis OBS ouvert : même valeur.
- [ ] Live lancé avec 15 s de délai : l'écart se voit sur un téléphone.
- [ ] Twitch + TikTok : arrêter TikTok seul affiche « TikTok ne diffuse pas ».
- [ ] Couper le réseau 20 s : reconnexion affichée, puis retour au vert.

## 5. Sécurité
- [ ] « Copier la clé » puis Win + V : la clé n'est pas dans l'historique. Après 60 s, coller ne donne rien.
- [ ] Le dossier `%LOCALAPPDATA%\LiveSetup` ne contient ta clé en clair nulle part.
- [ ] Un fichier `.livesetup` exporté ne contient ni clé, ni lien de widget.
- [ ] Occuper le port 4455, préparer OBS : le pilotage marche sur un autre port.
- [ ] Tuer LiveSetup pendant une restauration, le rouvrir : la restauration se termine.

## 6. Espace Utilisateur
Avatar
- [ ] Sans photo : initiales du pseudo sur les couleurs du thème, dans l'en-tête et le panneau.
- [ ] Photo de téléphone de plus de 10 Mo, prise en vertical : droite, carrée, enregistrée en une seconde ou deux.
- [ ] `%APPDATA%\LiveSetup\profile` ne contient que `avatar.webp` (64 Ko au plus) et `profile.json`.
- [ ] Un `.txt` renommé en `.png`, un SVG, une image de plus de 20 Mo : refusés, l'ancienne photo reste.
- [ ] Effacer `avatar.webp` à la main, relancer : les initiales reviennent.
- [ ] Nom choisi à la main, puis pseudo changé : le nom reste. « Le même que sur mon stream » : il suit.

Jour / Nuit
- [ ] Le cercle part du bouton, dure moins d'une demi-seconde, sans saccade ni flash.
- [ ] En Jour, puis en Nuit : accueil, 4 étapes, Aide, Streamdeck, retour en arrière, Mode Avancé, galerie des looks, pied de page.
- [ ] Relance à froid, Windows en clair puis en sombre : la fenêtre s'ouvre directement dans le bon thème.
- [ ] Windows → Accessibilité → Effets d'animation désactivés : changement immédiat.

Réinitialisation (sur un PC ou un compte de test)
- [ ] Rien de coché : bouton désactivé. « Les deux » coche les deux cases.
- [ ] **OBS seul**, OBS ouvert : il se ferme proprement, seuls les profils et scènes de LiveSetup disparaissent, il se rouvre sans erreur. Historique → « Restaurer » les ramène.
- [ ] **OBS seul, pendant un live** : refusé, rien ne change.
- [ ] **LiveSetup seul** : `EFFACER` demandé ; OBS intact ; redémarrage sur le premier lancement.
- [ ] **Les deux** : premier lancement, thème Nuit, aucune clé, aucun historique, plus de démarrage avec Windows.
- [ ] Fermer LiveSetup avant son redémarrage automatique, puis le rouvrir : état vierge quand même.

## 7. Pied de page
- [ ] DISCORD ouvre `discord.gg/p2cSqDW8uQ` dans le navigateur, pas dans LiveSetup.
- [ ] Le bouton est atteignable avec Tab et s'active avec Entrée.

## 8. Installateur (sur un PC ou un compte de test)
- [ ] `LiveSetup-Setup.exe` s'ouvre en français, sans demander de droits administrateur, et propose `%LOCALAPPDATA%\Programs\LiveSetup`.
- [ ] Case du raccourci cochée : un seul raccourci sur le Bureau, avec la bonne icône. Réinstaller n'en ajoute pas un deuxième.
- [ ] Réinstaller pendant que les scènes automatiques tournent : elles se relancent à la fin.
- [ ] Réinstaller pendant un multistream : l'installateur demande de l'arrêter, puis reprend avec « Réessayer ».
- [ ] Désinstaller sans cocher la case : raccourcis, programme et démarrage avec Windows retirés ; `%APPDATA%\LiveSetup` et `%LOCALAPPDATA%\LiveSetup` intacts.
- [ ] Désinstaller en cochant la case, OBS ouvert : refus clair ; OBS fermé : données effacées, OBS s'ouvre normalement.
- [ ] Sur Windows 10 sans WebView2 : l'installateur le télécharge, puis LiveSetup s'ouvre.
