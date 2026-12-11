# Kadra

Éditeur vidéo de bureau pour **shorts verticaux** (9:16, environ 60 s), que **Claude peut
piloter** : un serveur [MCP](https://modelcontextprotocol.io) intégré lui donne les mêmes
commandes qu'à vous, sur le même projet, sous vos yeux.

Tauri 2 (Rust) et Angular. Le rendu passe par ffmpeg. Les vidéos restent sur votre machine ;
Claude ne reçoit que ce qu'il consulte (images du montage, transcriptions).

## Ce qu'il fait

- **Montage** : timeline multipiste, couper, rogner, déplacer, magnétisme, tout annulable,
  enregistrement automatique.
- **Cadrage** : remplir ou garder l'image entière sur fond flouté, zoom fixe ou progressif,
  vitesse de ×0,25 à ×4, images fixes, transitions.
- **Textes** : six modèles, animations mot à mot (karaoké, un mot à la fois, rebond…).
- **Voix** : nettoyage du bruit, transcription locale par whisper, sous-titres automatiques,
  coupe des silences et des hésitations.
- **Son** : volume, fondus, musique baissée automatiquement sous la voix.
- **Export** : Shorts 1080×1920 ou YouTube 1920×1080, en H.264/AAC.

## Démarrer

Testé sous Windows 11. Il faut [Rust](https://rustup.rs), [Node.js](https://nodejs.org) et
PowerShell 7.

```powershell
npm install
npm run setup   # dépendances de l'interface et ffmpeg
npm run dev
```

Pour la transcription, facultative (environ 200 Mo) :

```powershell
pwsh scripts/fetch-whisper.ps1
```

Pour fabriquer l'installeur, dans `target/release/bundle/nsis` :

```powershell
npm run build
npm run build -- --config src-tauri/tauri.whisper.conf.json   # avec whisper
```

## Connecter Claude

Dans Kadra, cliquez sur **Connecter Claude**, en haut à droite : la configuration pour Claude
Desktop et Claude Code est prête à copier. Demandez ensuite, par exemple :

> Regarde mes rushes et fais-en un short de 45 secondes, avec une accroche et des sous-titres.

Trois modèles de demande sont fournis : `make_short`, `align_voice` et `cut_silences`.

Vous gardez la main :

- le serveur n'écoute que sur `127.0.0.1` et exige un jeton ;
- Claude ne voit que le dossier du projet ;
- importer et exporter attendent votre accord dans Kadra, sauf si vous cochez « Accepter sans
  demander » ;
- chaque action apparaît dans le **journal MCP**, et **Annuler tout** défait les siennes sans
  toucher aux vôtres.

## Développer

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explique l'organisation du code,
[docs/TODO.md](docs/TODO.md) ce qui est fait et ce qui reste.

```powershell
npm test
cargo clippy --workspace --all-targets -- -D warnings
```

## Licence

[MIT](LICENSE). ffmpeg, téléchargé à part et joint à l'installeur, est sous
[GPL v3](https://www.ffmpeg.org/legal.html) ; whisper.cpp est sous MIT.
