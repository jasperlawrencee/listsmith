# Listsmith

Compare two Pokémon TCG Live or MTG Arena decklists and see exactly what to cut, add and keep. Pick the game from the dropdown beside the title. See [Magic: The Gathering](#magic-the-gathering).

- **Functional mode** treats different printings of a card as the same card, so swapping to a full-art copy isn't reported as a change. Reprints are listed separately as *printing swaps*.
- **Exact printing mode** compares set and collector number, which tells you which physical cards to pull from your binder.
- Checks each deck for legality in the current **Standard format (2026–27)**. See [Deck rules](#deck-rules).
- Saves decks to a local library and copies them back out in Pokémon TCG Live format.

## Deck rules

Decks are checked against the Play! Pokémon TCG Tournament Handbook (revision of September 1, 2026) and the [2026 Standard rotation announcement](https://www.pokemon.com/us/pokemon-news/2026-pokemon-tcg-standard-format-rotation-announcement).

| Rule | Result if broken |
|---|---|
| Exactly 60 cards | Error |
| At most 4 copies of a card name, counting all printings together (Basic Energy excepted) | Error |
| At least 1 Basic Pokémon | Error |
| At most 1 ACE SPEC card in the whole deck | Error |
| At most 1 Radiant Pokémon | Error |
| Regulation mark H or later. Standard has been H, I and J since April 10, 2026 (March 26 on Pokémon TCG Live), and future marks are legal too. | Error |
| Older printings are allowed if a legal reprint has the same name and the same text (Handbook §4.1.3). For Pokémon, "same text" means the same HP, stage, attacks and abilities. | Allowed |
| Banned cards. The [official list](https://www.pokemon.com/us/play-pokemon/about/pokemon-tcg-banned-card-list) currently bans no cards in Standard. | Error |
| New sets become tournament-legal on the second Friday after their US release | Warning |
| Card not in the card data, so it can't be checked | Warning |

The season (`STANDARD_2026`: first legal mark and ban list) is defined in [src/rules.rs](src/rules.rs). That's the one place to edit at the next rotation.

### Card data

Decklists don't include regulation marks or rarities, so the library ships with card data in [data/cards.json](data/cards.json). It covers every Sword & Shield, Scarlet & Violet and Mega Evolution card, about 8,800 printings, and comes from two sources:

- [TCGdex](https://tcgdex.dev) provides every card, including attacks, which the reprint rule needs.
- [pokemontcg.io](https://pokemontcg.io) fills gaps. TCGdex is often slow to add regulation marks for a new set; for example, it had none for Delta Reign. Any set with unmarked cards is completed from pokemontcg.io: regulation mark, stage, Trainer type and ACE SPEC. If pokemontcg.io is down (it often returns 502 errors), those sets keep their TCGdex data.

#### Getting new sets

**In the app:** click the card data badge in the top bar (for example, "Standard 2026–27 · card data 2026-12-02"), then **Check for new cards**.
- Only new sets are downloaded, so an update usually takes 5–30 seconds.
- Both decks are re-checked as soon as the download finishes.
- The download is saved to `%APPDATA%\com.deckreveal.desktop\card-data\cards.json` and used from then on.
- **Use built-in data** deletes the download and goes back to the data shipped with the app.
- At startup, the app uses whichever of the two is newer.

**For a release:** refresh the bundled data with:

```sh
npm run update-cards            # incremental: only what's new
npm run update-cards -- --full  # re-download every card (a few minutes)
```

Then rebuild. The command and the in-app button share the same code (`src/update.rs`, enabled with the `update` feature).

Neither source's own "legal in Standard" flags are used, because both are out of date. TCGdex lists the Mega Evolution set as not legal, and pokemontcg.io still lists Iono (PAL 185) as legal even though it rotated out in April 2026. Legality is worked out from each printing's regulation mark using the official rules instead.

If a card from an expansion released this season still has no regulation mark in either source, it gets a "couldn't check" warning instead of being called illegal.

## Magic: The Gathering

Paste an MTG Arena export (`Deck` / `Sideboard` sections, lines like `4 Lightning Bolt (STA) 42`). Lists without headers, as MTGO writes them, also work: the sideboard starts after the first blank line. Main decks and sideboards are compared separately.

Decks are checked against the chosen format, **Standard** or **Pioneer**:

| Rule | Result if broken |
|---|---|
| At least 60 cards in the main deck | Error |
| At most 15 cards in the sideboard | Error |
| At most 4 copies of a card name, main deck and sideboard together. Basic lands and cards that say otherwise (Relentless Rats, Seven Dwarves) are excepted | Error |
| Card is legal in the format | Error |
| Card isn't banned in the format | Error |
| Card not in the card data, so it can't be checked | Warning |

The card data, [data/mtg_cards.json](data/mtg_cards.json), is built from [Scryfall](https://scryfall.com)'s "Oracle cards" bulk file. Legality comes straight from Scryfall, which is kept up to date with rotations and bans. There is no in-app update for Magic yet; refresh it for a release with:

```sh
npm run update-mtg-cards
```

## Project layout

| Path | What it is |
|---|---|
| `src/` | The `listsmith` library: cards, decks, parser, rules, card data, diff, export, storage, and the card data updater (`update.rs`, `update` feature) |
| `src/main.rs` | Terminal demo of the library (`cargo run`) |
| `src/bin/update-cards.rs` | Refreshes `data/cards.json` (`npm run update-cards`) |
| `data/cards.json` | Bundled card data (regulation marks, rarities, stages) |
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
npm run update-cards # refresh the bundled card data (TCGdex + pokemontcg.io)

cargo test --workspace --features listsmith/update   # all tests, including the updater
cargo run                # terminal demo
```

Running the app with plain `cargo run -p listsmith_app` leaves the UI blank, because the front-end files are only built into the app by the Tauri CLI. If you need to run it through cargo, add `--features tauri/custom-protocol`.

Saved decks are stored as JSON in the app-data folder. On Windows that's `%APPDATA%\com.deckreveal.desktop\decks`. The folder is also shown at the bottom of the app's sidebar. The `com.deckreveal.desktop` identifier is left over from the app's old name, Deck Reveal; it stays so existing saved decks and card data keep working.

## Releasing

1. Bump `version` under `[workspace.package]` in the root `Cargo.toml`. It's the only place the version lives: both crates, the installers and the version shown in the app all read it.
2. Run `npm run build`.
3. The installers are written to `target/release/bundle/`:
   - `nsis/Listsmith_<version>_x64-setup.exe` installs for the current user and doesn't need admin rights. This is the one to share.
   - `msi/Listsmith_<version>_x64_en-US.msi` is for managed or company installs.

The installers aren't code-signed, so Windows SmartScreen will show "Windows protected your PC" the first time someone runs one. Users can click **More info → Run anyway**. To get rid of the warning you need a code-signing certificate, configured under `bundle.windows` in `src-tauri/tauri.conf.json`.

## License and disclaimer

Listsmith's code is released under the [MIT License](LICENSE). The license covers the code only, not the card data or card images it uses.

Listsmith is unofficial fan software. It is not affiliated with, endorsed, sponsored or specifically approved by The Pokémon Company, Nintendo, Creatures, GAME FREAK or Wizards of the Coast. Pokémon and its card names are trademarks of their respective owners. Magic: The Gathering and its card names are trademarks of Wizards of the Coast LLC.

Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC. Listsmith uses them under Wizards' [Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy) and is free to use.

Card data comes from [TCGdex](https://tcgdex.dev), [pokemontcg.io](https://pokemontcg.io) and [Scryfall](https://scryfall.com). Card images are loaded from Limitless TCG and Scryfall when you hover over a card; they aren't included in this repository.
