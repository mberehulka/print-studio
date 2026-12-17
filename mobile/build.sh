#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
source env.sh
sdk="$ANDROID_HOME/platforms/android-36/android.jar"
mkdir -p build/{classes,dex,lib/arm64-v8a,lib/x86_64}
javac -encoding UTF-8 --release 11 -classpath "$sdk" -d build/classes java/*.java
d8 --min-api 26 --lib "$sdk" --output build/dex build/classes/com/mberehulka/printstudio/*.class
aapt2 compile --dir res -o build/res.zip
aapt2 link -I "$sdk" --manifest AndroidManifest.xml -o build/base.apk build/res.zip
cargo build --locked --release --target x86_64-linux-android --target aarch64-linux-android
llvm-strip -o build/lib/arm64-v8a/libstudio.so target/aarch64-linux-android/release/libstudio.so
llvm-strip -o build/lib/x86_64/libstudio.so target/x86_64-linux-android/release/libstudio.so
cd build
jar uf base.apk -C dex classes.dex lib
zipalign -f -P 16 4 base.apk unsigned.apk
key="${KEYSTORE:-$HOME/.android/debug.keystore}"
if [[ ! -f "$key" && -z "${KEYSTORE:-}" ]]; then
    mkdir -p "$HOME/.android"
    keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -dname "CN=Android Debug" -keyalg RSA -validity 10000
fi
if [[ -z "${KEYSTORE:-}" ]]; then export KS_PASS=android; fi
apksigner sign --ks "$key" --ks-pass env:KS_PASS --out Print-Studio.apk unsigned.apk
apksigner verify --verbose Print-Studio.apk
