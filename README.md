# Deck Reveal

Compare two Pokémon TCG Live decklists and see exactly what to cut, add and keep.

- **Functional mode** treats different printings of a card as the same card, so swapping to a full-art copy isn't reported as a change. Reprints are listed separately as *printing swaps*.
- **Exact printing mode** compares set and collector number, which tells you which physical cards to pull from your binder.
- Checks each deck against basic Pokémon TCG rules: exactly 60 cards, and at most 4 copies of a card name (Basic Energy excepted).
- Saves decks to a local library and copies them back out in Pokémon TCG Live format.

## Project layout

| Path | What it is |
|---|---|
| `src/` | The `deck_reveal` library: cards, decks, parser, rules, diff, export, storage |
| `src/main.rs` | Terminal demo of the library (`cargo run`) |
| `tests/` | End-to-end tests and sample 60-card decklists |
| `src-tauri/` | Desktop app (Tauri): thin command layer over the library |
| `ui/` | Desktop app front end: plain HTML, CSS and JavaScript |

## Requirements

- Rust (stable)
- Node.js and npm (only needed for the Tauri CLI)
- Windows: WebView2 (preinstalled on Windows 10/11)

## Commands

```sh
npm install          # once: installs the Tauri CLI

npm run dev          # run the desktop app
npm run build        # build an installer (in target/release/bundle/)

cargo test --workspace   # all tests
cargo run                # terminal demo
```

Running the app with plain `cargo run -p deck_reveal_app` leaves the UI blank, because the front-end files are only built into the app by the Tauri CLI. If you need to run it through cargo, add `--features tauri/custom-protocol`.

Saved decks are stored as JSON in the app-data folder. On Windows that's `%APPDATA%\com.deckreveal.desktop\decks`. The folder is also shown at the bottom of the app's sidebar.

## Releasing

1. Bump `version` under `[workspace.package]` in the root `Cargo.toml`. It's the only place the version lives: both crates, the installers and the version shown in the app all read it.
2. Run `npm run build`.
3. The installers are written to `target/release/bundle/`:
   - `nsis/Deck Reveal_<version>_x64-setup.exe` installs for the current user and doesn't need admin rights. This is the one to share.
   - `msi/Deck Reveal_<version>_x64_en-US.msi` is for managed or company installs.

The installers aren't code-signed, so Windows SmartScreen will show "Windows protected your PC" the first time someone runs one. Users can click **More info → Run anyway**. To get rid of the warning you need a code-signing certificate, configured under `bundle.windows` in `src-tauri/tauri.conf.json`.
