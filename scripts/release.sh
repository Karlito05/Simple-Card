#!/usr/bin/env bash
# Builds a signed Android App Bundle (.aab) for the Play Store.
#
#   KEYSTORE=~/simple-card-upload.jks KEYSTORE_PASSWORD=... scripts/release.sh [--install]
#
# KEY_ALIAS defaults to "upload". BUNDLETOOL points to bundletool-all-*.jar
# from https://github.com/google/bundletool/releases; without it, a bundletool
# command or a jar in ~/.local/share/bundletool/ is used.
# --install also installs the bundle on the connected phone, the way Play would.
#
# cargo-apk2 only builds APKs, so this converts the APK into a bundle:
# aapt2 turns its resources into the bundle format, and bundletool packs them.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${KEYSTORE:?Set KEYSTORE to your upload keystore (.jks)}"
: "${KEYSTORE_PASSWORD:?Set KEYSTORE_PASSWORD to the keystore password}"
KEY_ALIAS="${KEY_ALIAS:-upload}"
export KEYSTORE_PASSWORD

sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
build_tools=$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)
aapt2="$build_tools/aapt2"
[[ -x "$aapt2" ]] || { echo "aapt2 not found in $sdk/build-tools" >&2; exit 1; }
# The Skia build needs the NDK location.
if [[ -z "${ANDROID_NDK:-}" ]]; then
    ANDROID_NDK=$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -n 1)
    export ANDROID_NDK
fi

if [[ -n "${BUNDLETOOL:-}" ]]; then
    bundletool=(java -jar "$BUNDLETOOL")
elif command -v bundletool >/dev/null; then
    bundletool=(bundletool)
elif jar=$(find "$HOME/.local/share/bundletool" -name 'bundletool-all-*.jar' 2>/dev/null | sort -V | tail -n 1) \
    && [[ -n "$jar" ]]; then
    bundletool=(java -jar "$jar")
else
    echo "bundletool not found: download bundletool-all-*.jar from" >&2
    echo "https://github.com/google/bundletool/releases into ~/.local/share/bundletool/" >&2
    exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
echo "Building Simple Card $version"

CARGO_APK_RELEASE_KEYSTORE="$KEYSTORE" CARGO_APK_RELEASE_KEYSTORE_PASSWORD="$KEYSTORE_PASSWORD" \
    cargo apk2 build --lib --release --target aarch64-linux-android

apk=target/release/apk/simple_card.apk
work=target/release/bundle
out="target/release/simple_card-$version.aab"
rm -rf "$work"
mkdir -p "$work/base"

# Lay the APK out as a bundle module: manifest/, dex/, res/, lib/, resources.pb.
"$aapt2" convert --output-format proto -o "$work/proto.apk" "$apk"
unzip -q "$work/proto.apk" -d "$work/base"
(
    cd "$work/base"
    rm -rf META-INF
    mkdir manifest
    mv AndroidManifest.xml manifest/
    if compgen -G '*.dex' >/dev/null; then
        mkdir dex
        mv ./*.dex dex/
    fi
    zip -qr -D ../base.zip .
)

"${bundletool[@]}" build-bundle --modules="$work/base.zip" --output="$out" --overwrite
jarsigner -keystore "$KEYSTORE" -storepass:env KEYSTORE_PASSWORD \
    -sigalg SHA256withRSA -digestalg SHA-256 "$out" "$KEY_ALIAS" >/dev/null
echo "Signed bundle: $out"

if [[ "${1:-}" == "--install" ]]; then
    "${bundletool[@]}" build-apks --bundle="$out" --output="$work/app.apks" --overwrite \
        --connected-device --ks="$KEYSTORE" --ks-key-alias="$KEY_ALIAS" \
        --ks-pass="pass:$KEYSTORE_PASSWORD"
    "${bundletool[@]}" install-apks --apks="$work/app.apks"
    echo "Installed on the connected phone"
fi
