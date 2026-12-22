# Contribuer à LiveSetup

Merci ! Pas besoin de savoir coder : un bug bien décrit aide déjà beaucoup.

## Signaler un bug ou proposer une idée

- **Bug** : [ouvre une issue](https://github.com/ItsLorz/LiveSetup/issues/new/choose), le formulaire te guide.
- **Question ou idée** : passe sur [Discord](https://discord.gg/p2cSqDW8uQ).
- **Faille de sécurité** : jamais en public, voir [SECURITY.md](SECURITY.md).

## Proposer du code

1. **Jamais de secret** dans un preset, un test ou une capture : pas de clé de stream, de mot de passe ni de jeton. Dans les tests, utilise des valeurs visiblement fausses (`live_123456_abcdef…`).
2. **Jamais d'écriture dans un vrai OBS** pendant les tests : pointe `LIVESETUP_OBS_CONFIG` et `LIVESETUP_HOME` vers des dossiers temporaires (exemples dans `inject.rs`).
3. **Pas d'API OBS inventée** : un champ non confirmé en conditions réelles est marqué 🔶 dans `docs/OBS_FORMAT_NOTES.md`.
4. **Textes courts et simples**, en français : LiveSetup s'adresse à des débutants.
5. Une pull request = un sujet. Ajoute une ligne dans `CHANGELOG.md` si l'utilisateur voit la différence.

Avant d'ouvrir la pull request :

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
.\scripts\pre-release-check.ps1 -SkipBuild    # secrets, chemins personnels, fichiers interdits
```

Bonnes premières contributions : un thème d'overlays (un `theme.css` suffit, voir [docs/OVERLAYS.md](docs/OVERLAYS.md)), un preset (`presets/*.toml`, schéma dans [docs/PRESET_SCHEMA.md](docs/PRESET_SCHEMA.md)).

En contribuant, tu acceptes que ton travail soit publié sous [licence MIT](LICENSE).
