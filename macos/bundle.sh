#!/bin/sh
# Run after building the local pak. The engine and game live inside the bundle.
set -eu
cd "$(dirname "$0")/.."
out=${1:-out}
engine=${2:-../openkumite}
template=$engine/packaging/macos
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="$out/Mortal Kombat Deception.app"
base="$app/Contents"
meta="$base/Info.plist"
if [ -e "$app" ] && [ "$(plutil -extract CFBundleIdentifier raw "$meta" 2>/dev/null || true)" != "local.openkumite.deception" ]; then
    echo "Another app already exists at $app" >&2
    exit 1
fi
test -x "$out/openkumite" && test -s "$out/mkd.pak" || exit 1
mkdir -p "$base/MacOS" "$base/Resources"
cp "$template/Info.plist" "$meta"
cp "$template/openkumite.icns" "$base/Resources/"
cp "$engine/LICENSE-MIT" "$engine/THIRD_PARTY_NOTICES.md" README.md LICENSE "$base/Resources/"
cp -c "$out/mkd.pak" "$base/Resources/mkd.pak" || cp "$out/mkd.pak" "$base/Resources/mkd.pak"
cp "$out/openkumite" "$base/MacOS/openkumite"
cc -O2 -Wall -Wextra -Werror macos/launch.c -o "$base/MacOS/Deception"
plutil -replace CFBundleExecutable -string Deception "$meta"
plutil -replace CFBundleIdentifier -string local.openkumite.deception "$meta"
plutil -replace CFBundleName -string "Mortal Kombat Deception" "$meta"
plutil -replace CFBundleDisplayName -string "Mortal Kombat Deception" "$meta"
plutil -replace CFBundleShortVersionString -string "$version" "$meta"
plutil -replace CFBundleVersion -string "$version" "$meta"
plutil -lint "$meta"
codesign --force --sign - "$base/MacOS/openkumite"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
echo "$app"
