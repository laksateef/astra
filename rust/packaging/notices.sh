#!/usr/bin/env bash
# Gathers in a folder the notices that go with every compiled Astra light.
# notices.sh FOLDER VERSION
set -euo pipefail
folder=$1 version=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$folder"
cp "$root"/{LICENSE,NOTICE.md} "$root"/rust/THIRD_PARTY_LICENSES.txt "$root"/rust/app/fonts/OFL-*.txt \
    "$root"/resources/hrtf/{ATTRIBUTION.md,LICENSE.SADIE-II.txt} "$folder"
sed "s/@VERSION@/$version/g" "$root/rust/packaging/LISEZMOI.txt" > "$folder/LISEZMOI-README.txt"
