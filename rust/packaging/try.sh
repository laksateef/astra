#!/usr/bin/env bash
# Installs a download inside a container of a distribution, then checks that Astra light opens its window and stays open.
# try.sh FOLDER FORMAT     (deb, rpm, arch, appimage or tar)
set -euxo pipefail
folder=$1 format=$2
export DEBIAN_FRONTEND=noninteractive XDG_RUNTIME_DIR=/tmp/session APPIMAGE_EXTRACT_AND_RUN=1
mkdir -p "$XDG_RUNTIME_DIR"
program=astra-light
case $format in
    deb) apt-get update -q && apt-get install -yq xvfb xauth x11-utils "$folder"/*.deb ;;
    rpm)
        if command -v zypper; then
            zypper -n install xvfb-run xwininfo
            zypper -n --no-gpg-checks install "$folder"/*.rpm
        else
            dnf install -y xorg-x11-server-Xvfb xwininfo || dnf install -y xorg-x11-server-Xvfb xorg-x11-utils
            dnf install -y --nogpgcheck "$folder"/*.rpm
        fi ;;
    arch) pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xwininfo && pacman -U --noconfirm "$folder"/*.pkg.tar.zst ;;
    appimage | tar)
        # What a desktop already has.
        apt-get update -q
        apt-get install -yq xvfb xauth x11-utils libasound2t64 libfontconfig1 libxkbcommon-x11-0 libxcursor1 libxi6 libx11-xcb1
        if [ "$format" = appimage ]; then
            program=$(ls "$folder"/*.AppImage)
            chmod +x "$program"
        else
            tar -xzf "$folder"/*.tar.gz -C /opt
            program=$(ls /opt/astra-light-*/astra-light)
        fi ;;
esac
entry=$HOME/.local/share/applications/io.github.laksateef.astra.desktop
if [[ $program == astra-light ]]; then
    test -s /usr/share/licenses/astra-light/LICENSE
    # One from an earlier copy, which must not hide the one of the package.
    mkdir -p "$(dirname "$entry")" && touch "$entry"
fi

Xvfb :7 -screen 0 1280x800x24 &
export DISPLAY=:7
sleep 2
"$program" &
astra=$!
sleep 8
kill -0 $astra
xwininfo -root -tree | tee /tmp/windows
grep -q '"Astra' /tmp/windows
# A second one hands over to the first and stops.
timeout 10 "$program"
kill -0 $astra
if [[ $program == astra-light ]]; then
    test ! -e "$entry"
else
    grep "^Exec=$program %F" "$entry"
fi
kill $astra
