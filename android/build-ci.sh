#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$PWD"
SDK="${ANDROID_SDK_ROOT:-${ANDROID_HOME:?Android SDK missing}}"
NDK="$SDK/ndk/27.3.13750724"
BIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
BT="$SDK/build-tools/35.0.0"
JAR="$SDK/platforms/android-35/android.jar"
export CARGO_TARGET_DIR="$ROOT/target"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$BIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --manifest-path rust/Cargo.toml --locked --release --target aarch64-linux-android --lib
SO="$CARGO_TARGET_DIR/aarch64-linux-android/release/libunify_android.so"
test -s "$SO"
"$BIN/llvm-readelf" -h -l "$SO"
"$BIN/llvm-nm" -D "$SO" | grep Java_tech_speedstu_unify_MainActivity_startNative
mkdir -p ci-build/classes ci-build/dex ci-dist
"$BT/aapt2" compile --dir app/res -o ci-build/resources.zip
find app/src -name '*.java' -print0 | xargs -0 javac -encoding UTF-8 -source 8 -target 8 -classpath "$JAR" -d ci-build/classes
jar cf ci-build/classes.jar -C ci-build/classes .
"$BT/d8" --lib "$JAR" --min-api 24 --output ci-build/dex ci-build/classes.jar
# Preview key is generated locally on the runner; never replace the production release with it.
keytool -genkeypair -keystore ci-build/preview.p12 -storetype PKCS12 -storepass preview-only -keypass preview-only -alias preview -keyalg RSA -keysize 2048 -validity 365 -dname 'CN=UNIFY CI preview' -noprompt
for flavor in Android OriginOS Standalone OriginIslandTest; do
  manifest="ci-build/manifest-$flavor.xml"
  cp app/AndroidManifest.xml "$manifest"
  sed -i 's/android:versionCode="640"/android:versionCode="650"/;s/android:versionName="6.4.0"/android:versionName="6.5.0"/' "$manifest"
  if [[ "$flavor" == OriginOS ]]; then
    sed -i 's/package="tech.speedstu.unify"/package="cn.missevan"/;s/android:authorities="tech.speedstu.unify.updates"/android:authorities="cn.missevan.updates"/' "$manifest"
  fi
  if [[ "$flavor" == Standalone ]]; then
    sed -i 's/package="tech.speedstu.unify"/package="tech.speedstu.unify.preview"/;s/android:authorities="tech.speedstu.unify.updates"/android:authorities="tech.speedstu.unify.preview.updates"/;s/android:label="UNIFY"/android:label="UNIFY 6.5 Test"/' "$manifest"
  fi
  if [[ "$flavor" == OriginIslandTest ]]; then
    sed -i 's/package="tech.speedstu.unify"/package="com.tencent.qqmusic"/;s/android:authorities="tech.speedstu.unify.updates"/android:authorities="com.tencent.qqmusic.updates"/;s/android:label="UNIFY"/android:label="UNIFY Island Test"/' "$manifest"
  fi
  "$BT/aapt2" link -I "$JAR" --manifest "$manifest" --min-sdk-version 24 --target-sdk-version 34 -o "ci-build/$flavor.apk" ci-build/resources.zip
  python3 - "ci-build/$flavor.apk" "$SO" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], 'a', compression=zipfile.ZIP_DEFLATED) as z:
    z.write('ci-build/dex/classes.dex', 'classes.dex')
    z.write(sys.argv[2], 'lib/arm64-v8a/libunify_android.so')
PY
  "$BT/zipalign" -P 16 -f 4 "ci-build/$flavor.apk" "ci-dist/UNIFY-$flavor-unsigned.apk"
  "$BT/apksigner" sign --ks ci-build/preview.p12 --ks-key-alias preview --ks-pass pass:preview-only --key-pass pass:preview-only --v2-signing-enabled true --v3-signing-enabled true --out "ci-dist/UNIFY-$flavor-preview.apk" "ci-dist/UNIFY-$flavor-unsigned.apk"
  "$BT/apksigner" verify --verbose --print-certs "ci-dist/UNIFY-$flavor-preview.apk"
  "$BT/zipalign" -c -P 16 4 "ci-dist/UNIFY-$flavor-preview.apk"
  "$BT/aapt" dump badging "ci-dist/UNIFY-$flavor-preview.apk"
done
(cd ci-dist && sha256sum *.apk > SHA256SUMS.txt)
cat > ci-dist/README.txt <<'EOF'
CI preview only. Preview APKs have an ephemeral signing key and cannot update an existing official UNIFY installation.
Do not uninstall your current application to test these APKs: that can erase your library.
OriginIslandTest uses the allowlisted package com.tencent.qqmusic; do not install if QQ Music is already installed. It can coexist with cn.missevan UNIFY. Standalone preview uses a separate package so it can coexist with the official installation. Origin Island compatibility is not guaranteed for the separate package.
Unsigned APKs are supplied for signing with the original official key. Neither is an official release.
EOF
