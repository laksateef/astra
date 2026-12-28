#!/usr/bin/env bash
# Makes the Linux downloads out of a compiled Astra light: archive, AppImage, .deb, .rpm and Arch package.
# linux.sh PROGRAM FOLDER     (needs curl and Go)
set -euo pipefail
program=$(realpath "$1")
mkdir -p "$2"
out=$(realpath "$2")
cd "$(dirname "$0")/.."

NFPM=v2.49.2
APPIMAGETOOL=1.9.1
APPIMAGETOOL_SHA256=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME=20251108
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml)
STAGE=$(mktemp -d)
export VERSION STAGE
trap 'rm -rf "$STAGE"' EXIT
install -m755 "$program" "$STAGE/astra-light"
packaging/notices.sh "$STAGE/notices" "$VERSION"

echo "== archive"
folder="$STAGE/astra-light-$VERSION"
mkdir "$folder"
cp "$STAGE/astra-light" "$folder"
cp -r "$STAGE/notices" "$folder/licenses"
mv "$folder/licenses/LISEZMOI-README.txt" "$folder"
tar -C "$STAGE" --owner=0 --group=0 -czf "$out/astra-light-$VERSION-linux-x86_64.tar.gz" "astra-light-$VERSION"

echo "== packages"
for format in deb rpm archlinux; do
    go run "github.com/goreleaser/nfpm/v2/cmd/nfpm@$NFPM" package --config packaging/nfpm.yaml --packager "$format" --target "$out/"
done

echo "== AppImage"
fetch() {
    curl -fsSL --retry 3 -o "$3" "$1"
    echo "$2  $3" | sha256sum --check --quiet
}
fetch "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL/appimagetool-x86_64.AppImage" "$APPIMAGETOOL_SHA256" "$STAGE/appimagetool"
fetch "https://github.com/AppImage/type2-runtime/releases/download/$RUNTIME/runtime-x86_64" "$RUNTIME_SHA256" "$STAGE/runtime"
chmod +x "$STAGE/appimagetool"
id=io.github.laksateef.astra
dir="$STAGE/AppDir"
install -Dm755 "$STAGE/astra-light" "$dir/usr/bin/astra-light"
install -Dm644 "packaging/$id.desktop" "$dir/usr/share/applications/$id.desktop"
install -Dm644 app/ui/icons/astra.png "$dir/usr/share/icons/hicolor/256x256/apps/$id.png"
mkdir -p "$dir/usr/share/licenses"
cp -r "$STAGE/notices" "$dir/usr/share/licenses/astra-light"
cat > "$dir/usr/share/licenses/astra-light/APPIMAGE.txt" <<END
This file starts with the runtime of AppImage, version $RUNTIME, under the MIT license.
It has built-in copies of libfuse (LGPL 2.1), squashfuse (BSD 2-Clause), zstd (BSD), zlib (zlib) and musl (MIT).
Source and build instructions: https://github.com/AppImage/type2-runtime/tree/$RUNTIME
END
ln -s usr/bin/astra-light "$dir/AppRun"
ln -s "usr/share/applications/$id.desktop" "$dir/$id.desktop"
ln -s "usr/share/icons/hicolor/256x256/apps/$id.png" "$dir/$id.png"
ln -s "$id.png" "$dir/.DirIcon"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$STAGE/appimagetool" --no-appstream --runtime-file "$STAGE/runtime" \
    "$dir" "$out/astra-light-$VERSION-x86_64.AppImage"
ls -l "$out"
