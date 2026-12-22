## Ce que ça change

<!-- En une ou deux phrases. Un bug corrigé ? Ajoute « Fixes #numéro ». -->

## Comment je l'ai testé

- Version d'OBS : <!-- ex. 33.0.3, ou « OBS non concerné » -->
- Windows : <!-- 10 ou 11 -->

<!-- Ce que tu as fait et vu. Capture avant / après si l'interface change. -->

## Vérifications

- [ ] `cargo test --workspace` passe.
- [ ] `.\scripts\pre-release-check.ps1 -SkipBuild` passe : aucun secret, chemin personnel ni fichier interdit.
- [ ] Mes tests n'écrivent pas dans un vrai OBS.
- [ ] Mes journaux et captures ne montrent ni clé, ni mot de passe, ni adresse de widget.
- [ ] `CHANGELOG.md` est à jour si l'utilisateur voit la différence.
