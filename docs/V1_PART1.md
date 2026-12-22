# LiveSetup v1.0, partie 1 : finitions, Alertes & Chatbox, piste VOD, export/import

La partie 2 (Mode Live / mini Stream Deck, raccourcis globaux, santé obs-websocket, test de débit automatique) viendra ensuite.

## 1. Plan d'intégration

| Crate | Fichier | Changement |
|---|---|---|
| core | `src/config.rs` | Champ `vod_safe` (« Exclure ma musique de la rediffusion Twitch ») |
| core | `src/obs/profile.rs` | `ProfileSpec.vod_track` : écrit `SimpleOutput.VodTrackEnabled` (+ `AdvOut.VodTrackEnabled` / `VodTrackIndex=2`) 🔶 |
| core | `src/obs/collection.rs` | `CollectionCtx.vod_safe`. Une source de rôle `music` reçoit `mixers = 253` : piste 1 (live) gardée, piste 2 (VOD) retirée |
| core | `src/inject.rs` | Écran choisi → capture et taille de l'image. Ajout d'une source « Musique » (Spotify) si le style n'en a pas. Contrôles `audio.vod` et `audio.vod.desktop` |
| core | `src/share.rs` (nouveau) | Export/import `.livesetup`, avec filtre anti-secrets (export et import) |
| core | `src/destination.rs` | Traductions de `audio.vod` et `audio.vod.desktop` |
| core | `presets/*.toml` | Descriptions sans jargon (anti-bruit, depuis ton téléphone…) |
| ui | `src/extras.rs` (nouveau) | Commandes `easy_alerts_state`, `easy_overlay_link`, `easy_export_config`, `easy_import_config` |
| ui | `src/easy.rs` | Liens d'aide `se-overlays`, `sl-alertbox`, `sl-chatbox`, `volume-mixer` |
| ui | `ui/extras.js` (nouveau) | Carte « Tes Alertes & Chatbox » ; Partager / Importer ma config |
| ui | `ui/app.js` | « Utiliser ItsLorz » (chaîne Twitch), écran au choix, case VOD |
| ui | `ui/easy.js` | Mode Avancé replié à chaque arrivée ; le point « chat » est renvoyé à la carte dédiée |
| ui | `ui/index.html`, `ui/style.css` | Nouveaux blocs. Le champ « widget » de l'étape 2 est déplacé dans la carte de l'étape 4. Marge basse de l'étape 4 |
| daemon | — | Aucun changement dans cette partie |

## 2. Comportements

- **Pseudo → chaîne Twitch.**
  - À l'étape 2, si aucune chaîne n'est renseignée et que le pseudo est un nom Twitch valide (2 à 25 caractères `A-Z a-z 0-9 _`), un bouton « Utiliser ItsLorz » apparaît.
  - À l'étape 4, la carte Alertes propose le même pré-remplissage.
  - Rien n'est ajouté automatiquement : le pseudo affiché n'est pas toujours le nom de la chaîne.
- **Écran capturé.**
  - Avec 2 écrans ou plus, la carte affiche « Écran 1 / Écran 2 » (de gauche à droite), avec la résolution, les Hz et ★ pour l'écran principal.
  - Le choix est enregistré dans `devices.monitor_id` et sert à la fois à la capture d'écran et à la taille de l'image du stream.
- **Mode Avancé** toujours replié en arrivant sur l'étape 4. 72 px de marge en bas, mesurée : 71 px libres sous le panneau ouvert.
- **Alertes & Chatbox :**
  - **Automatique :**
    - chat et alertes LiveSetup liés à la chaîne Twitch ;
    - « Tester une alerte » : envoyée dans OBS s'il tourne, sinon aperçu local ;
    - « Copier le lien des alertes / du chat » : lien `file:///` de l'overlay généré, disponible après le premier lancement.
  - **Mes liens :**
    - deux champs, « Lien Alertes » et « Lien Chatbox » (vide = automatique), vérifiés pendant la saisie (https, espaces, lien de chat collé dans « alertes », format StreamElements / Streamlabs) ;
    - enregistrés chiffrés (DPAPI), jamais renvoyés à la page ;
    - guide « Où trouver mon lien ? » (StreamElements, Streamlabs, chat Twitch officiel).
- **Piste VOD :**
  - profil OBS : piste VOD Twitch activée (piste 2) ;
  - source Musique : `mixers` 253 (pas sur la piste 2) ;
  - pas de piste VOD pour TikTok seul ni en 9:16.
  - Limite réelle : si Spotify joue sur la même sortie que le jeu, « Audio Bureau » le capte aussi (piste 2 comprise). LiveSetup le signale et ouvre le mélangeur de volume de Windows pour envoyer Spotify sur une autre sortie.
- **Export / import `.livesetup` :**
  - **Export** vers `Documents\LiveSetup\<pseudo>-<style>.livesetup`. Il contient le style, la destination, le look complet (dont pseudo et réseaux publics) et l'option VOD.
  - **Jamais exportés :**
    - clés de stream, serveurs, liens de widgets ;
    - matériel (micro, webcam, écran), calibration, débit.
  - **Filtre anti-secrets :** les adresses avec `?…` sont réduites à leur chemin. Une clé Twitch, un lien rtmp ou un jeton trouvé dans un texte bloque l'export comme l'import.
  - **Import :**
    - garde ton pseudo et tes réseaux si tu en as déjà ;
    - refuse les fichiers inconnus, trop gros, d'une version plus récente, ou contenant un champ inconnu ;
    - ne modifie OBS qu'au prochain « Préparer et lancer ».

## 3. Tests automatiques

103 tests passent (core 77, multistream 20, daemon 5, ui 1). Nouveaux tests :
- `vod_track_only_when_asked`
- `vod_safe_takes_music_out_of_track_2_only`
- `share::*` (5 tests)
- `file_url_escapes_spaces_and_hash`

Vérifié dans une copie isolée (dossier OBS factice) :
- textes de l'étape 1 ;
- bouton « Utiliser ItsLorz » ;
- choix d'écran (2 écrans réels détectés) ;
- case VOD, contrôles `audio.vod` du plan ;
- carte Alertes (test local, validation des liens, enregistrement chiffré) ;
- import (pseudo gardé, clé piégée refusée) ;
- marge de l'étape 4.

## 4. Plan de test sur OBS 33.0.3

Avant de commencer, garde l'Historique à portée : chaque test se défait en 1 clic.

### A. Changement de scène

Le raccourci clavier arrive en partie 2. Ici, on vérifie que les scènes générées répondent bien :
1. Lance « Préparer et lancer mon OBS ».
2. Dans OBS, passe de « Starting Soon » à « Jeu », puis « Pause » et « Fin du live » : les overlays jouent leur sortie puis leur entrée.

### B. Piste VOD sans musique
1. À l'étape 3, coche « Exclure ma musique (Spotify) de la rediffusion Twitch », puis lance.
2. Dans OBS, Paramètres → Sortie : 🔶 « Activer la piste VOD Twitch » doit être cochée (mode simple : piste 2).
3. Mixeur audio → ⚙ → Propriétés audio avancées : « Musique » a la piste 1 cochée et la piste 2 décochée. Micro et Audio Bureau ont les pistes 1 et 2 cochées.
4. Dans le mélangeur de volume de Windows, envoie Spotify sur une autre sortie que le jeu (ex. casque USB).
5. Fais un court live de test (ou un enregistrement en mode avancé avec les pistes 1 et 2), puis écoute la VOD Twitch : pas de musique, voix et jeu présents.

### C. Lien d'alertes personnalisé
1. Étape 4 → « Mes liens » → colle ton lien StreamElements (`…/overlay/…`) dans « Lien Alertes » → message « Lien StreamElements valide ✓ » → Enregistrer.
2. « Préparer et lancer » : dans OBS, la source « Alertes » est une source navigateur avec ton lien (non local). 🔶 Envoie une alerte test depuis StreamElements : elle s'affiche.
3. Repasse en « Automatique » (confirmation), puis relance : la source revient à l'overlay LiveSetup.

### D. Retour arrière en 1 clic
1. Après B ou C, clique sur « Revenir à mon ancien OBS ».
2. OBS est fermé proprement, puis le profil et les scènes d'avant sont restaurés. Le `global.ini` n'est pas touché.

### E. Partager / importer
1. Mode Avancé → « Partager ma config » : le fichier s'ouvre dans l'Explorateur.
2. Ouvre-le dans le Bloc-notes : aucune clé, aucun lien StreamElements/Streamlabs, aucun nom de micro ou de webcam.
3. « Importer une config » avec ce fichier : le look revient à l'identique.

## 5. 🔶 À vérifier en conditions réelles

| Point | Pourquoi |
|---|---|
| Clés `SimpleOutput.VodTrackEnabled` / `AdvOut.VodTrackIndex` | Noms tirés du code d'OBS 30+ et non relevés dans un `basic.ini` 33.0.3. Coche l'option à la main une fois et compare |
| Piste VOD = piste 2 en mode simple | Comportement d'OBS attendu ; n'apparaît qu'avec le service « Twitch » |
| `mixers` 253 pour « Musique » | Masque de pistes OBS (bit 1 = piste 2) ; à confirmer dans les propriétés audio avancées |
| Spotify capté aussi par « Audio Bureau » | Limite d'OBS (la capture du bureau ne peut pas exclure une appli) ; contournement : sortie audio séparée |
| Lien `file:///` copié depuis « Copier le lien » | Fonctionne dans une source navigateur d'OBS (non locale) ; certaines pages peuvent dépendre de l'API OBS |
| Formats de liens StreamElements / Streamlabs | Vérification indicative (`/overlay/`, `alert-box`, `chat-box`, `/widgets/`) : un lien inhabituel reste accepté, avec un avertissement |
| Chat Twitch officiel (`twitch.tv/popout/<chaîne>/chat?popout=`) | Affichage dans une source navigateur d'OBS à confirmer (thème, connexion) |
| `ms-settings:apps-volume` | Ouvre le mélangeur de volume de Windows 11 |
| Dossier Documents redirigé (OneDrive) | L'export utilise le dossier « Documents » réel de Windows (`SHGetKnownFolderPath`) |
