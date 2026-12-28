# Contributing to Echo Atelier

## Where changes belong

- `core/` owns scoring, forecasts, swap comparisons, rule validation, updates and layout. Keep calculations deterministic and independent of Windows APIs.
- `vision/` turns captured pixels into recognized fields. Prefer an uncertain result over a fabricated value.
- `src-tauri/` owns Windows Graphics Capture, hotkeys, the overlay, application state and the Tauri command boundary. Keep blocking OCR and network work off the UI thread.
- `ui/` is the React and TypeScript desktop interface. Reuse the core scoring contract instead of recalculating scores in the UI.
- `data/` contains the bundled rules, curated metadata and generator. Change inputs and regenerate rather than editing generated scores.
- `gscore-plugin/EchoAtelier/` is optional. Keep offline use independent of it. Bind every snapshot request to the authenticated account and simulate swaps in memory.
- `tools/` contains data checks and release utilities. `package.py` assembles the portable Windows archive.

## Build and test

Run from the repository root with a recent stable Rust toolchain, Node.js, and Python 3. Install the Windows MSVC target and WebView2 for the desktop app.

```sh
npm ci
npm run build
cargo test --locked --release --workspace
cargo build --locked --release --target x86_64-pc-windows-msvc -p wuwa-echo-v2
python package.py --bundle
```

On Linux with cargo-xwin and LLVM installed, replace the native build command with:

```sh
XWIN_ARCH=x86_64 cargo xwin build --locked --release --target x86_64-pc-windows-msvc -p wuwa-echo-v2
```

Run `EchoAtelier.exe --smoke` and `--forecast-smoke` from an extracted archive after changing overlay layout. `--check-updates` checks enabled sources without installing a rule pack. Run `node --test tools/order.test.mjs` with `WUWA_MAP` pointing to a local resource map when changing roster order.

## Contracts

- Capture is read-only. Use WGC and local OCR. Never inspect process memory, edit game files, inject input or activate the game window.
- Preserve the signed field order of the compact manifest. Verify Ed25519 against the pinned public key, enforce expiry and revision checks, then verify size, SHA-256 and rule integrity before activation. Preserve offline recovery and explicit rollback. A revision identifies one immutable asset.
- Use synthetic fixtures. Never commit test screenshots, personal domains, account identifiers, settings, private keys, access tokens or local logs. Review generated assets and the extracted archive as well as the diff.
- Keep changes focused, explain observable behavior and report the checks you ran. Document user-facing changes in both READMEs.
