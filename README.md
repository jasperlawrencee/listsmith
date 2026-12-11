# Listsmith

A desktop app for comparing two decklists from a trading card game. Paste a base deck and a variant, and Listsmith shows exactly what to cut, what to add and what stays. It also checks both decks against the current tournament rules.

Listsmith supports the **Pokémon Trading Card Game** and **Magic: The Gathering**.

## Features

- **Side-by-side comparison** of two decks: cards to cut, cards to add, and what remains.
- **Two comparison modes:**
  - **Functional** treats different printings of a card as the same card, so swapping to a full-art copy isn't reported as a change. Reprint swaps are listed separately as *printing swaps*.
  - **Exact printing** compares set and collector number, which tells you which physical cards to pull from your binder.
- **Sideboards** (Magic) are compared separately from the main deck.
- **Legality checks** against the current format, with every problem listed. See [Deck rules](#deck-rules).
- **Deck library:** save decks locally and load them back into either side.
- **Copy back out** in the game client's own format, ready to paste into Pokémon TCG Live or MTG Arena.
- **Card previews** when you hover over a card.
- **Works offline.** Card data is built into the app; only card images and card data updates need an internet connection.

## Supported games

| Game | Decklist format | Formats checked | Card data |
|---|---|---|---|
| Pokémon TCG | Pokémon TCG Live export | Standard (2026–27) | [TCGdex](https://tcgdex.dev) and [pokemontcg.io](https://pokemontcg.io), updatable in the app |
| Magic: The Gathering | MTG Arena export (MTGO lists also work) | Standard, Pioneer | [Scryfall](https://scryfall.com), updated with each release |

## Using Listsmith

1. Choose the game from the dropdown beside the Listsmith title. For Magic, also choose **Standard** or **Pioneer**.
2. Paste a decklist into **Base** and another into **Variant**, or use **Import .txt**. Each deck is checked as you type, and any line that can't be read is shown with its line number.
3. Choose **Functional** or **Exact printing** in the top bar.
4. Read the changes: **Cut**, **Add** and **Remaining**, plus printing swaps and the sideboard when there are any.
5. Use **Save** to keep a deck in the library, or **Copy** to paste it back into the game.

Each game keeps its own pair of draft decks, so switching games doesn't lose what you typed.

### Decklist examples

Pokémon TCG Live:

```text
Pokémon: 12
3 Charizard ex OBF 125
Trainer: 36
4 Rare Candy SVI 191
Energy: 12
8 Basic {R} Energy SVE 2

Total Cards: 60
```

MTG Arena:

```text
Deck
4 Lightning Strike (M19) 152
20 Mountain (FDN) 279

Sideboard
2 Negate (M20) 69
```

Magic lists can also leave out the set and number (`4 Lightning Strike`) or the section headers. Without headers, the sideboard starts after the first blank line, as MTGO writes it.

## Self-hosting in a browser

Listsmith can also run as a small server, so any browser can use it, including on a phone. It runs on your own machine: a PC, a home server or a VPS. Everything works as in the desktop app. Saved decks and downloaded card data stay on the machine running the server, and every device using it sees the same saved decks.

```sh
cargo run --release -p listsmith-server                      # http://127.0.0.1:8080, this machine only
cargo run --release -p listsmith-server -- --host 0.0.0.0    # also reachable from other devices on your network
```

| Option | Default | What it does |
|---|---|---|
| `--host` | `127.0.0.1` | Address to listen on. `0.0.0.0` lets other devices connect. |
| `--port` | `8080` | Port to listen on. |
| `--data` | your user's app-data folder (see below) | Where saved decks and downloaded card data go. |

The built program (`target/release/listsmith-server`) is a single file with the UI built in, so you can copy it anywhere and run it.

> **There is no login.** Anyone who can reach the server can save, load and delete decks and start card data downloads. Only use `--host 0.0.0.0` on networks you trust, and don't expose it to the internet without a reverse proxy that requires a password.

**Copy** uses the browser's clipboard. Over plain `http://` to another device's address, some browsers (Safari especially) may refuse. Use `localhost`, or put the server behind HTTPS.

### Using it from anywhere with Tailscale

[Tailscale](https://tailscale.com) (free for personal use) puts your devices on a private network. This is the recommended way to reach Listsmith away from home: there's no port forwarding, only your own devices can connect, and you get HTTPS, so **Copy** works on phones too.

1. Install Tailscale on the machine running Listsmith and on each phone or computer you'll use it from. Sign in with the same account on each.
2. Start Listsmith as usual. Leave `--host` at its default (`127.0.0.1`), because Tailscale does the sharing:
   ```sh
   listsmith-server
   ```
3. On the same machine, share it with your tailnet:
   ```sh
   tailscale serve --bg 8080
   ```
   The first time, Tailscale may ask you to turn on HTTPS for your tailnet. Follow the link it prints.
4. Open the address it shows, like `https://my-pc.tailnet-name.ts.net`, on any of your devices.

`tailscale serve status` shows what's shared, and `tailscale serve --https=443 off` stops sharing. Don't use `tailscale funnel`: that makes it public on the internet, and Listsmith has no login.

Don't port-forward Listsmith on your router either. That puts it on the open internet with no login.

## Deck rules

### Pokémon TCG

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

### Magic: The Gathering

Decks are checked against the chosen format, **Standard** or **Pioneer**:

| Rule | Result if broken |
|---|---|
| At least 60 cards in the main deck | Error |
| At most 15 cards in the sideboard | Error |
| At most 4 copies of a card name, main deck and sideboard together. Basic lands and cards that say otherwise (Relentless Rats, Seven Dwarves) are excepted. | Error |
| Card is legal in the format | Error |
| Card isn't banned in the format | Error |
| Card not in the card data, so it can't be checked | Warning |

In Magic, every printing of a card has the same rules text, so legality is checked by card name. Double-faced cards are found by their front face, as Arena lists them.

## Card data

Decklists don't say which format a card is legal in, so Listsmith ships with card data for each game.

### Pokémon TCG

[data/cards.json](data/cards.json) covers every Sword & Shield, Scarlet & Violet and Mega Evolution card, about 8,800 printings, and comes from two sources:

- [TCGdex](https://tcgdex.dev) provides every card, including attacks, which the reprint rule needs.
- [pokemontcg.io](https://pokemontcg.io) fills gaps. TCGdex is often slow to add regulation marks for a new set; for example, it had none for Delta Reign. Any set with unmarked cards is completed from pokemontcg.io: regulation mark, stage, Trainer type and ACE SPEC. If pokemontcg.io is down (it often returns 502 errors), those sets keep their TCGdex data.

Neither source's own "legal in Standard" flags are used, because both are out of date. TCGdex lists the Mega Evolution set as not legal, and pokemontcg.io still lists Iono (PAL 185) as legal even though it rotated out in April 2026. Legality is worked out from each printing's regulation mark using the official rules instead. If a card from an expansion released this season still has no regulation mark in either source, it gets a "couldn't check" warning instead of being called illegal.

**Updating in the app:** click the card data badge in the top bar (for example, "Standard 2026–27 · card data 2026-12-02"), then **Check for new cards**.

- Only new sets are downloaded, so an update usually takes 5–30 seconds.
- Both decks are re-checked as soon as the download finishes.
- The download is saved in the app-data folder (see [Where data is stored](#where-data-is-stored)) and used from then on.
- **Use built-in data** deletes the download and goes back to the data shipped with the app.
- At startup, the app uses whichever of the two is newer.

**Updating for a release:**

```sh
npm run update-cards            # incremental: only what's new
npm run update-cards -- --full  # re-download every card (a few minutes)
```

The command and the in-app button share the same code (`src/update.rs`, enabled with the `update` feature).

### Magic: The Gathering

[data/mtg_cards.json](data/mtg_cards.json) holds about 35,000 cards, one entry per card rather than per printing. It's built from [Scryfall](https://scryfall.com)'s "Oracle cards" bulk file, and legality and bans come straight from Scryfall, which tracks rotations and ban announcements.

There's no in-app update for Magic yet. Refresh the data before each release:

```sh
npm run update-mtg-cards
```

## Development

### Requirements

- Rust (stable)
- Node.js and npm (only needed for the Tauri CLI)
- Windows: WebView2 (preinstalled on Windows 10 and 11)

### Commands

```sh
npm install              # once: installs the Tauri CLI

npm run dev              # run the desktop app
npm run build            # build installers (in target/release/bundle/)
npm run update-cards     # refresh the Pokémon card data (TCGdex + pokemontcg.io)
npm run update-mtg-cards # refresh the Magic card data (Scryfall)

cargo test --workspace --features listsmith/update   # all tests, including the updaters
cargo run                                            # terminal demo of the library
```

Running the app with plain `cargo run -p listsmith_app` leaves the UI blank, because the front-end files are only built into the app by the Tauri CLI. If you need to run it through cargo, add `--features tauri/custom-protocol`.

### Project layout

| Path | What it is |
|---|---|
| `src/` | The `listsmith` library. All deck logic lives here, so any front end can reuse it. |
| `src/app.rs`, `src/card_data.rs` | The UI's commands and current card data, shared by the desktop app and the server |
| `src/game.rs` | The `Game` trait: what each supported game provides (parser, exporter, rules) |
| `src/card.rs`, `src/deck.rs` | Cards, decks and sideboards |
| `src/diff.rs` | Deck comparison, in both modes |
| `src/parser.rs`, `src/export.rs` | Pokémon TCG Live decklists in and out |
| `src/rules.rs`, `src/carddb.rs` | Pokémon deck rules and card data |
| `src/mtg.rs`, `src/mtgdb.rs` | Magic: Arena decklists, deck rules and card data |
| `src/storage.rs` | The saved-deck library (JSON files) |
| `src/update.rs` | Pokémon card data updater (`update` feature) |
| `src/main.rs` | Terminal demo of the library (`cargo run`) |
| `src/bin/` | Card data refresh tools: `update-cards` (Pokémon) and `update-mtg-cards` (Magic) |
| `data/` | Bundled card data: `cards.json` (Pokémon) and `mtg_cards.json` (Magic) |
| `tests/` | End-to-end tests and sample 60-card decklists |
| `src-tauri/` | Desktop app (Tauri): exposes `src/app.rs` to the UI |
| `server/` | Self-hosted server: serves the UI and `src/app.rs` over HTTP |
| `ui/` | Front end for both: plain HTML, CSS and JavaScript |

### Adding another game

Implement the `Game` trait in `src/game.rs` (parse and export the game's decklist format, plus `TcgRules` for its deck rules), add a variant to `GameId`, and handle it in `with_game` in `src/app.rs`. `src/mtg.rs` is a complete example.

### Where data is stored

Saved decks and downloaded card data live in the app-data folder. On Windows that's `%APPDATA%\com.deckreveal.desktop\`:

- `decks\`: saved decks, one JSON file each. The folder is also shown at the bottom of the app's sidebar.
- `card-data\cards.json`: Pokémon card data downloaded with **Check for new cards**.

The self-hosted server keeps the same `decks/` and `card-data/` folders in its own per-user folder, whichever folder it's started from. It prints the folder when it starts:

| OS | Server data folder |
|---|---|
| Linux | `~/.local/share/listsmith-server/` (or `$XDG_DATA_HOME/listsmith-server/`) |
| macOS | `~/Library/Application Support/listsmith-server/` |
| Windows | `%APPDATA%\listsmith-server\` |

Use `--data DIR` to put it somewhere else. Decks saved from any browser end up here, on the machine running the server.

The `com.deckreveal.desktop` identifier is left over from the app's old name, Deck Reveal. It stays so existing saved decks and card data keep working. The Android and iOS builds have no such history, so they use `com.listsmith.mobile` (set in `src-tauri/tauri.android.conf.json` and `tauri.ios.conf.json`).

## Releasing

1. Refresh the card data: `npm run update-cards` and `npm run update-mtg-cards`.
2. Bump `version` under `[workspace.package]` in the root `Cargo.toml`. It's the only place the version lives: both crates, the installers and the version shown in the app all read it.
3. Run `npm run build`.
4. The installers are written to `target/release/bundle/`:
   - `nsis/Listsmith_<version>_x64-setup.exe` installs for the current user and doesn't need admin rights. This is the one to share.
   - `msi/Listsmith_<version>_x64_en-US.msi` is for managed or company installs.

The installers aren't code-signed, so Windows SmartScreen will show "Windows protected your PC" the first time someone runs one. Users can click **More info → Run anyway**. To get rid of the warning you need a code-signing certificate, configured under `bundle.windows` in `src-tauri/tauri.conf.json`.

## License and disclaimer

Listsmith's code is released under the [MIT License](LICENSE). The license covers the code only, not the card data or card images it uses.

Listsmith is unofficial fan software. It is not affiliated with, endorsed, sponsored or specifically approved by The Pokémon Company, Nintendo, Creatures, GAME FREAK or Wizards of the Coast. Pokémon and its card names are trademarks of their respective owners. Magic: The Gathering and its card names are trademarks of Wizards of the Coast LLC.

Portions of the materials used are property of Wizards of the Coast. ©Wizards of the Coast LLC. Listsmith uses them under Wizards' [Fan Content Policy](https://company.wizards.com/en/legal/fancontentpolicy) and is free to use.

Card data comes from [TCGdex](https://tcgdex.dev), [pokemontcg.io](https://pokemontcg.io) and [Scryfall](https://scryfall.com). Card images are loaded from Limitless TCG and Scryfall when you hover over a card; they aren't included in this repository.
