# Signer LiveSetup pour Windows

Tant que la variable `SIGNING` n'existe pas, rien ne change : les Releases partent non signées.

## Ce que la signature change vraiment

- Windows affiche un éditeur vérifié à la place de « Éditeur inconnu ».
- **L'avertissement SmartScreen ne disparaît pas le premier jour.** [Microsoft](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation) le retire quand le fichier ou le certificat a gagné sa réputation : des téléchargements, et du temps. Un certificat EV ne l'évite plus.
- Non signé, chaque version repart de zéro. Signé, la réputation du certificat suit d'une version à l'autre.

## Quel service choisir

| | SignPath Foundation | Azure Artifact Signing (ex-Trusted Signing) |
|---|---|---|
| Prix | Gratuit pour l'open source | À partir de 9,99 $ par mois |
| Pour qui | Projet open source accepté sur dossier | Particuliers : États-Unis et Canada seulement. En Europe : organisations |
| Éditeur affiché | SignPath Foundation | Ton organisation |
| À chaque version | Tu approuves la signature à la main | Automatique |

**Conseil : SignPath d'abord.** Un point peut bloquer : leurs [conditions](https://signpath.org/terms) refusent tout composant propriétaire. Le logo et la mascotte Team NGP, les images Girly et l'image de jeu CS2 du dépôt peuvent poser problème. Dis-le dans ta demande. S'ils refusent, il faudra sortir ces images du paquet signé, ou passer par Azure avec une organisation.

## SignPath, pas à pas

1. Active la double authentification sur GitHub.
2. Ajoute au README une section « Code signing policy » : la phrase « Free code signing provided by SignPath.io, certificate by SignPath Foundation », qui relit et qui approuve, et le lien vers « Sécurité et vie privée ». Fais-le au moment de la demande, pas avant.
3. Dépose ta demande sur [signpath.org](https://signpath.org/apply).
4. Une fois accepté, crée dans SignPath un projet relié à `https://github.com/ItsLorz/LiveSetup`, avec ces deux configurations d'artefact.

   Nom court `programmes` :

   ```xml
   <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
     <zip-file>
       <pe-file-set product-name="LiveSetup">
         <include path="LiveSetup.exe" />
         <include path="livesetup-daemon.exe" />
         <include path="livesetup-relay.exe" />
         <include path="livesetup-cli.exe" />
         <for-each>
           <authenticode-sign />
         </for-each>
       </pe-file-set>
     </zip-file>
   </artifact-configuration>
   ```

   Nom court `installateur` :

   ```xml
   <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
     <zip-file>
       <pe-file path="LiveSetup-Setup.exe" product-name="LiveSetup">
         <authenticode-sign />
       </pe-file>
     </zip-file>
   </artifact-configuration>
   ```

5. Sur GitHub, *Settings → Environments* : crée `signature`, puis ajoute-y le **secret** `SIGNPATH_API_TOKEN`.
6. *Settings → Secrets and variables → Actions → Variables* : ajoute `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT`, `SIGNPATH_POLICY` (d'abord la politique de test), et enfin `SIGNING` = `signpath`.
7. *Actions → Release → Run workflow* sur `main` : c'est un essai, rien n'est publié. Approuve les **deux** demandes dans SignPath, les programmes puis l'installateur (1 heure au plus pour chacune).
8. Si l'essai passe, mets la politique de publication dans `SIGNPATH_POLICY`. Le prochain tag sera signé.

## Azure, pas à pas

1. Suis le [guide de Microsoft](https://learn.microsoft.com/azure/artifact-signing/quickstart) : compte de signature, vérification de l'organisation, profil *Public Trust*.
2. Dans Entra ID, crée une inscription d'application avec une identité fédérée GitHub : dépôt `ItsLorz/LiveSetup`, environnement `signature`. Aucun mot de passe à stocker.
3. Donne à cette application le rôle de signataire du profil de certificat (*Certificate Profile Signer*).
4. Sur GitHub, crée l'environnement `signature`, puis les variables `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `AZURE_SIGNING_ENDPOINT` (l'adresse de ta région), `AZURE_SIGNING_ACCOUNT`, `AZURE_SIGNING_PROFILE`, et enfin `SIGNING` = `azure`.
5. Lance un essai comme à l'étape 7 ci-dessus.

## Comment la publication procède

`.github/workflows/release.yml` : tests et compilation, signature des 4 programmes, création du zip et de l'installateur avec ces programmes, signature de l'installateur, nouvelles empreintes, contrôle. Sur un tag, une signature absente ou non reconnue par Windows **bloque** la publication.

- LiveSetup se distribue en `.exe` (NSIS), pas en `.msi`.
- Le programme de désinstallation, créé pendant la fabrication de l'installateur, n'est pas signé.
