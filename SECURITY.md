# Sécurité

## Ne publie jamais de secret

Dans une issue, une pull request ou une capture d'écran, **ne montre jamais** :

- ta clé de stream (Twitch, TikTok, YouTube, Kick…) ;
- le mot de passe du serveur WebSocket d'OBS ;
- le fichier `twitch-login.dpapi`, s'il existe ;
- ton jeton StreamElements ou Streamlabs, ou une adresse de widget : elle en contient un ;
- les fichiers `service.json`, `basic.ini`, `config.toml`, ou le contenu de `%LOCALAPPDATA%\LiveSetup`.

**Une clé a fuité ?** Régénère-la tout de suite : supprimer le message ne suffit pas.

- Twitch : *Tableau de bord des créateurs → Paramètres → Stream → Réinitialiser*.
- WebSocket d'OBS : *Outils → Paramètres du serveur WebSocket → Générer un mot de passe*.

Pour un bug, utilise plutôt le rapport de LiveSetup : `livesetup-cli report` retire les clés, les adresses, les jetons et ton nom Windows. Relis-le quand même avant de l'envoyer.

## Signaler une faille

**N'ouvre pas d'issue publique.** Utilise le signalement privé de GitHub : onglet [**Security** → *Report a vulnerability*](https://github.com/ItsLorz/LiveSetup/security/advisories/new).

S'il n'est pas disponible, demande un contact privé à Lorzkr sur [Discord](https://discord.gg/p2cSqDW8uQ), sans décrire la faille dans un salon public.

Indique la version de LiveSetup, celle d'OBS, les étapes pour reproduire et ce qu'un attaquant pourrait faire. Avec de fausses clés, bien sûr.

LiveSetup est un projet bénévole : pas de délai garanti ni de récompense, mais les failles passent avant le reste. Merci d'attendre le correctif avant d'en parler publiquement.

## Versions suivies

Seule la [dernière version](https://github.com/ItsLorz/LiveSetup/releases/latest) reçoit des correctifs.

## Vérifier un téléchargement

Télécharge LiveSetup uniquement depuis les [Releases](https://github.com/ItsLorz/LiveSetup/releases) de ce dépôt, puis compare l'empreinte avec `SHA256SUMS.txt` ([comment faire](README.md#vérifier-le-fichier-sha-256)).

Les fichiers ne sont pas encore signés (pas de certificat Authenticode ; la chaîne de signature est prête, voir [docs/SIGNING.md](docs/SIGNING.md)) : l'empreinte prouve que le fichier est bien celui de la Release, pas l'identité de son auteur.

## Ce que LiveSetup protège

Fonctionnement, correctifs passés et risques restants : [docs/SECURITY_AUDIT.md](docs/SECURITY_AUDIT.md).
