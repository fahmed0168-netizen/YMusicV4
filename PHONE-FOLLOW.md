# YMusic Phone Follow

This private modification starts from YMusic 4.0.29 (`ea69b06b4c608a5a93da994f74e1d4c6ba151be5`). Phone Follow is separate from ymix. It uses no cloud account or relay.

## Pair and listen

1. Put the phone and PC on the same private Wi-Fi/LAN. Guest Wi-Fi may isolate devices from each other.
2. In the modified Windows build open **Settings > Phone Follow > Start pairing**. If Windows Firewall asks, allow only private networks. Do not enable port forwarding or access from the internet.
3. In **YMusic Phone Follow QR** on Android, open **Settings > Link to PC > Scan QR** and point the phone at the QR on the PC. If the camera is unavailable, use **Enter manually** and type the PC address and separate 12-character code, or use **Paste pairing link** if you copied it to the phone clipboard. The code is good for up to three minutes; after eight unsuccessful handshakes start a new pair. Keep the code to yourself. The companion stays connected while the dialog is closed; use **Disconnect** on either device when done.
4. Start, pause, seek or choose another on-demand YouTube track in the phone app. The PC independently plays that track in audio-only mode. A brief lag is normal. Picking a different queue on the PC ends the link.

The phone is the only playback controller while linked. The feature does not copy local files, follow live streams, mirror other apps, support altered playback speeds, or provide sample-level sync. The PC also needs working YouTube access. If a VPN is routing the PC over another interface, it may select the wrong address; use your home LAN. Modified builds may not include upstream private services or upstream self-update.

## Build from source

See [upstream build instructions](README.md) and [Rust desktop instructions](desktopRust/README.md). Use the FFmpeg source pin in `.github/workflows/release.yml`, checked out beside this tree as `ffmpeg-build`. Rebuild it for each target. The optimized Android QR preview uses the `.follow.qr` application ID suffix, so it does not replace the official release or either earlier preview. Pairing QR v2 needs the matching Windows build. Only 32-bit ARM is needed on the target phone:

```bash
# Bash on Android build host, after building FFmpeg for armeabi-v7a with the pinned NDK.
YMUSIC_ARMV7_ONLY=1 YMUSIC_PHONE_FOLLOW_PREVIEW=1 ./gradlew :androidApp:assembleRelease -PkmpTargets=host -Pproduction=true
```

For Windows x64 use a Windows host with MSYS2 MINGW64 and Rust's `x86_64-pc-windows-gnu` toolchain. Build the FFmpeg Windows x64 pack, then the engine bundles and desktop debug build:

```bash
./gradlew :engine-js:closureJs :engine-js:closurePlayerJs
cd desktopRust
cargo build --release --locked -p ymusic --features production,phone-follow-portable
tools/package-windows.sh --no-build
```

Keep the DLLs and FFmpeg beside YMusic.exe. This portable release includes the UI shaders and does not need the shader source or a developer SDK on the target PC. The portable feature keeps the preview data separate from the official install, so you can keep both apps. Use the upstream notes for any release signing or installer packaging.

## Verification

`cd desktopRust && cargo test -p ym-phone-follow` covers encrypted state, replay rejection, and the drift/seek thresholds. The Java fixture and Rust example in this source tree can be run by `phone-follow-tests/test-wire.sh` from a Linux machine with Java 21, Cargo and a private IPv4 route. They run the same Android Java transport against the real Rust listener and exercise play, pause, seek position, track change, transition to no track and explicit disconnect. These tests do not exercise the Android UI, Windows rendering, YouTube streaming or the exact target devices.

The base app is GPL-3.0, with exceptions and vendored component licenses described in the upstream README. See [LICENSE](LICENSE) and the license/notice files included with the source.
