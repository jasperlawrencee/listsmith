//! Core library for Deck_Reveals: card models, deck rules and deck comparison.
//!
//! All TCG logic lives here so any front end (the CLI in `main.rs` today,
//! a GUI later) can reuse it without changes.

pub mod card;
pub mod deck;
pub mod diff;
pub mod export;
pub mod parser;
pub mod rules;
pub mod storage;

pub use card::{Card, CardCategory};
pub use deck::Deck;
pub use diff::{DeckDiff, DiffMode, PrintingSwap};
pub use parser::{DeckParser, LineError, ParseError, PtcglParser};
pub use rules::{PokemonTcg, TcgRules};
pub use storage::{DeckLibrary, LibraryEntry, LibraryListing, StorageError, load_deck, save_deck};
