<div align="right">

[简体中文](README.md) · [English](README_EN.md) · [Plugin guide](gscore-plugin/EchoAtelier/README.md) · [Release notes](https://github.com/DDjian/wuwa-echo-atelier/releases)

</div>

<p align="center"><img src="docs/images/logo.svg" width="128" alt="Echo Atelier logo"></p>
<h1 align="center">声骸工坊 · Echo Atelier</h1>

<p align="center">
  <img alt="GPL-3.0" src="https://img.shields.io/badge/License-GPL--3.0-blue.svg">
  <img alt="Rust + Tauri v2" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-v2-24c8db.svg">
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows-0078d4.svg">
</p>

Echo Atelier is a Windows companion for scoring Echoes in Wuthering Waves. It works offline to score Echoes, browse recommended builds and sets, verify a sample by hand, and estimate an Echo's enhancement potential. A local, read-only screen overlay also shows scores beside the equipped-Echo and enhancement views in the game.

The core experience requires no game-account login and no server. Connecting the optional gscore plugin adds a character attribute overview, full-panel five-slot swap comparisons, and synchronization of character modes.

## Screenshots

| Characters and builds | In-game score overview |
| --- | --- |
| ![Characters and builds](docs/images/desktop-roles.png) | ![In-game score overview](docs/images/ingame-overview.png) |

| In-game swap comparison | In-game enhancement forecast |
| --- | --- |
| ![In-game swap comparison](docs/images/ingame-swap.png) | ![In-game enhancement forecast](docs/images/ingame-enhance.png) |

![Panel sync](docs/images/panel-sync.png)

About 90% of the core features work offline without signing in.

## Feature comparison

| Feature | Offline core | Optional gscore plugin |
| --- | :---: | :---: |
| Individual Echo scoring, builds, and set browsing | ✓ | ✓ |
| Manual verification and enhancement-potential forecasts | ✓ | ✓ |
| Local OCR overlay while Wuthering Waves is in the foreground | ✓ | ✓ |
| Character attribute overview | — | ✓ |
| Five-slot dynamic swap comparison with Crit and Energy Regeneration estimates | — | ✓ |
| Synchronized modes and scoring branches for multi-mode characters | — | ✓ |

The offline core does not require a login or a plugin connection. The optional plugin reads only a local panel snapshot that the user explicitly authorizes. Swap estimates identify passive and conditional effects separately so they are not mistaken for guaranteed damage gains.

## Download and first launch

1. Download `EchoAtelier-v0.1.1-windows-x64.zip` from [Releases](https://github.com/DDjian/wuwa-echo-atelier/releases/latest).
2. Extract the entire `EchoAtelier-v0.1.1/` folder and keep its models and runtime dependencies together.
3. Double-click `EchoAtelier.exe`, then open Wuthering Waves. The client minimizes itself on launch when the game is already in the foreground.

Windows 10/11 x64 and Microsoft Edge WebView2 Runtime are required.

## Using Echo Atelier

- **Offline core:** Open **Characters** or **Sets** to browse builds and set effects. Use **Manual verification** to adjust the character, set, COST, main stats, and substats and inspect the result.
- **Live recognition:** Turn on **Live recognition** and return to the game. Only a foreground, non-minimized Wuthering Waves window is processed. The overlay hides automatically after leaving the equipped-Echo or enhancement view. Moving artwork beside locked substats is ignored. If the Echo is recognized but its set is ambiguous, use the shortcut to select a character or open the equipped Echo details first.
- **Quick picker:** The default shortcut is `Alt+E`, and it is active only while Wuthering Waves or Echo Atelier is in the foreground. Use the arrow keys to move, `Enter` to choose and lock a character, and `Esc` to cancel. You can record another shortcut in **Settings and updates**.
- **Optional panel sync:** Install and enable the [gscore plugin](gscore-plugin/EchoAtelier/README.md), then complete group pairing from **Panel sync**. See the [plugin guide](gscore-plugin/EchoAtelier/README.md) for setup and usage.

## Portable data

There is no installer and no fixed installation directory. Echo Atelier keeps these portable files next to `EchoAtelier.exe`:

- `desktop_settings.json`: quick-picker shortcut.
- `user_patch.json`: display, target, favorite, and character-branch preferences.
- `previous.json`: the previous recoverable set of client preferences.
- `verified.json`: verified data-version records.
- `preview.log`: local recognition and drawing status records.

Keep the entire folder together when moving or backing up the application.

Rule updates fetch data only. The client checks public mirrors in order, verifies the Ed25519 signature, expiry and revision, then checks the asset length and SHA-256. Disable all sources to stay offline, or switch back to the previous trusted pack or bundled rules.

## Safety and accuracy

Echo Atelier uses Windows Graphics Capture on the visible Wuthering Waves window and runs OCR locally. It does not read game memory, modify game files, or send keyboard or mouse input. Its shortcut controls Echo Atelier itself. Game rules and anti-cheat decisions remain with the game operator.

Screen recognition targets 16:9 Chinese-language equipped-Echo, enhancement, and character views. Resolution, scaling, overlapping windows, and game UI updates can affect OCR. Use **Manual verification** when an important result needs confirmation. Enhancement forecasts use published substat probabilities and the current character template; they are conditional estimates, not an official guarantee.

## Build

Install Node.js, Rust with the Windows MSVC toolchain and the `x86_64-pc-windows-msvc` target, and Python. From the repository root, run:

```sh
npm ci
npm run build
cargo build --locked --release --target x86_64-pc-windows-msvc -p wuwa-echo-v2
python package.py --bundle
```

The first two commands build the frontend, the third builds the Windows client, and the final command assembles the application, local OCR models, and runtime dependencies into a release archive.

## Contributing

Issues, copy corrections, character-data checks, and compatibility reports are welcome. For a new character or build, include the rules source and conditions that can be verified. For recognition-layout changes, state the game language, display aspect ratio, and window size.

Before contributing, remove account identifiers, personal paths, private information shown in screenshots, and any resource you are not authorized to redistribute.

## Credits

Thanks to [Loping151/XutheringWavesUID](https://github.com/Loping151/XutheringWavesUID), [Loping151/ScoreEcho](https://github.com/Loping151/ScoreEcho), [tyql688](https://github.com/tyql688) (original author of WutheringWavesUID), [IceHe/wuwa-score](https://github.com/IceHe/wuwa-score), [ok-oldking/ok-wuthering-waves](https://github.com/ok-oldking/ok-wuthering-waves), PaddleOCR, OnnxOCR, and Resource Han Rounded.

## License

This project is released under [GPL-3.0](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party components and resources.
