# Publier une version

Les installeurs sont construits par GitHub Actions (`.github/workflows/release.yml`) pour
Windows (NSIS), macOS Apple Silicon (`.app`, `.dmg`) et Linux (AppImage, `.deb`). Ils
arrivent dans une **release en brouillon** : rien n'est public avant de cliquer sur
« Publish release ».

## Une fois : la clé de signature des mises à jour

Kadra n'installe une mise à jour que si elle est signée avec la clé dont la partie
publique est dans `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).

La clé privée a été générée dans `~/.tauri/kadra.key`, sans mot de passe. Elle ne
doit jamais entrer dans le dépôt. Pour que le workflow puisse signer, depuis le dossier
du dépôt :

```powershell
# PowerShell
Get-Content -Raw "$HOME\.tauri\kadra.key" | gh secret set TAURI_SIGNING_PRIVATE_KEY
```

```sh
# Git Bash, macOS, Linux
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/kadra.key
```

Le secret `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` n'est utile que si la clé a un mot de
passe : GitHub refuse les secrets vides, et un secret absent vaut une chaîne vide dans
le workflow.

Perdre cette clé, c'est ne plus pouvoir mettre à jour les Kadra déjà installés :
gardez-en une copie hors de cette machine. Pour en changer, générez-en une autre
(`npx tauri signer generate -w ~/.tauri/kadra.key`), mettez la nouvelle clé publique dans
`tauri.conf.json` et les secrets à jour ; seules les versions qui portent la nouvelle clé
publique accepteront les mises à jour suivantes.

## À chaque version

1. Monter la version dans `Cargo.toml` (`workspace.package.version`),
   `src-tauri/tauri.conf.json`, `package.json` et `ui/package.json`.
2. Committer, puis créer et pousser le tag :

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. Attendre le workflow « Release » (une vingtaine de minutes), relire le brouillon sur
   GitHub, écrire les nouveautés, puis le publier.

Dès que la release est publiée, `releases/latest/download/latest.json` pointe vers elle :
les Kadra installés affichent « Kadra 0.2.0 est disponible » dans la barre du haut au
démarrage suivant. L'utilisateur choisit quand installer ; le projet est enregistré, puis
Kadra redémarre.

## Ce que Kadra envoie

Au démarrage, une version installée (pas une version de développement) télécharge
`latest.json` depuis GitHub pour comparer les numéros de version. Rien d'autre n'est
envoyé : ni projet, ni identifiant.

## Limites connues

- Les installeurs ne sont pas signés par un certificat de développeur : Windows
  SmartScreen et macOS Gatekeeper avertissent au premier lancement (sur macOS :
  clic droit sur Kadra, puis « Ouvrir »).
- Le build macOS vise Apple Silicon ; un Mac Intel demanderait un job `macos-13` de plus.
- La fenêtre de démarrage native n'existe que sous Windows ; ailleurs, la fenêtre
  principale apparaît quand sa page est chargée.
- whisper et les instruments sont dans les installeurs (`tauri.release.conf.json`), qui
  pèsent donc environ 200 Mo de plus. Chaque mise à jour retélécharge le tout.
