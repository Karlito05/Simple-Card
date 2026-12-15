# Simple Card

A lightweight loyalty card wallet for Android, built with Rust and Slint.

Cards are entered by hand: a name, a color, and the code printed on the card.
Each card is shown as a barcode (Code 128, EAN-13, UPC-A, EAN-8, Code 39 or ITF)
or as a QR code, with the number underneath.
On Android, a card can also be scanned: the camera finds the barcode or QR code
on the back by itself (`src/scan.rs`, using rxing), and a photo of the front sets
the card color. The camera runs through the NDK Camera2 API (`src/camera.rs`).
The app follows the system light or dark mode, or the one chosen in Settings
(`ui/theme.slint`); the code itself always stays dark on white so scanners can read it.
The list is sorted by name (the default), by recent use, by use count, or in a custom order
(`src/library.rs`). Holding a card offers to pin it: pinned cards stay at the top.
Pinned cards, and in custom order all cards, are arranged by holding and dragging them.
Codes are rendered in Rust (`src/codes.rs`) as one-pixel-per-module images
that Slint scales up, so they stay sharp and cheap to draw.

## Requirements

- Rust toolchain with Cargo
- For Android builds: a configured Rust Android target and Android SDK/NDK

## Run on desktop

```sh
cargo run
```

## Run on Android

```sh
cargo apk2 run --lib --target aarch64-linux-android
```

## Release for Google Play

Play takes an Android App Bundle (`.aab`); `cargo apk2` builds an APK, so
`scripts/release.sh` builds the APK and converts it. It needs
[bundletool](https://github.com/google/bundletool/releases): put `bundletool-all-*.jar`
in `~/.local/share/bundletool/` (or point `BUNDLETOOL` at it). It also needs an upload key,
made once and kept out of the repository:

```sh
keytool -genkeypair -v -keystore ~/simple-card-upload.jks -alias upload \
  -keyalg RSA -keysize 4096 -validity 10000
```

Raise `version` in `Cargo.toml` for every upload, then:

```sh
KEYSTORE=~/simple-card-upload.jks KEYSTORE_PASSWORD=... scripts/release.sh
# add --install to install the bundle on the connected phone, the way Play would
```

The bundle is written to `target/release/simple_card-<version>.aab`.

## App icon

The icon sources are in `icon/`: `foreground.png` (1024x1024, transparent, artwork
inside the central 620 px circle), `background.txt` (a color) and an optional
`monochrome.png` for themed icons. After changing them, run `scripts/make_icons.py`
(needs Pillow) to regenerate `res/` and `icon/play-store-512.png`, the store icon.

## Live preview

```sh
SLINT_LIVE_PREVIEW=1 cargo run --features slint/live-preview
```

Slint reloads the UI files while the application is running.

## Build and check

```sh
cargo check
cargo build
```

UI markup starts at `ui/app-window.slint`. Startup is in `src/main.rs` (desktop) and
`src/lib.rs` (Android); both call `src/app.rs`. Cards and settings are saved as JSON by `src/persistence.rs`.
