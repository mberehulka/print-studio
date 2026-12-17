#!/usr/bin/env bash
# Run explicitly after testing a signed build. Keep mobile builds off the Windows "latest" feed.
set -euo pipefail
cd "$(dirname "$0")"
source env.sh
apk=build/Print-Studio.apk
apksigner verify "$apk"
package=$(aapt dump badging "$apk" | sed -n '1p')
[[ $package == *"name='com.mberehulka.printstudio'"* ]] || exit 1
code=$(sed -n "s/.*versionCode='\([0-9]*\)'.*/\1/p" <<<"$package")
version=$(sed -n "s/.*versionName='\([^']*\)'.*/\1/p" <<<"$package")
[[ -n $version && -n $code ]]
asset="build/Print-Studio-$code.apk"
cp "$apk" "$asset"
gh release create "android-$code" "$asset" --repo mberehulka/print-studio --prerelease \
    --target "$(git rev-parse HEAD)" --title "Print Studio $version for Android" \
    --notes "Android test build $code for arm64-v8a and x86_64. Requires Android 8 or later. Install over a previous same-signer build. The Android updater is available starting with build 50203. SHA-256: $(sha256sum "$asset" | cut -d' ' -f1)"
