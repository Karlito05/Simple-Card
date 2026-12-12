# Simple Card

A small Slint application built with Rust.

## Requirements

- Rust toolchain with Cargo
- For Android builds: a configured Rust Android target and Android SDK/NDK

## Run on desktop

```sh
cargo run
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

UI markup is defined in `ui/app-window.slint` and Rust integration is in `src/main.rs`.
