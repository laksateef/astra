<div align="center">

**Français** · [English](README.en.md)

<img src="resources/icon.png" width="112" alt="Logo d'Astra lite">

# Astra lite

**Un lecteur de musique léger pour ceux qui ont encore leurs fichiers.**

Écrit en Rust, sans navigateur embarqué. Pas de compte, pas de publicité, pas de télémétrie.

![Rust](https://img.shields.io/badge/Rust-natif-38bdf8?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-Wayland%20et%20X11-38bdf8?logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-non%20essay%C3%A9%20sur%20PC-f59e0b)
![Licence GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-38bdf8)

[Fonctions](#fonctions) · [Installation](#installation) · [Limites](#limites-actuelles) · [Origine](#origine)

</div>

![Les albums de la bibliothèque et la file d'attente](assets/captures/albums.png)

Astra lite est une version allégée d'[Astra](https://github.com/Boof2015/astra), refaite en natif avec une interface
proche de l'originale. Tu lui donnes un dossier de musique, il s'occupe du reste.

> [!NOTE]
> **Projet vibe codé.** La version allégée et la version Rust ont été écrites par une IA (Claude), dirigée par
> [laksateef](https://github.com/laksateef). Le code repris d'Astra vient de son auteur d'origine.

**Environ 65 Mo de mémoire**, avec une bibliothèque de 13 000 morceaux : c'est la mesure de la 0.2.0 ouverte, sans lecture,
sous Linux (KDE Wayland), le 28 décembre 2026.

## Aperçu

| Plein écran | Paroles synchronisées |
|:---:|:---:|
| ![Plein écran avec la pochette et la forme d'onde](assets/captures/plein-ecran.png) | ![Paroles synchronisées en plein écran](assets/captures/paroles.png) |
| **Morceaux et file d'attente** | **Égaliseur** |
| ![Liste des morceaux avec notes et favoris, et file d'attente](assets/captures/morceaux.png) | ![Égaliseur avec sa courbe et ses bandes](assets/captures/egaliseur.png) |

<details>
<summary>Statistiques d'écoute</summary>

![Statistiques d'écoute sur 30 jours](assets/captures/statistiques.png)

</details>

<sub>Captures de la version 0.2.1. Les albums et les artistes sont inventés.</sub>

## Fonctions

**Lecture**
- FLAC, MP3, AAC, M4A, OGG, Opus, WAV, AIFF, WMA, APE et WavPack
- Enchaînement des morceaux sans blanc
- Volume égalisé par morceau ou par album (ReplayGain ou mesure du fichier) et limiteur
- Égaliseur jusqu'à 20 bandes, avec préréglages et import AutoEQ
- Son 5.1 et 7.1 sur toutes les enceintes quand la sortie audio les a, réduit en stéréo sinon
- Audio spatial au casque

**Bibliothèque**
- Vues par morceaux, albums, artistes, genres, années et dossiers
- Favoris, notes sur 5 étoiles et statistiques d'écoute
- Listes de lecture, listes intelligentes à règles, import et export M3U
- Modification des tags et des pochettes
- Recherche de n'importe quoi avec <kbd>Ctrl</kbd>+<kbd>K</kbd>

**Interface**
- Forme d'onde du morceau à la place de la barre de lecture
- Pochettes dans les listes et la file d'attente, que tu peux masquer
- Plein écran, mini-lecteur et paroles synchronisées, dans la fenêtre ou à part
- Sept thèmes, avec une couleur au choix ou tirée de la pochette
- Raccourcis clavier modifiables

**Bureau Linux**
- Touches multimédias et contrôle depuis le bureau (MPRIS)
- Peut devenir le lecteur audio par défaut

**Discord**
- Le morceau écouté sur ton profil (Rich Presence), avec la pochette si tu le souhaites

La recherche de paroles en ligne (XLRCDB et LRCLIB), l'affichage sur Discord et sa recherche de pochettes (iTunes,
MusicBrainz) sont désactivés au départ. Sans eux, Astra lite ne se connecte à rien.

L'interface est en anglais.

## Installation

Télécharge le fichier de ton système dans la **[dernière version](https://github.com/laksateef/astra-lite/releases/latest)**
(processeurs Intel et AMD 64 bits) :

| Système | Fichier | Installation |
|---|---|---|
| Debian 12+, Ubuntu 22.04+, Mint, Pop!_OS | `.deb` | `sudo apt install ./astra-lite_*.deb` |
| Fedora | `.rpm` | `sudo dnf install ./astra-lite-*.rpm` |
| openSUSE | `.rpm` | `sudo zypper install --allow-unsigned-rpm ./astra-lite-*.rpm` |
| Arch, CachyOS, Manjaro, EndeavourOS | `.pkg.tar.zst` | `sudo pacman -U astra-lite-*.pkg.tar.zst` |
| Autre Linux récent | `.AppImage` | `chmod +x astra-lite-*.AppImage`, puis double-clic |
| Windows 64 bits, non essayé sur un vrai PC | `.zip` | extraire le dossier, puis lancer `astra-lite.exe` |

> [!WARNING]
> **Windows : jamais essayé sur un vrai PC.** La version 0.1.0 a été essayée dans une machine virtuelle Windows 11 : démarrage,
> ajout de musique et son. Les versions 0.2.0 et 0.2.1 n'ont passé que l'essai automatique, sur une machine Windows Server dans le cloud : elles démarrent,
> ouvrent leur fenêtre et acceptent un dossier de musique. La nouvelle interface, le 5.1 et Discord n'ont pas été essayés sous Windows.

Le programme Windows n'est pas signé : Windows peut afficher un avertissement au premier lancement.

### Compiler soi-même

Il faut [Rust](https://rustup.rs) et quelques bibliothèques.

```bash
# Arch, CachyOS
sudo pacman -S --needed base-devel alsa-lib fontconfig

# Debian, Ubuntu
sudo apt install build-essential pkg-config libasound2-dev libfontconfig-dev
```

```bash
git clone https://github.com/laksateef/astra-lite.git
cd astra-lite/rust
cargo build --release -p astra-native
target/release/astra-native ~/Musique
```

Sous Linux avec KDE, `npm ci` puis `npm run compile` (à la racine du dépôt, Node 20 ou plus récent) lance la même
compilation avec un rond qui se remplit près de l'horloge, puis une notification à la fin.

Le dossier indiqué rejoint la bibliothèque. Au premier lancement, Astra lite s'ajoute aussi au menu des applications :
garde donc le programme au même endroit ensuite.

## Limites actuelles

- 5.1 essayé sous Linux avec une Creative Sound Blaster AE-5 Plus et des enceintes Logitech Z5500 ; 7.1 et Discord essayés seulement avec des simulations
- Windows : jamais essayé sur un vrai PC (voir [Installation](#installation)), sans touches multimédias ni mesure de la mémoire. macOS n'a pas été essayé
- Pas de lecture depuis Jellyfin, Subsonic ou Navidrome
- Pas de Dolby Atmos ni d'IAMF

La liste complète et les détails techniques sont dans [rust/README.md](rust/README.md).

## Dans ce dépôt

Le code est dans [`rust/`](rust). Les versions précédentes, sous Electron puis Tauri, ont été retirées ;
elles restent consultables dans [l'historique](https://github.com/laksateef/astra-lite/tree/1ada73b).

## Origine

Astra lite est une version modifiée et non officielle d'[Astra](https://github.com/Boof2015/astra), lecteur créé par
[Boof2015](https://github.com/Boof2015). Pour la version complète, avec visualiseurs, écoute synchronisée sur plusieurs machines,
scrobbling et paquets Windows, macOS et Linux, va voir le projet d'origine. Tu peux aussi
[soutenir son auteur](https://ko-fi.com/boof2015).

Ce projet n'est ni affilié à l'auteur d'Astra, ni approuvé ou suivi par lui : merci de ne pas lui signaler les problèmes de cette version.

## Licence

[GPL-3.0](LICENSE), comme Astra : tu peux utiliser, modifier et partager Astra lite, à condition de garder la même licence,
les mentions d'origine et l'accès au code source. Sans aucune garantie.

Astra lite est une version modifiée d'Astra (© Boof2015 et ses contributeurs), modifiée depuis le 26 décembre 2026.
Les mentions complètes sont dans [NOTICE.md](NOTICE.md), et les licences des composants dans
[rust/THIRD_PARTY_LICENSES.txt](rust/THIRD_PARTY_LICENSES.txt).
