> **Projet vibe codé** : écrit par une IA (Claude), dirigée par laksateef.

## Nouveautés de la 0.2.1

- **Astra light s'appelle maintenant Astra lite.** Les fichiers, les paquets et la commande deviennent `astra-lite`, et les fenêtres et le menu affichent « Astra lite » ;
  le paquet remplace l'ancien `astra-light`. Ta bibliothèque et tes réglages ne bougent pas.

## Nouveautés de la 0.2.0

- **Interface refaite** pour ressembler à l'Astra d'origine
- **5.1 et 7.1** : chaque canal sort sur son enceinte quand la sortie audio le permet
- **Égaliseur** de retour, avec ses préréglages et l'import AutoEQ
- **Discord** : affiche le morceau en cours (Settings > Integrations, désactivé au départ)
- **Pochettes** dans la file d'attente, que tu peux masquer, comme celles des listes
- Corrigé : la croix qui ne fermait plus la fenêtre sous Linux (Wayland), les fichiers AAC 5.1 qui ne se lisaient pas,
  le plein écran et la taille de la fenêtre sous Windows

**Essayé sur du vrai matériel** : le 5.1 sous Linux, avec une Creative Sound Blaster AE-5 Plus et des enceintes Logitech Z5500.

**Pas encore essayé** : un vrai Discord (seulement un faux) et de vraies enceintes 7.1 (seulement une sortie simulée).

## Quel fichier prendre ?

| Système | Fichier |
|---|---|
| Debian 12 et plus, Ubuntu 22.04 et plus, Mint, Pop!_OS | `.deb` |
| Fedora, openSUSE | `.rpm` |
| Arch, CachyOS, Manjaro, EndeavourOS | `.pkg.tar.zst` |
| Autre Linux récent | `.AppImage` (à rendre exécutable) ou `.tar.gz` |
| Windows 64 bits, non essayé sur un vrai PC | `windows-x86_64.zip` |

Tous sont pour les processeurs Intel et AMD 64 bits.

> [!WARNING]
> **Windows : jamais essayé sur un vrai PC.** La version 0.1.0 a été essayée dans une machine virtuelle Windows 11 : démarrage,
> ajout de musique et son. Les versions 0.2.0 et 0.2.1 n'ont passé que l'essai automatique, sur une machine Windows Server dans le cloud : elles démarrent,
> ouvrent leur fenêtre et acceptent un dossier de musique. La nouvelle interface, le 5.1 et Discord n'ont pas été essayés sous Windows.

Sous Windows, il manque les touches multimédias et la mesure de la mémoire.
Le programme n'est pas signé : Windows peut afficher un avertissement au premier lancement.

---

> **Vibe coded project**: written by an AI (Claude), directed by laksateef.

**New in 0.2.1**: Astra light is now called Astra lite. Files, packages and the command are now `astra-lite`; the package
replaces the old `astra-light`. Your library and settings stay where they are.

**New in 0.2.0**: interface redone to look like the original Astra, 5.1 and 7.1 on every speaker, the equalizer is back, the playing track
on Discord (Settings > Integrations, off by default), covers in the queue. Fixed: the close button on Linux (Wayland), 5.1 AAC files,
full screen and window size on Windows. **Tried on real hardware**: 5.1 on Linux,
with a Creative Sound Blaster AE-5 Plus and Logitech Z5500 speakers. **Not tried yet**: a real Discord (only a fake one)
and real 7.1 speakers (only a simulated output).

Take the `.deb` for Debian, Ubuntu and Mint, the `.rpm` for Fedora and openSUSE, the `.pkg.tar.zst` for Arch and CachyOS,
the `.AppImage` or `.tar.gz` for any other recent Linux, and the `.zip` for Windows. All are for 64-bit Intel and AMD processors.

> [!WARNING]
> **Windows: never tried on a real PC.** Version 0.1.0 was tried in a Windows 11 virtual machine: starting, adding music and sound.
> Versions 0.2.0 and 0.2.1 only went through the automatic trial, on a Windows Server machine in the cloud: they start, open their window
> and accept a music folder. The new interface, 5.1 and Discord have not been tried on Windows.

On Windows there are no media keys and no memory meter. The program is not signed, so Windows may show a warning.

---

Version modifiée et non officielle d'[Astra](https://github.com/Boof2015/astra), © Boof2015 et ses contributeurs. Unofficial, modified version of Astra.
GPL-3.0, sans aucune garantie / with no warranty. Code source / source code : [v@VERSION@](https://github.com/laksateef/astra-lite/tree/v@VERSION@).
Les licences sont dans chaque fichier / the licenses are inside every file.
