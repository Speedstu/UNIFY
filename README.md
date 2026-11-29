# UNIFY

A lightweight music player with a Rust core and a monochrome glass interface.

## Downloads
[Latest release](https://github.com/Speedstu/UNIFY/releases/latest)

- **UNIFY-OriginOS.apk** — ARM64 Android build for vivo/iQOO OriginOS, including Origin Island media integration. Uses package `cn.missevan` for compatibility; cannot coexist with an unrelated app using that package.
- **UNIFY-Android.apk** — standard ARM64 Android build.
- Windows source is in `desktop/`. Android source is in `android/`.

Android supports SoundCloud, local audio, smart radio, playback history, playlists, synced lyrics where available, and media controls. YouTube is not available on Android; the desktop build remains unchanged. Provider availability and OriginOS behavior depend on the device and service. Provider ads are not guaranteed absent.

## Updates
Android checks the latest stable GitHub release at startup and after a six-hour interval when the app is opened. Settings also has a manual check. Updates are optional and use Android's system installer. APKs are checked for the expected package, increasing version code, and matching signing certificate; the SHA-256 asset digest is checked when GitHub supplies it.

Install the first updater-enabled release manually. Future releases retain the exact asset names above and the same signing certificate. Tags follow `vMAJOR.MINOR.PATCH`, with single-digit minor and patch values; Android versionCode = major * 100 + minor * 10 + patch.

## Build
- Desktop: Rust stable, Windows MSVC build tools, WebView2. In `desktop/`: `cargo build --release --locked`.
- Android: Rust stable with `aarch64-linux-android`, JDK 17, Android SDK platform 35/build-tools 35.0.0, NDK r27d. The Windows build scripts in `android/` reproduce the current local toolchain layout. Set up tools under `android/tools/` or adjust the script paths for your machine. Run the Rust build, then package the normal and OriginOS flavors separately. Official updates require the original private signing key, which is not distributed in this repository.

No signing keys, credentials, personal library data, or downloaded SDKs are included.
