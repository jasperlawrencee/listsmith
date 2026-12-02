# Deck_Reveals — Development Summary & Roadmap

*Last updated: December 2, 2026*

## 1. Project Overview
**deck_reveals** is a Trading Card Game (TCG) deck comparison app for the **Pokémon TCG**. It reads *Pokémon TCG Live* exports, checks decks against the current Standard format, and shows what to cut, add and keep between two lists. The core is a Rust library with a trait-driven design, so other TCGs (*Magic: The Gathering*, *Yu-Gi-Oh!*, *One Piece*) can be added later. A Tauri desktop app with a "smoke" theme sits on top of it.

**Status:** every step of the original roadmap is done. The app builds into Windows installers, and all 80 tests pass with no clippy warnings.

---

## 2. Current Implementation

### Library (`src/`)
| Module | What it does |
|---|---|
| `card.rs` | `Card` (name, set code, collector number, category, Basic Energy flag) and `CardCategory` (`Pokemon`, `Trainer`, `Energy`, `Other(String)`). A card's identity (`Eq`/`Hash`) is **name + set + number** only. |
| `deck.rs` | `Deck`: name plus an ordered map of `Card` → quantity (`IndexMap`), so the original list order is kept. |
| `parser.rs` | `DeckParser` trait (`parse_str`, `parse_file`) and `PtcglParser` for Pokémon TCG Live exports. Section headers set the category, card names may contain spaces, and every bad line is reported with its line number. |
| `export.rs` | `Deck::export_ptcgl()`: writes the deck back in Pokémon TCG Live format, in the original order. |
| `diff.rs` | `DeckDiff::compare(base, variant, DiffMode)`. **Functional** mode groups by card name and reports *printing swaps*. **ExactPrinting** mode compares set and number, for pulling cards from a binder. |
| `rules.rs` | `TcgRules` trait and `PokemonTcg`: Standard-format legality returned as errors and warnings (see §4). |
| `carddb.rs` | `CardDatabase`: bundled card data (regulation mark, rarity, stage) looked up by printing or by name. |
| `update.rs` | Card data updater (feature `update`). It downloads only what's new from TCGdex and fills missing regulation marks from pokemontcg.io. It's used by the app button and by `npm run update-cards`. |
| `date.rs` | Small date type for the "legal from the second Friday after release" rule. |
| `storage.rs` | Versioned JSON save/load, atomic writes, and `DeckLibrary` (a folder of saved decks). |

### Desktop app (`src-tauri/`, `ui/`)
- A Tauri 2 shell whose commands are thin wrappers over the library. The front end is plain HTML, CSS and JavaScript.
- **Base and Variant panels:** paste or import `.txt`, with live parsing and legality checks. The checks show errors, notes, and the exact bad lines.
- **Changes panel:** Cut, Add and Remaining columns plus Printing swaps, with a Functional / Exact printing switch.
- **Saved decks sidebar:** load into either side, two-click delete and overwrite. "Copy as PTCGL" copies a deck to the clipboard.
- **Top bar:** a badge shows the format being checked and the card-data date. Clicking it opens the **Card data** panel:
  - card count, newest set, update date and source;
  - **Check for new cards**, which downloads new sets with a progress bar and re-checks both decks;
  - **Use built-in data**, which deletes the download.
- Downloaded data is saved to `%APPDATA%com.deckreveal.desktopcard-datacards.json`. At startup the app uses whichever is newer, the download or the built-in data.
- **Smoke theme:** charcoal and smoke-gray, with muted red, green and amber for Cut, Add and Swap.
- Saved decks live in `%APPDATA%\com.deckreveal.desktop\decks`. Drafts and the selected mode persist between sessions.

### Tooling
- `npm run dev` / `npm run build`: run the app, or build the NSIS (per-user) and MSI installers.
- `npm run update-cards` (`-- --full` to re-download everything): refresh `data/cards.json`. It runs the same Rust updater as the app button.
- `cargo test --workspace --features deck_reveal/update`: 72 unit tests (9 of them for the updater, with fake API responses) and 8 end-to-end tests on real 60-card fixtures. `cargo run` runs the terminal demo.

---

## 3. Roadmap Steps Completed

| Step | Commit | Summary |
|---|---|---|
| 1. Split into library + binary | `aaffdda` | All TCG logic moved into `src/lib.rs` modules. `main.rs` became a thin demo. |
| 2. `CardCategory` | `aaffdda` | Added the category field. `Eq`/`Hash` written by hand so metadata can't split a printing into two map keys. |
| 3. `PtcglParser` | `768c4d2` | Pokémon TCG Live parser with line-numbered errors and Basic vs Special Energy detection. |
| 4. Exporter | `77e7864` | `export_ptcgl()` with round-trip (parse → export → parse) tests. |
| 4b. Card order | `46d464d` | `IndexMap` keeps the pasted order through parsing, export and diffs. |
| 5. Diff modes | `a154e4a` | Functional and ExactPrinting modes share one comparison routine. Printing swaps reported. |
| 6. Persistence | `857a835` | serde for all models, JSON with a `format_version`, `DeckLibrary`. |
| 7. Tests | `ab47a23` | Rules, deck and end-to-end tests with real 60-card fixtures. |
| 9. GUI (Tauri) | `086cda1` | Desktop app with the smoke theme, verified by driving the real window. |
| 10. Packaging | `f30a4f7` | Single workspace version, release profile (LTO, strip), NSIS + MSI installers. |
| 8. Standard rules | `ddc7410` | Current-format legality using bundled TCGdex card data (see §4). |

Fixes from the original plan:
- **Step 3A (restore `DeckDiff`):** done, including both comparison modes.
- **Step 3B (duplicate `Display for Card`):** was already resolved in the committed code.
- **Missing features:** `CardCategory`, the parser and the exporter were described in the earlier version of this document but were missing from the code. All three are now implemented.

---

## 4. Deck Rules (Standard 2026–27)

Sources:
- Play! Pokémon TCG Tournament Handbook (revision of **September 1, 2026**)
- 2026 Standard rotation announcement
- the official banned card list

| Rule | Result |
|---|---|
| Exactly 60 cards | Error |
| At most 4 copies per English card name, across all printings (Basic Energy exempt) | Error |
| At least 1 Basic Pokémon | Error |
| At most 1 ACE SPEC card per deck | Error |
| At most 1 Radiant Pokémon | Error |
| Regulation mark **H, I, J** or later. Standard since April 10, 2026 (March 26 on Pokémon TCG Live). | Error |
| Older printing legal if a reprint with the same name and text has a legal mark (Handbook §4.1.3) | Allowed |
| Banned in Standard (currently **none**) | Error |
| New set not yet tournament-legal (second Friday after US release) | Warning |
| Printing not in the card data | Warning |

- The season is defined once in `STANDARD_2026` in `src/rules.rs`. It holds the first legal mark and the ban list.
- Card data covers Sword & Shield through Mega Evolution, about 8,800 printings.
- **Data sources:** TCGdex provides every card. Sets with missing regulation marks are completed from pokemontcg.io. This fixed **Delta Reign (DLR, mark J)**, which TCGdex had no marks for, so all of its cards were wrongly shown as not legal.
- **Legality flags:** neither source's flags are used, because both are stale. pokemontcg.io still lists rotated Iono as Standard-legal.
- **Safety net:** an unmarked card from an expansion released this season gets a warning, not an error.

---

## 5. Known Limitations
- **Pokémon reprints:** these are matched by HP, stage, attacks and abilities, not the full card text. Trainer and Energy reprints are matched by name, as the Handbook allows for functionally identical text.
- **Older cards:** cards from before Sword & Shield aren't in the card data. They're reported as "couldn't check" warnings, not errors.
- **Prism Star:** the "1 per name" rule isn't checked. Those cards are Expanded-only and not in the data.
- **Promo legality dates:** promos follow the separate monthly Promo Card Legality list, so no release-date warning is given for them.
- **Expanded format:** not supported yet. It needs a ban list and older card data.
- **Installers:** not code-signed, so Windows SmartScreen warns on first run.
- **Card order on export:** follows the original list. Decks built in code export in insertion order.

---

## 6. Next Steps (optional)
1. **Next rotation (expected April 2027):** update `STANDARD_2026` in `src/rules.rs` (first legal mark, name, ban list), then run `npm run update-cards`.
2. **Keep card data fresh:** users can press **Check for new cards** in the app. Running `npm run update-cards` before each release keeps the built-in data current too.
3. **Expanded format:** add a second `StandardFormat`-style definition with the Expanded ban list, plus older series in the data.
4. **CI / releases:** a GitHub Actions workflow (`tauri-action`) that runs the tests and builds installers on version tags.
5. **Code signing** for the Windows installers.
6. **Card images:** TCGdex provides image URLs, which could be shown in the diff view.
7. **Other TCGs:** implement `DeckParser` and `TcgRules` for a second game.
