# Astra light natif

Astra light entièrement en Rust, sans Electron ni vue web.

- `core/` : lecture au fil de l'eau, égaliseur, limiteur, 5.1 et 7.1 (`layout.rs`), audio spatial (`spatial.rs`), Opus, WMA, APE et WavPack, bibliothèque, favoris et listes de lecture
  (`collection.rs`), écriture des tags, paroles, mesure de la mémoire.
- `app/` : l'interface, avec [Slint](https://slint.dev) (utilisé sous licence GPL-3.0).
  - `ui/*.slint` : ce qui est affiché. `state.slint` liste ce que Rust fournit et ce qu'on lui demande.
  - `src/app.rs` : relie l'interface à la lecture et à la bibliothèque.
    `src/app/lists.rs` (listes, dialogues, tags), `sound.rs` (égaliseur, volume), `finder.rs` (recherche rapide),
    `words.rs` (paroles), `shortcuts.rs`, `look.rs` (thèmes) et `stats.rs` en font partie.
  - `src/shelf.rs`, `src/art.rs` : listes et pochettes, créées seulement quand elles sont à l'écran.
  - `src/queue.rs`, `src/settings.rs`, `src/media.rs` : file d'attente, réglages, touches multimédias.

## Lancer

    cd rust
    cargo build --release -p astra-native
    target/release/astra-native ~/Musique

Un dossier en argument rejoint la bibliothèque ; un fichier de la bibliothèque est lu aussitôt.
La bibliothèque et les pochettes sont dans les dossiers `io.github.laksateef.astra-tauri`, nom gardé de l'ancien prototype
pour ne pas perdre les données existantes. Pour essayer une modification,
`--profile fast` évite l'optimisation finale. Tests : `cargo test`.

L'affichage est dessiné par le processeur, qui demande bien moins de mémoire que la carte
graphique. `SLINT_BACKEND=winit-femtovg` utilise OpenGL.

Les raccourcis clavier se choisissent dans les réglages.
Une infobulle explique chaque bouton quand le pointeur y reste 0,6 seconde.

Au lancement, Astra écrit son entrée de menu dans `~/.local/share/applications/io.github.laksateef.astra.desktop` :
sous Wayland, la barre des tâches y prend l'icône.
Cette entrée annonce aussi les fichiers audio qu'Astra sait ouvrir, pour en faire le lecteur par défaut.
Un fichier ouvert depuis le bureau est joué tout de suite, même hors de la bibliothèque, puis la file continue.
Si Astra est déjà ouvert, c'est lui qui le joue (`src/instance.rs`). Sous Windows, l'appel passe par un port local, protégé par un secret dans le dossier de la bibliothèque.

Favoris, notes, compteurs et listes sont dans `collection.json`, l'historique d'écoute dans
`history.jsonl`, à côté de la bibliothèque.

L'audio spatial utilise `core/assets/hrtf.bin`, tiré des mesures SADIE II par `core/assets/make_hrtf.py`
(voir `resources/hrtf/ATTRIBUTION.md`).

## Publier une version

`packaging/linux.sh` fait l'archive, l'AppImage et les paquets `.deb`, `.rpm` et Arch à partir d'un programme compilé.
`.github/workflows/packages.yml` les fait avec le `.zip` Windows, les installe dans les principales distributions et vérifie que la fenêtre s'ouvre.
Pour publier : changer `version` dans `app/Cargo.toml` (et `Cargo.lock`, avec `cargo check`). Une fois sur `dev`, la version est
publiée si elle ne l'est pas déjà et si tous les essais passent.

## Licences

`THIRD_PARTY_LICENSES.txt` regroupe les licences des composants compilés dans le programme. Après un changement de dépendances,
le refaire avec `python3 licenses.py`. Un programme compilé se distribue avec ce fichier, `../LICENSE`, `../NOTICE.md`
et les licences des polices (`app/fonts/OFL-*.txt`).

## Pas encore repris d'Astra light

- Stéréo étendue à toutes les enceintes, essai et ordre des enceintes, compensation de délai
- Position libre de chaque enceinte et profils SOFA de l'audio spatial
- IAMF, Atmos, Subsonic, Jellyfin
- Écriture des tags des fichiers WMA
- Groupes de règles imbriqués et pochettes personnalisées des listes de lecture
- Traductions, lectures des kanjis et noms des voix dans les paroles XLRC
- Raccourcis globaux et boutons de souris, graphe de la bibliothèque, contrôle d'intégrité
- Annulation des modifications de tags : elles sont écrites directement dans les fichiers
- Windows : touches multimédias, mesure de la mémoire et association des fichiers audio. macOS : non testé

## Mesures du 26 décembre 2026

Mémoire (PSS) sur un serveur Linux sans carte graphique, fenêtre de 1280 × 800 :

| | Mémoire |
|---|---|
| 12 800 morceaux, sans lecture | 37 Mo |
| idem, avec OpenGL émulé | 147 Mo |
| 10 morceaux, en lecture | 28 Mo |
