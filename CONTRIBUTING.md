# Contributing to Paperbat

Thanks for helping make Paperbat a faster, cleaner, 100% offline PDF tool!

## Prerequisites

- **Rust 1.92+** (Edition 2024) with `rustfmt`, `clippy`, and `wasm32-unknown-unknown` (`rustup target add wasm32-unknown-unknown`)
- **Trunk** + **Tauri CLI** (`cargo install trunk tauri-cli`) - **no Node.js or npm required**
- On Linux desktop builds, Tauri 2 system libraries (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`)

## Workspace Layout

- `crates/pdf-core`: Shared pure-Rust PDF engine (**must keep `#![forbid(unsafe_code)]`**)
- `apps/cli`: `paperbat` CLI & stdio JSON-RPC 2.0 MCP server (`#![forbid(unsafe_code)]`)
- `apps/desktop/src-ui`: Pure-Rust Leptos WASM desktop UI (`#![forbid(unsafe_code)]`)
- `apps/desktop/src-tauri`: Tauri 2.0 native OS shell & System Tray (`#![forbid(unsafe_code)]`)
- `docs/`: Reproducible benchmark script (`bench.ps1`), chart generator (`speed_chart.py`), and Playwright UI screenshot harness (`capture_screenshots.py`)

## Before Opening a Pull Request

Run all checks locally:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --manifest-path apps/desktop/src-ui/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo test --workspace

cd apps/desktop/src-ui
trunk build --release
```

## Guidelines

1. **Zero network calls & zero telemetry**: every feature must work 100% offline.
2. **Keep every crate safe**: `#![forbid(unsafe_code)]` is strictly enforced across core, CLI, desktop shell, and WASM UI.
3. **Add integration tests**: new PDF operations in `crates/pdf-core` should be exercised in `crates/pdf-core/tests/engine_tests.rs`.
4. **Stay trademark-safe**: never use third-party product names in crate names, binary names, or UI branding.

## License & Contributions

Paperbat is open source under the [MIT License](LICENSE). Anyone is welcome to fork the repo and open a pull request, and only repository maintainers can merge changes into `main`. Merged contributions are licensed under the MIT License with standard git contributor attribution.
