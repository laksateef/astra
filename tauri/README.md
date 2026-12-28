# Prototype Tauri

Astra light avec un cœur en Rust à la place d'Electron. But : lire un morceau et mesurer la
mémoire avant de décider d'une réécriture complète. L'interface React de `src/renderer` est
utilisée telle quelle ; les corrections qu'elle a reçues valent aussi pour Electron.

Suite : `rust/app` remplace aussi l'interface web, voir `rust/README.md`.

## Organisation

- `bridge.ts` : fournit `window.electronAPI` et `window.nativeAudioAPI`, que l'interface attend
  d'Electron, et les relie au cœur Rust. Ce qui n'est pas porté échoue avec un message explicite.
- `../rust/core/src/engine.rs` : lecture. Le fichier est décodé au fil de l'eau ; seule une seconde
  d'audio est gardée en mémoire.
- `../rust/core/src/source.rs` : décodage (symphonia) et conversion de fréquence (rubato).
- `../rust/core/src/dsp.rs` : volume, gain de piste, égaliseur.
- `../rust/core/src/usage.rs` : mémoire et processeur affichés dans la barre de titre (Linux).
- `lyrics.ts`, `lyricsNode.ts`, `../rust/core/src/lyrics.rs` : paroles. Le service d'Astra
  (`src/main/services/lyrics.ts`) tourne tel quel dans l'interface ; Rust lit les fichiers et le web.
- `src-tauri/src/windows.rs` : fenêtres du mini-lecteur et des paroles. Sous Linux, elles partagent
  le processus web de la fenêtre principale. Sous Wayland, une application ne peut pas se placer
  elle-même au premier plan : l'épingle du mini-lecteur peut rester sans effet.
- `../rust/core/src/heap.rs` : rend au système la mémoire libérée. Sans cela, le programme Rust gardait
  309 Mo après l'analyse de 1 500 fichiers avec pochette, contre 95 Mo avec.
- `../rust/core/src/library.rs` : bibliothèque minimale, dans son propre fichier JSON. Elle ne
  touche pas à la bibliothèque d'Astra.

## Lancer

Sous Linux, il faut les paquets de développement de WebKitGTK 4.1 et d'ALSA, et Rust.
Depuis la racine du dépôt, après `npm ci` :

    npx @tauri-apps/cli@2 build --no-bundle
    tauri/src-tauri/target/release/astra-tauri ~/Musique

Un dossier en argument rejoint la bibliothèque ; un fichier audio est lu aussitôt.
`WEBKIT_DISABLE_DMABUF_RENDERER=1` réduit beaucoup la mémoire sans carte graphique, mais WebKitGTK
2.52.6 plante alors dès qu'on ouvre les réglages : à réserver aux mesures.

Tests : `cargo test` dans `rust`.

## Non porté

- Audio spatial, multicanal (le 5.1 est réduit en stéréo), limiteur, normalisation du volume
- Sortie exclusive et bit-perfect : l'interface affiche « exclusive », mais la sortie est partagée
- Opus, IAMF, Atmos, Subsonic, Jellyfin
- Icône de notification ; paroles : balises synchronisées SYLT des MP3, résultats en ligne gardés après fermeture
- Listes de lecture, favoris, notes, statistiques, édition des tags, lecture de la bibliothèque existante
- Windows et macOS : non testés. Sous Windows, l'adresse des pochettes devra changer.

## Mesures du 26 décembre 2026

Mémoire totale de tous les processus (PSS, moyenne de deux passes), même interface, trois FLAC
de 5 min, sur un serveur Linux (Ubuntu 24.04) sans carte graphique :

| | Au repos | En lecture | 30 dernières secondes |
|---|---|---|---|
| Astra light (Electron) | 408 Mo | 509 Mo | 602 Mo |
| Tauri, `WEBKIT_DISABLE_DMABUF_RENDERER=1` | 258 Mo | 277 Mo | 282 Mo |
| Tauri, réglage par défaut | 526 Mo | 555 Mo | 561 Mo |

Sans carte graphique, le rendu par défaut de WebKitGTK est émulé par le processeur, ce qui
explique sans doute la dernière ligne. À refaire sur une vraie machine. Une partie de l'écart
vient aussi des fonctions non portées et de la lecture au fil de l'eau, qu'Electron pourrait adopter.
