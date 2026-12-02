//! Core library for Deck_Reveals: card models, deck rules and deck comparison.
//!
//! All TCG logic lives here so any front end (the CLI in `main.rs`, the
//! Tauri desktop app in `src-tauri/`) can reuse it without changes.

pub mod card;
pub mod carddb;
pub mod date;
pub mod deck;
pub mod diff;
pub mod export;
pub mod parser;
pub mod rules;
pub mod storage;
#[cfg(feature = "update")]
pub mod update;

pub use card::{Card, CardCategory};
pub use carddb::{CardDatabase, CardRecord};
pub use date::Date;
pub use deck::Deck;
pub use diff::{DeckDiff, DiffMode, PrintingSwap};
pub use parser::{DeckParser, LineError, ParseError, PtcglParser};
pub use rules::{PokemonTcg, RuleIssue, STANDARD_2026, Severity, StandardFormat, TcgRules, is_legal};
pub use storage::{DeckLibrary, LibraryEntry, LibraryListing, StorageError, load_deck, save_deck};
