# Deck_Reveals — Development Summary & Roadmap

## 1. Project Overview
**deck_reveals** is a Rust-based Trading Card Game (TCG) deck comparison tool designed initially for the **Pokémon TCG** (specifically parsing *Pokémon TCG Live* exports), with an extensible, trait-driven architecture capable of supporting other TCGs (e.g., *Magic: The Gathering*, *Yu-Gi-Oh!*, *One Piece*) in the future.

---

## 2. Current Implementation Status (`src/main.rs`)
* **Core Data Models:**
  * `CardCategory`: Enum distinguishing `Pokemon`, `Trainer`, `Energy`, and `Other(String)`.
  * `Card`: Struct tracking `name`, `set_code`, `collector_number`, `category`, and `is_basic_energy`.
  * `Deck`: Stores a deck's `name` and a `HashMap<Card, u32>` mapping specific card printings to their quantities.
* **Extensible Traits:**
  * `DeckParser`: Interface for parsing decklists from strings (`parse_str`) or `.txt` files (`parse_file`). Implemented via `PtcglParser` for official *Pokémon TCG Live* clipboard exports (`<Qty> <Name> <Set> <Number>`).
  * `TcgRules`: Interface for game-specific deck validation. Implemented via `PokemonTcg` (checks for an exact 60-card count and enforces the 4-copy limit per card name, excluding Basic Energy).
* **Exporter:**
  * `Deck::export_ptcgl()`: Formats a `Deck` struct back into a valid *Pokémon TCG Live* clipboard string.

---

## 3. Immediate Next Steps & Fixes Needed

### A. Restore / Implement `DeckDiff` (Missing in Latest Edit)
In the latest update to `src/main.rs`, `main()` calls `DeckDiff::compare(&base_deck, &variant_deck)`, which needs to be defined. When re-implementing `DeckDiff`, ensure it supports **two comparison modes** (critical for IRL TCG players):
1. **Functional / Playable Mode (Group by `Card.name`):**
   * Treats different printings of the same card (e.g., `Charizard ex OBF 125` vs. `Charizard ex PAF 54`, or Regular Art vs. Full Art `Arven`) as **the same card**.
   * Prevents false positives where a card is marked as "Cut" and "Added" simply because you swapped to a higher-rarity printing IRL.
2. **Exact Printing / Binder Mode (Group by full `Card` struct):**
   * Compares exact `set_code` and `collector_number` so you know which specific physical printings to pull from your binder.

### B. Clean Up Duplicate `impl fmt::Display for Card`
* Note that `src/main.rs` currently has two `impl fmt::Display for Card` blocks (one using `Name SET NUM` and another using `Name (SET NUM)`). Remove the duplicate block so the compiler does not throw a conflicting implementation error.

---

## 4. Architecture Roadmap for a Future GUI
Since your end goal is a **GUI application** rather than a CLI tool, **do not spend time adding CLI argument parsers (like `clap`)**. Instead, separate your core logic from the presentation layer right now:

1. **Split into a Library + Binary (`src/lib.rs` & `src/main.rs`):**
   * Move `Card`, `Deck`, `DeckParser`, `PtcglParser`, `TcgRules`, `PokemonTcg`, and `DeckDiff` into `src/lib.rs`.
   * Keep `src/main.rs` as a thin wrapper for quick terminal testing.
2. **Choose a Rust GUI Framework Later:**
   * Because all your deck-parsing and diffing logic lives cleanly in `src/lib.rs`, you can plug it directly into any Rust GUI framework later without rewriting your TCG logic:
     * **Tauri** (Rust backend + HTML/CSS/JS or React/Svelte frontend — great for rich card images and layouts).
     * **egui / iced** (100% pure Rust native desktop GUIs — lightweight and great for learning Rust).
3. **Add `serde` for Persistence:**
   * Derive `Serialize` and `Deserialize` on `Card`, `CardCategory`, and `Deck` so users can save their decks locally as `.json` files in the GUI.