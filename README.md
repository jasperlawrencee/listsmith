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

Saved decks are stored as JSON in the app-data folder. On Windows that's `%APPDATA%\com.deckreveal.app\decks`. The folder is also shown at the bottom of the app's sidebar.
