# Changelog

## v2.0.0 — 2026-12-29

**Tu configures une fois, puis tu lances en un clic, tous les jours.**

- **Un accueil pour tous les jours** : LiveSetup ne s'ouvre plus sur la configuration. Un grand bouton « Lancer mon live », un état clair (« Tout est prêt »), et quatre raccourcis : Mon look, Mes comptes, Mon matériel, Aide.
- **Plus de clé Twitch à copier** : connecte ton compte, LiveSetup récupère ta clé, la chiffre et la garde à jour. Si tu en changes sur Twitch, le prochain live la reprend. Coller sa propre clé reste possible.
- **Titre et catégorie depuis l'accueil** : ils partent tout de suite sur Twitch, avec une recherche de catégorie.
- **Un parcours plus logique, une seule fois** : plateforme, comptes, look, vérification. Les réglages fins du look sont rangés dans « Personnaliser ».
- **Ce qui manque se répare d'un bouton** : compte à reconnecter, micro ou webcam débranchés, LIVE Studio absent, module vertical manquant… Une phrase, un bouton.
- **OBS se met à jour tout seul** : tu changes ton look ou ton micro, tu cliques sur « Lancer mon live », et OBS reçoit tes changements avant de démarrer.
- **Vérification complète avant chaque live** : connexion, clé, scènes, micro et caméra. Les points à régler s'affichent avant « Passer en direct ».
- **Le Streamdeck s'ouvre dès que tu es en live** : il prévient si ton micro est coupé et propose d'afficher ton jeu quand tes viewers voient encore l'écran d'attente. Si tu rouvres LiveSetup pendant un live, il s'ouvre directement.
- **« Aide » remplace le Guide** : vérifier sa config, les pannes courantes, les essais dans OBS, les scènes automatiques et le retour en arrière au même endroit.
- **Une seule fenêtre pour connecter Twitch**, partout dans l'application.

**Tu avais déjà lié Twitch ?** L'accueil te demande une autorisation de plus, une seule fois, pour la clé et le titre. Rien ne s'arrête si tu ne le fais pas.

## v1.7.0 — 2026-12-27

- **« Lancer mon live »** : un seul bouton, dès l'accueil. LiveSetup ouvre OBS, affiche ton écran d'attente, branche Twitch et TikTok, vérifie ton micro et ta caméra. Il te reste à cliquer sur « Passer en direct » : rien n'est diffusé avant.
- **TikTok sans clé, par défaut** : ton live passe par TikTok LIVE Studio, l'application officielle. Tu t'y connectes une fois, il n'y a plus de clé à copier. LiveSetup repère tout seul son installation.
- **TikTok guidé, un geste par écran** : Twitch part d'abord, puis « Ajouter TikTok ». LiveSetup ouvre TikTok LIVE Studio et une fenêtre avec ton image verticale, à ajouter en 3 clics, une seule fois. Plus besoin de la caméra virtuelle d'OBS, que TikTok bloque sur les comptes récents.
- **1 000 abonnés demandés par TikTok** : LiveSetup pose la question dès l'étape 1 et le dit clairement, au lieu de te laisser tout configurer pour rien.
- **Le lancement s'ouvre tout seul** : une fois OBS prêt, tu arrives sur « Passer en direct ». Les autres boutons sont rangés dans « Plus d'options ».
- **Corrigé : le live Twitch ne démarrait pas** avec « Twitch + TikTok » sans clé (« Le démarrage de la sortie a échoué »). La caméra TikTok, allumée avant le live, empêchait OBS de préparer sa vidéo.
- **Corrigé : OBS restait ouvert en arrière-plan** après sa fermeture, parfois près de deux minutes. Rouvert trop vite, il n'affichait plus aucun overlay.
- **Clé TikTok reconnue toute seule** : si tu préfères ta clé, clique sur les deux boutons « Copier » de la page TikTok. LiveSetup la reconnaît, la chiffre, l'envoie à OBS et revient devant ton navigateur. Rien à coller.
- **« Choisir pour moi »** : depuis l'étape 1, va directement au lancement avec un look, un micro et une caméra déjà choisis.
- **Écran final plus court** : il ne montre que ce qui reste vraiment à faire.
- **Nouvelle ouverture** : le logo se construit dans la lumière, puis rejoint l'en-tête pendant que l'application se met en place. Elle démarre dès l'ouverture de la fenêtre, et un clic la passe.
- **Application plus rapide** : ton matériel est lu pendant l'ouverture, les écrans s'affichent sans clignoter et les aperçus de l'étape 2 se chargent un par un.

## v1.6.0 — 2026-12-27

- **TikTok vertical automatique** : avec « Twitch + TikTok », les scènes 9:16 (fond, jeu, webcam, chat, alertes) sont créées dans le module vertical d'OBS et reliées aux scènes 16:9. Plus aucune source à ajouter ni panneau à placer. Tes propres scènes verticales sont gardées.
- **Un seul bouton pour les deux lives** : « Démarrer le live » du Streamdeck lance Twitch et TikTok. Si TikTok s'arrête, un bouton le relance sans toucher à Twitch.
- **Moins de 1 000 abonnés sur TikTok ?** Choisis « TikTok LIVE Studio » à l'étape 1 : LiveSetup vérifie qu'il est installé, lui envoie ton image par la caméra virtuelle d'OBS et l'ouvre. Il te reste 2 gestes, dessinés à l'écran. TikTok bloque la caméra virtuelle des nouveaux comptes : une solution de secours est prévue pour « TikTok seul ».
- **Clé TikTok en un clic** : un bouton ouvre la page de TikTok où copier l'URL du serveur et la clé de stream. « Nouvelle clé pour ce live » la rouvre avant chaque live.
- **Couper la caméra** : une touche du Streamdeck (et F9) retire ta caméra et son cadre dans toutes les scènes, sur Twitch comme sur TikTok. Un deuxième appui les remet. Elle remplace « Pause / Reprendre » ; si tu avais choisi une autre touche que F9, elle est gardée. La scène Pause reste sur F4.
- **Alertes 9:16 sous la webcam** : elles ne passent plus devant ton visage, dans les 5 looks.
- **Alertes de dons** : connecte StreamElements ou Streamlabs à l'étape 4. LiveSetup ouvre la bonne page, reconnaît le jeton que tu copies et le chiffre. Les dons s'affichent avec ton look. Coller un lien d'alertes reste possible en Mode Avancé.
- **Signature Windows prête** : la publication sait signer les programmes et l'installateur, dès qu'un certificat est en place ([docs/SIGNING.md](docs/SIGNING.md)).

## v1.5.0 — 2026-12-26

- **Nouveau look « Girly »** : l'overlay officiel de [agnesss28](https://www.twitch.tv/agnesss28), un univers tout en pastel, en 16:9 et en 9:16, entièrement en français. Onze chatons animés : un par écran et par type d'alerte. Pattes en relief, oreilles de chat sur les cadres, titres « bulle ». Tes couleurs s'appliquent partout, et 4 ambiances sont prêtes (Bonbon, Lavande, Pêche, Menthe).
- **Transition « Paw Stamp & Bloom »** : une grosse patte tamponne l'écran, s'ouvre en fleur pastel pendant que la scène change, puis se referme. À voir avec « Tester la transition ».
- **Cadre webcam aux oreilles de chat** : l'image de la webcam est découpée à la forme du cadre. Le chaton gamer « En direct » se pose dans un coin, et se retire dans « Plus d'options ».
- **Deux pauses au choix** (look Girly) : chaton endormi pour « Petite pause », ou chaton caché dans son carton pour « Je reviens ».
- **Alerte « Nouveau don »** : tous les looks savent l'afficher. Twitch ne signale pas les dons (Streamlabs, StreamElements, PayPal…) : en live, elle se déclenche depuis un outil externe.
- **En jeu de tir**, ce look garde minimap, killfeed et munitions visibles.

## v1.4.0 — 2026-12-24

- **Ton chat Twitch dans OBS** : « Préparer et lancer mon OBS » ajoute une fenêtre « Chat Twitch » à droite d'OBS, pour lire et répondre sans changer d'écran. Tes viewers ne la voient pas. Tu peux la déplacer ou la fermer, et la désactiver à l'étape 3. Tes autres fenêtres ne bougent pas.
- **Nouveau look « Team NGP »** : l'overlay officiel de la team, en 16:9 et en 9:16. Coups de pinceau en diagonale, dégradé bleu, violet et rose toujours en mouvement, logo NGP en relief et mascotte animée sur les écrans Lancement et Fin. Tout est en français. Tes couleurs s'appliquent partout, et 4 ambiances sont prêtes.
- **Transition « NGP Brush Slash »** : des lames de néon et trois vagues de peinture, le logo qui s'écrase au centre au moment exact où la scène change, puis l'écran tranché en deux qui s'ouvre sur la scène suivante. À voir avec « Tester la transition ».
- **Cadre webcam néon** : angles rouges et bleus, mot NGP au centre, flammes animées dans les coins. L'image de la webcam est découpée à la forme du cadre.
- **Plaque du pseudo** : la mascotte déborde de la plaque ; ton pseudo et ton lien Twitch s'affichent toujours en entier.
- **Alertes Team NGP** : couronne, diamant, éclair, cadeau ou logo selon l'événement ; la mascotte surgit pendant les raids.
- **Derniers événements** : les scènes Pause et Discussion de ce look affichent tes dernières alertes, dès qu'il y en a.
- **Prochain live** : avec ce look, écris « Merci d'être passé / Demain à 21 h » dans le texte de fin, et ton prochain rendez-vous s'affiche dans son propre bloc.
- **En jeu de tir**, comme Black and White, ce look garde minimap, killfeed et munitions visibles.

## v1.3.0 — 2026-12-24

- **Ta connexion se teste toute seule** : dès que ton compte ou ta clé Twitch est en place, LiveSetup mesure ton envoi en quelques secondes, sans te bloquer, puis règle la qualité dans OBS (débit, 1080p ou 720p, 60 ou 30 FPS) selon ta connexion et ta carte graphique. Si OBS est ouvert, le réglage est posé au prochain « Préparer et lancer mon OBS ». Le test ne se lance jamais pendant un live, et ne monte jamais au-dessus de ton style.
- **Le Mode Live devient le Streamdeck** : de vraies touches carrées avec un voyant, pour le live, le micro, la pause, le délai et chaque scène.
- **4 étapes allégées** : l'essentiel d'abord, le reste dans « Plus d'options » et « Mode Avancé ». Aucune fonction n'a disparu. « Préparer et lancer mon OBS » reste toujours visible en bas de l'étape 4.
- **Animations** : passage d'une étape à l'autre, touches et cartes qui s'enfoncent, coches qui se dessinent. Elles respectent le réglage Windows « réduire les animations ».
- **Écrans 1440p** : l'interface grandit d'un cran.
- **Aperçu dans l'ordre du live** : avant le live, jeu, Just Chatting, pause, fin, webcam.
- **HOLO VIP en français** : la scène Just Chatting affiche « On papote », et « Starting soon » devient « Avant le live » sur les écrans qui le montraient. Clique sur « Préparer et lancer mon OBS » pour mettre OBS à jour.

## v1.2.0 — 2026-12-24

- **Ton vrai nombre de followers à l'écran** : la barre d'objectif affiche le total de ta chaîne Twitch dès l'ouverture d'OBS, dans toutes les scènes, et suit chaque nouveau follow. Avant, elle pouvait rester à 0.
- **Barre d'objectif dans les 3 looks** : HOLO VIP a maintenant la sienne.
- **Connexion Twitch dès le premier lancement** : plus de pseudo à taper. Tu te connectes avec Twitch, et LiveSetup récupère ton pseudo, ta photo, ta chaîne et tes followers. À l'étape 2, « reprendre celui de Twitch » remplace un pseudo déjà choisi. Pas de compte Twitch ? Un lien permet de continuer sans.
- **Ton compte Twitch dans « Mon espace »** : lie-le en un clic (tu acceptes sur le site de Twitch). Ta chaîne, ton chat, tes alertes de follow et ton nombre de followers se règlent ensemble. Tu peux aussi reprendre ta photo Twitch, ou délier le compte.
- **TikTok a son propre nombre** : sur un live TikTok (vertical), la barre affiche tes followers TikTok, jamais ceux de Twitch. TikTok ne laisse pas LiveSetup lire ce nombre : tu le saisis à l'étape 2 et tu le changes pendant le live dans le Mode Live.
- **« Abonnés » devient « Subs »**, dans l'objectif et dans les alertes. L'objectif « Libre » disparaît : il repasse sur les followers.

## v1.1.1 — 2026-12-23

- **Nouveau logo** : dans l'appli, l'icône Windows, l'installateur et près de l'horloge, où une pastille indique toujours l'état d'OBS.
- **Ouverture animée** : le logo se construit sous tes yeux (le « L », l'anneau de lumière, le triangle), puis LiveSetup te salue. Un clic ou une touche la passe. Elle respecte le réglage Windows « réduire les animations ».

## v1.1.0 — 2026-12-23

### Raccourcis du Mode Live

- **Une touche par scène** : F1 Starting Soon, F2 Jeu, F3 Just Chatting, F4 Pause, F5 Fin du live, en plus de F9 (Pause / Reprendre) et F10 (micro). Le changement passe par la transition de ton look.
- **N'importe quelle touche** : pavé numérique seul (même Verr Num éteint), F13 à F24, touches multimédia, Inser, Début, boutons latéraux de la souris, combinaisons… Une lettre seule donne un avertissement, plus un refus.
- **Touches macro** : les touches G des claviers Corsair et les touches en plus d'autres marques sont captées directement quand le clavier les envoie au PC (confirmé sur un Corsair K95 RGB Platinum, sans iCUE). Sinon, LiveSetup explique comment passer par F13 à F18 dans iCUE.
- **Capture plus claire** : « Appuie sur une touche… », Échap pour annuler, doublon proposé à la réassignation, bouton × pour effacer, « Réinitialiser par défaut ».
- **Touche réservée ou partagée avec le jeu**, au choix. Et quand OBS est fermé, toutes tes touches gardent leur rôle habituel : F5 actualise toujours ta page.

### Trois nouveaux looks

- **Nouveau look « Black and White »**, à la place de FPS Tryhard : noir et blanc radical, encre arrachée au pinceau, titres larges, contours biseautés, chat à étiquettes blanches. En 16:9 et en 9:16. Une couleur peut teinter quelques détails.
- **Transition « Ink Slash »** pour ce look : deux coups de pinceau, puis une lame blanche en diagonale. **Alertes peintes** : un coup de pinceau blanc, ton viewer en noir dessus.
- Tu utilisais FPS Tryhard ? LiveSetup passe tout seul à Black and White et garde tes couleurs et tes textes. Clique sur « couleurs du look » pour le noir et blanc d'origine.
- **Nouveau look « Relax Deluxe »**, à la place de 3D Studio : nuit bleutée, grande courbe lumineuse, titres sur deux lignes et 4 ambiances de couleurs (Electric Cyan, Sunset Amber, Neon Berry, Mint Pulse). En 16:9 et en 9:16.
- **Alertes en blocs de pixels**, avec 5 effets au choix : Bloom, Color Split, CRT, VHS Slice et Ghost Rift.
- Tu utilisais 3D Studio ? LiveSetup passe tout seul à Relax Deluxe et garde tes couleurs et tes textes.
- **Nouveau look « HOLO VIP »**, à la place d'Éclipse : relief topographique balayé par une lumière iridescente, anneau de chrome liquide en 3D, grands titres contour et plein, blocs blancs biseautés. En 16:9 et en 9:16.
- **Transition « Holo Wave »** pour ce look : une vague de chrome liquide suit le relief, recouvre l'écran de courbes de niveau, puis découvre la scène suivante.
- **Ta propre boucle vidéo** peut remplacer l'anneau : `holo-loop.webm` ou `holo-loop.mp4` dans le dossier des overlays.
- Tu utilisais Éclipse ? LiveSetup passe tout seul à HOLO VIP et garde tes couleurs. Clique sur « couleurs du look » pour prendre les siennes.

### Pour tous les looks

- **Transition animée entre les scènes**, propre à chaque look. Avec Relax Deluxe, des rubans néon balayent l'écran et cachent le changement de scène. LiveSetup la fabrique sur ton PC à tes couleurs et la règle tout seul dans OBS. « Tester la transition » la montre à l'étape 2.
- **Vrais logos des réseaux** (Twitch, YouTube, TikTok, Kick, X, Instagram, Discord), dans tous les looks.
- **Barre d'objectif** : followers (le vrai total, une fois Twitch connecté), abonnés ou objectif libre.
- **Aperçus plus parlants** : une vraie image de jeu remplace le décor dessiné, dans l'étape 2 et la galerie.
- **En FPS**, webcam, bandeau, chat, alertes et barre d'objectif laissent toujours voir minimap, killfeed et munitions.
- **Chat et webcam de HOLO VIP** : le dernier message ressort dans un bloc blanc ; barre avec ton pseudo sous l'image, caméra découpée à la forme exacte du cadre.
- **Webcam** : dans Let's Play et Just Chatting, le bandeau ne recouvre plus le bas du cadre.
- **Plus léger** : Three.js et les scripts Blender ont disparu.

**Tu as déjà LiveSetup ?** Clique sur « Vérifier les mises à jour » (à partir de la v1.0.1) ou installe cette version par-dessus. Clique ensuite sur « Préparer et lancer mon OBS » (étape 4) pour recevoir les nouveaux looks et leurs transitions dans OBS.

## v1.0.1 — 2026-12-22

- **Chat corrigé** : si tu avais écrit ton pseudo sans ajouter Twitch dans tes réseaux, le chat et les alertes restaient vides, sans explication. Ton pseudo sert maintenant de chaîne Twitch, et tu peux la changer aux étapes 2 et 4.
- **Un chat vide ne ressemble plus à une panne** : dans OBS, il affiche quelques secondes « Chat connecté », « Chaîne introuvable » ou « connexion impossible ».
- **« Tester mon chat »** (étape 4) : ton vrai chat s'affiche dans LiveSetup avant le live.
- **Alertes de follow**, avec leur son. Twitch demande une autorisation : tout se passe à l'étape 4.
- **« Vérifier les mises à jour »**, en bas de la fenêtre : LiveSetup compare sa version avec GitHub, puis télécharge, vérifie et installe la nouvelle si tu acceptes.
- **Son des alertes** : il est réveillé si le navigateur d'OBS l'avait mis en pause.

**Tu as déjà LiveSetup ?** Installe cette version par-dessus, puis clique sur « Préparer et lancer mon OBS » (étape 4) : c'est ce qui met à jour le chat et les alertes dans OBS.

## v1.0.0 — 2026-12-22

Première version publique.

- **Configuration d'OBS en 4 étapes** : destination (Twitch, TikTok ou les deux), look, matériel, lancement. Ton OBS est sauvegardé avant chaque changement et se restaure en 1 clic.
- **3 looks animés** : 3D Studio, Éclipse et FPS Tryhard, en 16:9 et en 9:16, avec chat et alertes Twitch sans compte à connecter.
- **Matériel détecté** : carte graphique, micro, son, webcam, écran. Musique retirée de la rediffusion Twitch en option.
- **Mode Live** : live, micro, pause, scènes, santé du stream et délai anti stream-hack.
- **Guide de lancement** avec « Tester ma config » et dépannage.
- **Mon espace** : nom, photo, mode Jour ou Nuit, réinitialisation d'OBS ou de LiveSetup.
- **En option** : Dual-Preview 16:9 + 9:16, scènes automatiques, multistream.
- **Installateur Windows** sans droit administrateur, avec raccourci Bureau, ou version portable en `.zip`. Empreintes dans `SHA256SUMS.txt`.

À savoir :

- Testé avec OBS Studio 33.0.3. Minimum : OBS 30, Windows 10.
- Les fichiers ne sont pas signés : Windows SmartScreen affiche un avertissement au premier lancement.

## Journal de développement de la v1.0.0

### Préparation de la publication

- **Installateur** (`LiveSetup-Setup.exe`) : installé dans `%LOCALAPPDATA%\Programs\LiveSetup`, séparé des données. Une mise à jour ferme les programmes de fond, puis les relance ; elle attend la fin d'un multistream.
- **Garde-fou** : « Réinitialiser LiveSetup » refuse d'agir si le programme est rangé dans son propre dossier de données, qu'il effacerait avec lui.
- **Programmes publiés sans chemin personnel** : ils contenaient le nom du compte Windows qui les avait compilés.
- **`livesetup-cli report`** : rapport de support sans clé, adresse ni nom Windows.
- **Icône** nette à toutes les tailles ; licences des bibliothèques livrées avec le programme.
### Espace Utilisateur

- **Mon espace**, ouvert par l'avatar de l'en-tête : nom affiché (celui du stream, ou un autre) et photo, gardés sur ton PC.
- **Photo** PNG, JPG ou WEBP jusqu'à 20 Mo : recadrée en 256 × 256, allégée, position et autres infos cachées retirées. Sans photo : tes initiales.
- **Mode Jour** sur toutes les vues, ouvert en cercle depuis le bouton. La Nuit reste le thème d'origine.
- **Démarrage sans éclair** : la fenêtre apparaît une fois la page dessinée, dans le bon thème.
- **Réinitialisation** d'OBS (récupérable depuis l'Historique), de LiveSetup (définitive) ou des deux, avec résumé exact et confirmation.
- Commandes et types : `docs/commands.d.ts`.

### Accueil et aperçu webcam

- **Correction** : l'aperçu de la webcam restait noir à l'étape 3 (caméra allumée, vidéo jamais lancée). Le guide ne coche plus la webcam que si une image défile.
- Message clair si la webcam envoie une image noire (cache fermé) ou aucune image.
- **Premier lancement** : LiveSetup demande ton pseudo Twitch, qui sert au look, au chat et aux alertes. « Plus tard » est possible.
- **Lancements suivants** : animation « Ravi de te revoir », passée d'un clic ou d'une touche.

### Guide de lancement, sécurité, Discord

Failles, correctifs et risques restants : `docs/SECURITY_AUDIT.md`. Recette complète : `docs/E2E_CHECKLIST.md`.

- **Guide de lancement** en 5 étapes (cible, look, son et caméra, OBS et clé, lancement), progression enregistrée, points cochés tout seuls, dépannage et **« Tester ma config »**.
- **Bouton Discord** dans le pied de page.
- **Scènes automatiques** : ton choix de scène n'est plus jamais remplacé. Pause et reprise depuis l'app ou l'icône, état toujours exact.
- ⚠️ **Just Chatting** : ouvrir un navigateur n'affiche plus ton écran à l'antenne. La scène « Réaction écran » se choisit à la main.
- **Délai** réglable même quand OBS est fermé.
- **Clés** : envoyées à OBS sans le relancer ; copie effacée du presse-papiers après 60 s.
- **Test du micro** fidèle à ce qu'OBS reçoit.
- **Sécurité** : API du relais protégée, sauvegardes de scènes chiffrées, installeur verrouillé pendant sa vérification, CSP sur les overlays.

### Scène Just Chatting, look Éclipse, délai anti stream-hack

- **Scène « Just Chatting »** dans les 4 styles, en 16:9 et 9:16 : grande caméra et écran visibles ensemble, décor propre à chaque look. Elle apparaît dans le Mode Live et dans l'aperçu de l'étape 2.
- **Capture d'écran continue** à la place de la capture de jeu (`monitor_capture`, méthode Windows Graphics Capture) : Alt+Tab et retour au bureau restent visibles. ⚠️ Tout ce qui s'affiche sur cet écran passe donc en live, notifications comprises.
- **Caméra sans débordement** : groupe OBS par scène, recadré au pixel près puis découpé par un masque à la forme du cadre. Même calcul dans l'aperçu (`cam-shape.js`) et dans OBS (`camframe.rs`).
- **Look « Éclipse »** à la place de « Liquid Glass » (retiré) : la lune glisse devant le soleil pendant le compte à rebours, la totalité tombe à zéro. Un ancien choix « Liquid Glass » devient « Éclipse ».
- **Délai (Anti Stream-Hack)** dans le Mode Live : Off, 5, 15, 30, 45 ou 60 s (délai natif d'OBS). En plein live, LiveSetup affiche « Appliqué au prochain lancement » et propose de redémarrer le flux.

### Audit complet et corrections

Détail, causes et contrôles : `docs/AUDIT_V1.md`.

- **Configuration OBS** : relancer une préparation n'efface plus la clé ni les réglages d'encodeur ; une restauration interrompue reprend sans rien supprimer ; OBS n'est jamais fermé pendant un live ou un enregistrement ; aucune clé n'est envoyée hors du profil LiveSetup.
- **Sécurité** : clés chiffrées aussi dans les sauvegardes (anciennes comprises) ; liens collés vérifiés strictement.
- **Mode Live** : un clic ne déclenche plus l'action plusieurs fois après réouverture ; plus aucun relevé fenêtre masquée.
- **Arrière-plan** : scène appliquée même si le jeu démarre avant OBS ; reconnexion après mot de passe refusé ; journal borné ; touche occupée réessayée.
- **Multistream** : une coupure Internet n'accuse plus la clé ; le test de clé ne baisse plus la qualité ; envois figés détectés ; `livesetup-relay.exe` ajouté à l'archive.
- **Interface** : aperçu identique à la scène injectée pour chaque style ; aperçus libérés en quittant l'étape Look ; appareil débranché conservé ; réglages abîmés réparés ; bouton de réparation sur les erreurs ; textes simplifiés.
### Overlays « studio » — partie 4 : intégration (2026-12-22)

- **Contrat v2 branché de bout en bout** : `configure` et `setSafeZones` sont acceptés par le bus et par obs-websocket (`setPaused` reste réservé aux aperçus). Un test garde la liste Rust alignée sur `overlay-api.js`.
- **Bouton « Afficher les zones sûres »** dans « Tester dans OBS » ; les zones ne s'affichent que sur les sources plein cadre.
- Descriptions des looks mises à jour (étape 2) ; vignettes sur les nouveaux écrans.
- **Checklist de recette** : `docs/QA_OVERLAYS.md`.
- **Corrigé (constaté dans OBS 33)** : par obs-websocket, les commandes à argument simple (`setSafeZones(true)`, `setCountdown(300)`) arrivaient vides. obs-browser ne garde que les tableaux d'objets ; les arguments partent maintenant aussi en texte JSON (`argsJson`).

### Overlays « studio » — partie 3 : 3D Studio (2026-12-22)

- **Écrans éditoriaux** Starting Soon, Pause et Fin : texte sur les colonnes 1-6, plateau 3D sur 7-12 ; en 9:16, plateau en haut et texte dessous, dans les zones sûres TikTok.
- **Emblème Three.js calé sur le plateau HTML**, avec ombre de contact, sol et halo qui suivent sa position. Le mode « réduire les animations » est respecté.
- **Cadre webcam** : coins pleins (la vidéo ne dépasse plus du biseau arrondi), statut du micro.
- **`blender/render_3d_assets.py`** : export .glb headless, passes RGBA 16 bits avec caches alpha pour chaque écran, boucle WebM alpha, manifeste. Détails : `docs/OVERLAYS_V2_PART3.md`.

### Overlays « studio » — partie 2 : FPS Tryhard (2026-12-22)

- **Nouveaux écrans** : Match Briefing (Starting Soon), Tech Pause (Pause), Post-Match Summary (Fin). Mise en page propre en 16:9 et en 9:16, carte de données à valeurs réelles uniquement.
- **Repères de calibrage** : règles graduées en px de référence, croix de repérage, filigrane détouré. Le radar et le laser en boucle sont supprimés.
- **Webcam compacte** : filet 1 px, crochets, biseaux pleins, **statut du micro** (`setState({ mic })`), envoyé par le daemon (relevé toutes les 3 s, rappel toutes les 20 s) et par le Mode Live.
- **Bandeau ultra-fin** hors jeu ; plaque compacte sous la webcam en jeu, pour ne jamais couvrir minimap, killfeed, score ni munitions.
- **Glitch borné à 160 ms**, uniquement sur les transitions et les alertes ; coupé si « réduire les animations » est actif.
- Fond vertical tactique. Look retiré depuis.

### Overlays « studio » — partie 1 (en cours, 2026-12-22)

- **Design system commun** (`_base/base.css`) : unité de référence 1080p (`--u`, 1rem = 10 px sur les écrans plein cadre), grille 12 colonnes / gouttière 24, marges sûres, échelle typographique, micro-labels, chiffres tabulaires, courbes d'animation mesurées.
- **Contrat `LiveSetupOverlay` v2** : `config`, `setState('starting'|'live'|'pause'|'ending'|'webcam')`, `configure`, `setSafeZones`, boucle `loop()` partagée (dt borné, arrêt quand la source est masquée), `motion.reduced`. `setTheme`, `setCountdown`, `triggerAlert` inchangés.
- **Liquid Glass refait** :
  - mise en page éditoriale dessinée séparément en 16:9 et en 9:16 (zones TikTok respectées) ;
  - dalle de verre réfractive pour le compte à rebours, avec séparateur fin et unités alignées ;
  - îlot d'état en tête, caustiques douces et grain de film anti-banding ;
  - cadre webcam squircle à double liseré ;
  - pastille d'état dans le bandeau, chat et alertes sur ressort.
- **Galerie des looks** (étape 2 → « Voir les looks en grand ») : 3 looks × 7 scènes, 16:9 / 9:16, alertes, compte à rebours, états et zones sûres, aux tailles exactes d'OBS.

Détails : `docs/OVERLAYS.md`.

### Première version 1.0

### Nouveau (partie 2)
- **Mode Live** (bouton « Mode Live » en haut, écran final, ou menu de l'icône près de l'horloge) :
  - grands boutons Démarrer / Arrêter le live (arrêt confirmé), Micro, Pause / Reprendre ;
  - une touche par scène, la scène à l'antenne en vert ;
  - voyant de santé : bonne santé, connexion instable, encodage surchargé ou PC surchargé, avec un conseil simple, la durée du live et le débit envoyé.
- **Raccourcis globaux** (même en plein jeu) : F9 = Pause / Reprendre, F10 = couper / rétablir le micro. Changeables en 1 clic (« Appuie sur une touche… »), désactivables. Une touche déjà prise par une autre application est signalée.
- **Test de connexion en 5 s** (étape 4, sans rien diffuser) : LiveSetup règle le débit d'OBS sur 6, 4,5, 3,5 ou 2,5 Mb/s selon ta connexion, sans jamais dépasser celui du style. La pastille « Ça passe » s'appuie désormais sur cette mesure réelle.
- Les raccourcis voyagent dans le fichier `.livesetup` (un fichier sans raccourcis garde les tiens).

Voir `docs/V1_PART2.md` (plan de test et points 🔶).

### Nouveau (partie 1)
- **Tes Alertes & Chatbox** (étape 4) :
  - **Automatique :** lié à ta chaîne Twitch, avec « Tester une alerte » et « Copier le lien ».
  - **Mes liens (StreamElements / Streamlabs / chat Twitch) :** vérification immédiate des liens, stockage chiffré, guide « Où trouver mon lien ? ».
- **Rediffusion Twitch sans musique** (étape 3) :
  - piste VOD Twitch activée, et la source Musique est retirée de la piste 2 ;
  - une source Musique (Spotify) est ajoutée si le style n'en a pas.
- **Partager / Importer ma config** (`.livesetup`) : style, look, couleurs et scènes, sans aucune clé, lien privé ni identifiant matériel. Les fichiers suspects sont refusés.
- **Choix de l'écran capturé** quand il y a plusieurs écrans : la capture et la taille de l'image suivent l'écran choisi.

### Amélioré
- « Utiliser ItsLorz » : ton pseudo devient ta chaîne Twitch en 1 clic, sans doublon de saisie.
- Étape 1 sans jargon (anti-bruit, « depuis ton téléphone »).
- Étape 4 : Mode Avancé replié par défaut, rien n'est coupé par la barre du bas.

Voir `docs/V1_PART1.md` (plan de test et points 🔶).
## v0.6.0 (en cours) — 2026-12-22 · Parcours « Débutant Zéro-Stress »

### Nouveau
- **4 étapes guidées** : Destination (Twitch / TikTok / Twitch + TikTok, avec pastille de faisabilité) → Look → Matériel (test micro + webcam : barre de niveau et aperçu) → Lancement (checklist Prêt / À faire, clés masquées avec « Où trouver ma clé ? » et « Tester », bouton unique « Préparer et lancer mon OBS », « Revenir à mon ancien OBS »).
- **Machine à états** `destination.rs` : `twitch_only`, `tiktok_only`, `simulcast_guided`, `fallback_safe` (feux selon le GPU, la VRAM, le débit d'envoi et la version d'OBS ; bascule en 1 clic vers une seule plateforme).
- **Table de traduction du pré-vol** : chaque vérification devient une phrase simple avec un bouton d'action ; le détail technique est replié sous « Que s'est-il passé ? ».
- **Installation guidée du module vertical** (Aitum Vertical 1.6.9 officiel) : téléchargement, contrôle de la taille et du SHA-256, fermeture propre d'OBS, installeur, re-détection, avec barre de progression.
- **Clés branchées automatiquement dans OBS** : Twitch (service natif) ; TikTok seul (serveur personnalisé) ; Twitch + TikTok (dock vertical, avec boutons de copie en repli).
- **Mode Avancé** replié : récapitulatif technique, pré-vol brut, Scènes automatiques, Multistream & Dual-Preview, Historique.

### Corrigé
- **Aperçus noirs ou rognés à l'étape 2** :
  - les vignettes passent en rendu léger, mis en pause, une seule animée au survol ;
  - repli CSS si le contexte WebGL est perdu, et libération des contextes ;
  - l'aperçu 16:9 / 9:16 tient entièrement à l'écran (1200×840 et 1080p).
- **Ré-injection** : la scène « Vertical Scene » du dock Aitum et ses `canvases` sont conservés (avant, une nouvelle configuration les effaçait).

Voir `docs/BEGINNER_FLOW.md` (plan de test et points 🔶 à vérifier).
## v0.5.0 — 2026-12-21

### Nouveau
- **Dual-Preview 16:9 + 9:16** : détection d'un dock vertical (Aitum Vertical) ; sinon 2e instance « OBS Vertical » (profil + collection 1080×1920 préparés **sans fermer OBS**, snapshot avant écriture, lanceur OBS Vertical.cmd, garde-fou VRAM/NVENC, rétablissement de la sélection principale dans user.ini). L'UI distingue ce qui est automatisé de ce qui reste manuel (ancrage du dock).
- **Synchronisation des overlays entre instances** : bus local du daemon (ws://127.0.0.1:4466, lecture seule pour les pages, publication à jeton) en plus d'obs-websocket ; même id d'appel, doublons ignorés par les pages.
- **Multistream Engine** (livesetup-multistream, livesetup-relay.exe) : relais MediaMTX local ou VPS (un seul encodage), connecteur Restream (service natif d'OBS), pont obs-multi-rtmp (détection, chargement constaté dans le journal d'OBS, guide). Reconnexion automatique avec backoff, détection « clé refusée ? », métriques par cible, statut dans la zone de notification.
- **Pré-vol** : upload nécessaire selon le mode, 16:9 + 9:16 en parallèle, ports locaux, VRAM, binaires ; « Tester la connexion » (sans publier) et test de débit Twitch (`?bandwidthtest=true`).
- **UI** : pastille « Multistream » en en-tête et carte à l'écran final : tiroir avec indicateur Dual-Preview, sélecteur de mode, gestion des cibles et badges de santé ; menu du daemon « Multistream & Dual-Preview… ».

### Sécurité
- Clés de stream, clé Restream, mot de passe de publication VPS et sauvegarde du service OBS chiffrés (DPAPI) ; multistream.toml ne contient aucune clé ; clés masquées dans les erreurs ffmpeg ; fichiers VPS générés sans clé.

### Aitum Vertical (mode dock)
- « Préparer le 9:16 » avec Aitum Vertical installé et OBS ouvert : les overlays 9:16 sont créés comme sources « 9:16 · … » dans la scène « LiveSetup · Overlays 9:16 » (obs-websocket), à ajouter au dock Vertical (Vertical Sources → + → Navigateur web → « 9:16 · … ») ; positions données dans le guide. **Testé dans OBS 33.0.3** : alerte test affichée en même temps en 16:9 et en 9:16.
- Détection alignée sur l'installateur réel du plugin (DLL à plat dans `%ProgramData%\obs-studio\plugins\vertical-canvas\`).
- **Sécurité** : `plugin_config/vertical-canvas` et `plugin_config/obs-multi-rtmp` (qui contiennent des clés de stream) ne sont plus copiés dans les snapshots, et un rollback ne peut plus supprimer la configuration d'un plugin installé après le snapshot.

### Testé dans OBS 33.0.3 (RTX 4060 Ti)
- 9:16 préparé OBS ouvert : global.ini, user.ini et collection 16:9 inchangés. OBS Vertical (`--multi`) : +58 Mo de VRAM, 181 Mo de RAM. Alerte test reçue par l'OBS principal (bus + obs-websocket).
- Sélection : la 2e instance écrit bien la sienne dans user.ini ; si l'OBS principal ferme en dernier, il réécrit la sienne ; si OBS Vertical ferme en dernier, LiveSetup rétablit les 4 clés (copie `user.ini.livesetup-bak`).
- **Limite d'OBS constatée** : ouverte en même temps que l'OBS principal, la 2e instance ne démarre pas ses sources Navigateur (« CEF failed to initialize. Exit code: 24 ») → overlays 9:16 noirs. Ouverte seule, elle fonctionne. LiveSetup le détecte dans le journal d'OBS et recommande Aitum Vertical.

### Corrigé
- Garde VRAM : le budget DXGI ignorait les autres processus (7,2 Go « libres » annoncés pour 3,3 Go réels) ; mesure désormais par le compteur Windows « GPU Adapter Memory », celui du Gestionnaire des tâches.
- livesetup-daemon pouvait refuser de démarrer (`0xC0000139`) : manifeste Common Controls v6 désormais embarqué (requis par le menu de la zone de notification).

## v0.4.0 — 2026-12-21

### Corrigé
- Chat et alertes pouvaient être réduits et décalés dans une scène où leur emplacement n'avait pas les proportions de leur première scène (une source Navigateur n'a qu'une taille) : tailles désormais identiques partout, vérifiées par un test sur tous les presets, formats et thèmes.

- Les alertes de test (boutons de LiveSetup) pouvaient rester affichées comme « dernière alerte » dans le bandeau FPS Tryhard : elles sont désormais marquées `test` et jamais retenues.
- `livesetup-cli inject` restait bloqué jusqu'à la fermeture d'OBS quand sa sortie était lue par un script : OBS et le daemon sont lancés sans hériter des poignées de l'appelant.

### Sécurité
- Sources Navigateur : permissions de page minimales (lecture du statut d'OBS pour les overlays LiveSetup, aucun accès pour un widget tiers) et CSS par défaut d'obs-browser conservé (fond transparent garanti).
- Les appels envoyés aux overlays depuis l'application ou OBS sont limités aux 4 méthodes du contrat.

### Nouveau
- **Thème « 3D Studio »** (remplace Neon Pulse) : rendu Three.js temps réel, matériaux PBR (chrome, métal anodisé, gemme irisée), environnement studio PMREM généré localement, éclairage rim aux couleurs de marque, micro-parallaxe de caméra, bokeh à profondeur de champ simulée, entrée et sortie 3D propres à Starting Soon / Pause / Fin, cadre webcam en biseau métal au pixel près avec centre réellement transparent. 60 i/s sur les écrans plein cadre, 30 i/s pour ce qui reste affiché en jeu. Sans WebGL : décor CSS équivalent, jamais d'écran noir. Les configurations `neon` passent automatiquement sur `studio`.
- **Thème « Liquid Glass »** (remplace Frost Glass) : panneaux de verre qui réfractent réellement le décor animé (filtre SVG par panneau : feTurbulence + feDisplacementMap, carte de lentille calculée au pixel près), compte à rebours en lentille ronde avec aberration chromatique, reflets spéculaires, liseré lumineux tournant, caustiques, mise en page éditoriale, cadre webcam squircle en verre, îlot dynamique dans le bandeau (largeur sur ressort), alertes qui s'ouvrent comme l'îlot, chat en bulles de verre lisibles. Animations à ressort (`linear()` calculé). Les configurations `glass` passent automatiquement sur `liquid`.
- **Thème « FPS Tryhard »** (remplace Arena HUD, thème par défaut du profil FPS Compétitif) : HUD compétitif à découpes angulaires, radar, balayage laser, compte à rebours `T-`, cadre webcam biseauté. **Anti-occlusion** en 16:9 : dans la scène de jeu, webcam, bandeau, chat et alertes laissent libres minimap, killfeed, score, viseur et vie/munitions (zones dessinées dans l'aperçu). Bandeau en plaque de **micro-télémétrie** (durée du live, débit du chat, dernière alerte : uniquement des valeurs réelles). **Micro-glitch** seulement au changement de scène et à l'arrivée d'une alerte, jamais sur la webcam. Les configurations `arena` passent automatiquement sur `tryhard`.
- **Script Blender headless** `scripts/blender/studio_assets.py` : anneaux usinés, gemme chanfreinée, biseau webcam 16:9, caméra et lumières → `.glb` embarqué en base64 (`studio-assets.js`), passes PNG / WebM VP9 alpha en option. Sans asset Blender, la même géométrie est générée en procédural.
- **Contrat commun des overlays** `window.LiveSetupOverlay` (`setState`, `setTheme`, `setCountdown`, `triggerAlert`) branché sur les événements d'OBS (`obsSceneChanged`), sur obs-websocket v5 (vendor obs-browser `emit_event`) et sur l'aperçu de l'application.
- **Aperçu piloté par le contrat** (étape 2) : couleurs appliquées instantanément sans recharger les overlays, boutons « Tester une alerte », « Changer de scène » et « Fin du compte à rebours ».
- **Validé dans OBS 33.0.3** (CEF 150) : transparence réelle, 3D WebGL, réfraction du verre, 60 i/s (rendu < 0,4 ms), alertes pilotées depuis LiveSetup, télémétrie partagée entre sources, aucun message d'erreur dans le journal.
- **Diagnostic OBS en ligne de commande** : `livesetup-cli obs <requête>` (lecture seule, valeurs sensibles masquées), `obs-shot` (image d'une source telle qu'OBS la rend, avec transparence), `obs-overlay`, `obs-scene`, options `--format` et `--theme`.
- **Pilotage dans OBS** : « Envoyer une alerte test » et « Relancer le compte à rebours » sur l'écran final ; Auto-Context transmet le début réel du live aux overlays (durée exacte dans FPS Tryhard).
- Moteur d'overlays multi-fichiers : un thème peut livrer son propre JavaScript, remplacer une page de base (bandeau de Liquid Glass) et embarquer des bibliothèques (Three.js r188, MIT, embarqué : aucun réseau).

## v0.3.0 — 2026-12-21

### Nouveau
- **Textes des écrans modifiables** : en plus des titres, le texte sous le titre de *Starting Soon*, *Pause* et *Fin du live*. Cliquer dans un texte affiche l'écran correspondant dans l'aperçu.
- **Chat et alertes sur toutes les scènes** : nouvelles sources « Chat » et « Alertes » ajoutées à chaque scène, au-dessus de tout, du côté opposé à la webcam. Le chat Twitch est lu en anonyme (aucun compte) avec emotes, badges, `/me`, et respecte la modération. Les alertes couvrent abonnements, réabonnements, abonnements offerts (groupés), raids et bits, avec file d'attente, animation au style du thème et carillon. Option : URL d'un widget StreamElements / Streamlabs, chiffrée DPAPI, jamais dans config.toml ni dans un preset.
- **Format vertical 9:16 (TikTok / Shorts / Reels)** : canvas 1080×1920, webcam en haut, jeu au centre, bandeau puis chat en bas, fond animé du thème, écrans plein cadre adaptés en portrait (zones d'interface TikTok dégagées). Profil et collection séparés (`… (Vertical)`) : la version horizontale reste installée. Aperçu portrait avec repères des zones TikTok.
- **Détection de la webcam branchée** (DirectShow, comme OBS) : identifiant `video_device_id` généré au format exact d'OBS (vérifié avec OBS 33.0.3). Une caméra enregistrée mais débranchée est remplacée par celle qui est branchée, avec un avertissement.

### Modifié
- Le chat et les alertes restent connectés d'une scène à l'autre (pas de redémarrage du navigateur de la source).
- `livesetup-cli overlays` applique la même adaptation que l'injection (chat, alertes, format).

## v0.2.0 — 2026-12-21

### Corrigé
- **L'injection ne créait aucune scène visible.** OBS lit `--profile` / `--collection` dans la page de code ANSI, donc un nom accentué (« Compétitif ») arrivait corrompu et OBS retombait silencieusement sur l'ancien profil. Les noms de profil et de collection sont désormais en ASCII (`LiveSetup - FPS Competitif`). Corrigé et vérifié dans le log d'OBS 33.0.3.
- Réinstaller LiveSetup ne bloque plus la reconfiguration : le marqueur `livesetup.json` du profil suffit à prouver l'origine de la collection.

### Nouveau
- **Nouvelle interface** : assistant en 4 étapes (Style, Look, Matériel, Lancement), progression en direct, écran de fin avec les étapes restantes, historique et restauration en un clic, signature « Développé par Lorzkr ».
- **3 thèmes d'overlays** : *Neon Pulse* (synthwave), *Frost Glass* (verre dépoli), *Arena HUD* (esport). Ils sont animés, 100 % locaux, avec compte à rebours, réseaux en rotation, horloge et égaliseur.
- Aperçu **réel** des overlays dans l'application (mêmes fichiers que ceux d'OBS), dont une vue composite de la scène *Jeu*.
- Option **Auto-Context** : active le serveur obs-websocket local (mot de passe généré si besoin) puis démarre le daemon.
- Vérification post-injection via obs-websocket : profil, collection et scènes chargés, sélection corrigée si nécessaire.
- Panneau Auto-Context : démarrer ou arrêter, lancer avec Windows.
- Packaging GitHub : CI, release sur tag, `scripts/package.ps1`, licence MIT.

## v0.1.0
- Première version : cœur (détection, presets, génération OBS, snapshots), daemon Auto-Context, interface de base, CLI.
