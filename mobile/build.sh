#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")"
export NODE_ENV=production
npm run prebuild
(cd android && ./gradlew :app:assembleRelease -PreactNativeArchitectures=arm64-v8a -Pexpo.useLegacyPackaging=true)
apk=android/app/build/outputs/apk/release/app-release.apk
tools="$ANDROID_HOME/build-tools/36.0.0"
"$tools/apksigner" verify "$apk"
"$tools/aapt" dump badging "$apk" | grep -E "^(package:|native-code:)"
"$tools/aapt" dump badging "$apk" | grep -Fx "native-code: 'arm64-v8a'"
