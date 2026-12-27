<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="Herobora">
</p>

<h1 align="center">Herobora</h1>

<p align="center">
  A lightweight Windows tray utility that converts selected text<br>
  between Russian and English keyboard layouts with a hotkey of your choice.
</p>

<p align="center">
  <a href="https://github.com/4epeno4ek-eng/herobora/actions/workflows/ci.yml"><img src="https://github.com/4epeno4ek-eng/herobora/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/4epeno4ek-eng/herobora/releases/latest"><img src="https://img.shields.io/github/v/release/4epeno4ek-eng/herobora" alt="Release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6" alt="Windows 10/11 x64">
  <img src="https://img.shields.io/badge/Rust-1.74%2B-orange?logo=rust&logoColor=white" alt="Rust 1.74+">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT License"></a>
</p>

<p align="center">
  <a href="README.md">Русский</a> · <b>English</b>
</p>

<p align="center">
  <img src="docs/screenshots/settings.png" width="460" alt="Herobora settings window">
</p>

---

## Overview

Selected `ghbdtn vbh!` becomes `привет мир!`, and `Ghbdtn? vbh!` becomes `Привет, мир!`. Herobora lives in the system tray and works in any application via a global hotkey.

- **Your own hotkey.** `Alt + Q` by default; any modifier + key combination is supported, including modifier-only hotkeys such as `Ctrl + Alt`.
- **Three directions:** automatic `RU ↔ EN`, Russian → English only, or English → Russian only.
- **Clipboard-friendly.** Classic Win32 edit controls (Notepad) are handled directly without touching the clipboard; apps with UI Automation `TextPattern` are handled through accessibility APIs. A clipboard fallback preserves and restores text, files and images (including 4K bitmaps). A strict option disables the clipboard fallback entirely.
- **Autostart, single instance, tray menu:** Enable/disable, Settings, Exit; double-click opens settings.
- **Versioning:** the version and an automatic source-derived build ID are embedded in the exe and shown in Settings, next to a clickable link to the GitHub repository.

## Installation

Download the latest release from **[Releases](../../releases/latest)**: `Herobora-windows-x64.zip` (or `Herobora.exe` directly), unpack it and run `Herobora.exe`. No installer or administrator rights are required. Windows 10/11 x64 only.

> The executable is not code-signed; SmartScreen may warn about an unknown publisher. You can always build it yourself from source.

## Usage

1. Start `Herobora.exe` — it appears in the system tray.
2. Select text in any application.
3. Press `Alt + Q` (or your configured hotkey).

## Settings

- **Hotkey:** click the field and press a combination. For a modifier-only hotkey (e.g. `Ctrl + Alt`), hold two or three modifiers and release one without pressing any other key. A single modifier is not accepted. Modifier-only hotkeys trigger on release; pressing another key during the gesture (`Ctrl+Alt+C`, `Ctrl+Alt+Shift`, `Ctrl+Alt+Del`) cancels the trigger.
- **Direction:** Automatic (RU ↔ EN), RU → EN only, EN → RU only.
- **Autostart:** adds/removes `Herobora` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- **Do not use clipboard:** strict mode; unsupported applications are left untouched.
- **Saving/closing:** changes apply with **Save**. **Cancel** and `Esc` discard changes and close immediately. Closing with the **X** button while there are unsaved changes asks whether to save them (Yes / No / Cancel).
- Settings are stored in `%APPDATA%\Herobora\config.json`. Modifier-only hotkeys use `"key": null`:

```json
{
  "enabled": true,
  "hotkey": { "ctrl": true, "alt": true, "shift": false, "key": null },
  "direction": "auto",
  "autostart": false,
  "never_use_clipboard": false
}
```

## How text replacement works

- **Win32 Edit controls** (Notepad and similar): selection is read and replaced directly with window messages — the clipboard is never touched.
- **UI Automation `TextPattern`** (WordPad, Word and many modern editors): selected text is read via UI Automation, removed with `Backspace`, and the translation is typed as Unicode characters — the clipboard is not used.
- **Fallback:** for applications that expose neither, Herobora snapshots the clipboard, copies the selection, pastes the translation and restores the clipboard, preserving text, HTML/RTF, file lists, DIB/DIBV5/PNG and `CF_BITMAP` (up to 256 MB per format / 512 MB total). Verified with a 3840×2160 image.
- `Ctrl+C`, `Ctrl+V`, `Ctrl+X` and other standard clipboard shortcuts are never registered as the global hotkey. `Ctrl+Z` is not intercepted either: it remains the target application's own undo. There is no separate "undo translation" hotkey — in automatic mode, selecting the result and pressing the hotkey again converts it back (for pure Russian or English text; mixed text and fixed-direction mode are not guaranteed to round-trip).

## Limitations

- Supports the standard Windows Russian and US English layouts (letters, shifted punctuation, `ё/Ё`, etc.); digits and identical punctuation are unchanged. This is a layout remapping, not a semantic translation.
- Applications with non-standard copy/paste handling, elevated windows, protected games and some terminals may not work through the clipboard fallback unless Herobora runs with matching privileges.
- Metafiles (WMF/EMF), separate palettes, private GDI formats and clipboard data above the snapshot limits are not preserved by the fallback.
- `Win` key combinations are not supported; available modifiers are `Ctrl`, `Alt` and `Shift`.

## Build from source

Requirements: Rust stable MSVC toolchain (<https://rustup.rs>) and Windows SDK.

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

The executable is produced at `target\release\Herobora.exe`.

CI (`.github/workflows/ci.yml`) runs formatting, Clippy, tests and a release build on every push/PR. Pushing a `v*` tag runs `.github/workflows/release.yml`, which builds the exe and publishes a GitHub Release with `Herobora-windows-x64.zip` and `Herobora.exe`.

## Versioning

Current version: **1.3.0** (build `1.3.0+b24704fc`). The semantic version comes from `Cargo.toml`; the build identifier is computed automatically by `build.rs` from the contents of the sources and resources and changes whenever they change. See [`CHANGELOG.md`](CHANGELOG.md).

## Documentation

- [Русское руководство](README.md) — full documentation in Russian.
- [`docs/TESTING.md`](docs/TESTING.md) — test coverage and stability checks.
- [`docs/PUBLISHING.md`](docs/PUBLISHING.md) — publishing and release checklist.
- [`AGENTS.md`](AGENTS.md) — persistent release/versioning instructions for AI coding assistants (in Russian).
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — contribution guidelines (in Russian).

## License

[MIT](LICENSE) © 2026 Herobora contributors.
