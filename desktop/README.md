# UNIFY V5 — Rust Edition

## Windows
Double-click UNIFY.exe. Microsoft Edge WebView2 Runtime must be installed (already present on the tested PC). No Python, Node.js, pip, yt-dlp, or personal API key is required to run the application.
Data is stored next to the executable in data/. Keep this directory when updating. The server listens only on 127.0.0.1:8765; it is not publicly exposed.
If WebView2 is unavailable, run UNIFY.exe --browser to use the default browser. If the port is occupied, set PORT to another unused local port.

## Features
- Public catalog search in Rust, in parallel across YouTube Music and SoundCloud, with cache and provider-specific errors.
- Official embedded players, favorites, history, mixed playlists, queue, shuffle, repeat, playback context, autoplay, local artist pages, listening stats and recommendations based on the saved library.
- Local personal audio import, seek, volume, 5-band equalizer, true overlap crossfade between local tracks, media keys and synchronized lyrics from LRCLIB where available.
- JSON library export/import. Previous UNIFY remote library JSON can be imported; old browser-local audio must be imported again.
- Optional automatic synchronization via an existing shared folder (e.g. OneDrive/NAS). Select it under Settings on each device. Only remote track metadata and playlists are shared, not audio files. A simultaneous edit can create a conflict: the app asks the user to choose a version. This is not a transactional cloud service.

## Architecture
Rust implements search, network transport, state, validation, playlists, queue, history, storage, sync and server-side rendering. Wry/Tao provide the Windows desktop shell. HTML/CSS and a JavaScript bridge are embedded in the binary for WebView2, official player SDKs and browser audio APIs. This is not a pure-Rust renderer/audio engine.
Public catalog routes are unofficial and may break if a provider changes them. Playback uses the official players and can be restricted per track, region, account or provider. UNIFY itself adds no ads; provider ads cannot be guaranteed absent. Remote audio downloads/offline playback and remote DSP/crossfade are not supported. Local recommendations are not Spotify's catalog-wide recommendation system.

## Build from source
Rust stable + MSVC build tools on Windows:
  cargo build --release --locked
  cargo test --locked
For other desktop systems the browser mode is available in source, but not verified on this PC. Android/iOS builds are not included.
Tests: Node.js and installed Chrome only for the test harness (not needed to run UNIFY).
  cargo build --locked
  node tests/integration.cjs
  node tests/native.cjs

## Validation
4 Rust unit tests, 10 browser/API integration tests and 6 native WebView2 checks passed on Windows. The real search and playback for both providers were exercised; local WAV playback and crossfade, conflict detection and real LRCLIB response were verified. See TEST-RESULTS.json and NATIVE-TEST.txt.
