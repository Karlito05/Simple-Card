# Simple Card

A lightweight loyalty card wallet for Android, built with Rust and Slint.

Cards are entered by hand: a name, a color, and the code printed on the card.
Each card is shown as a barcode (Code 128, EAN-13, UPC-A, EAN-8, Code 39 or ITF)
or as a QR code, with the number underneath.
On Android, a card can also be scanned: the camera finds the barcode or QR code
on the back by itself (`src/scan.rs`, using rxing), and a photo of the front sets
the card color. The camera runs through the NDK Camera2 API (`src/camera.rs`).
The app follows the system light or dark mode (`ui/theme.slint`); the code itself
always stays dark on white so scanners can read it.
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
`src/lib.rs` (Android); both call `src/app.rs`. Cards are saved as JSON by `src/persistence.rs`.
