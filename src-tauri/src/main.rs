//! Deck Reveal desktop app (Tauri).
//!
//! This file only adapts the `deck_reveal` library to the UI: every command is
//! a thin wrapper that turns library results into JSON-friendly values.

// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use tauri::{Manager, State};

use deck_reveal::{
    Deck, DeckDiff, DeckLibrary, DeckParser, DiffMode, LineError, ParseError, PokemonTcg,
    PtcglParser, RuleIssue, TcgRules,
};

/// Result of checking one decklist as the user types.
#[derive(Serialize)]
struct DeckReport {
    /// The parsed deck, or `None` if the text couldn't be parsed.
    deck: Option<Deck>,
    /// Malformed lines, each with its line number.
    line_errors: Vec<LineError>,
    /// Any other parse problem (e.g. "decklist contains no cards").
    error: Option<String>,
    /// Rule problems (errors and warnings), only checked when the deck parsed.
    validation: Vec<RuleIssue>,
    total_cards: u32,
}

#[derive(Serialize)]
struct SavedDeck {
    name: String,
    total_cards: u32,
}

#[derive(Serialize)]
struct LibraryView {
    decks: Vec<SavedDeck>,
    /// File names that couldn't be read.
    broken: Vec<String>,
}

#[derive(Serialize)]
struct LoadedDeck {
    name: String,
    /// The deck as PTCGL text, ready to drop into the editor.
    text: String,
}

/// Turns any error into a message the UI can show.
fn msg(err: impl std::fmt::Display) -> String {
    err.to_string()
}

#[tauri::command]
fn analyze_deck(text: &str, name: &str) -> DeckReport {
    match PtcglParser.parse_str(text, name) {
        Ok(deck) => {
            let validation = PokemonTcg::standard().validate_deck(&deck);
            DeckReport {
                total_cards: deck.total_cards(),
                deck: Some(deck),
                line_errors: Vec::new(),
                error: None,
                validation,
            }
        }
        Err(ParseError::InvalidLines(lines)) => DeckReport {
            deck: None,
            line_errors: lines,
            error: None,
            validation: Vec::new(),
            total_cards: 0,
        },
        Err(err) => DeckReport {
            deck: None,
            line_errors: Vec::new(),
            error: Some(msg(err)),
            validation: Vec::new(),
            total_cards: 0,
        },
    }
}

#[tauri::command]
fn compare_decks(base: Deck, variant: Deck, mode: DiffMode) -> DeckDiff {
    DeckDiff::compare(&base, &variant, mode)
}

#[tauri::command]
fn export_ptcgl(deck: Deck) -> String {
    deck.export_ptcgl()
}

#[tauri::command]
fn list_decks(library: State<'_, DeckLibrary>) -> Result<LibraryView, String> {
    let listing = library.list().map_err(msg)?;
    Ok(LibraryView {
        decks: listing
            .decks
            .into_iter()
            .map(|e| SavedDeck { total_cards: e.deck.total_cards(), name: e.deck.name })
            .collect(),
        broken: listing
            .broken
            .into_iter()
            .map(|(path, _)| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
            .collect(),
    })
}

#[tauri::command]
fn save_deck(deck: Deck, library: State<'_, DeckLibrary>) -> Result<(), String> {
    library.save(&deck).map(|_| ()).map_err(msg)
}

#[tauri::command]
fn load_deck(name: &str, library: State<'_, DeckLibrary>) -> Result<LoadedDeck, String> {
    let deck = library.load(name).map_err(msg)?;
    Ok(LoadedDeck { text: deck.export_ptcgl(), name: deck.name })
}

#[tauri::command]
fn delete_deck(name: &str, library: State<'_, DeckLibrary>) -> Result<(), String> {
    library.delete(name).map_err(msg)
}

#[tauri::command]
fn library_dir(library: State<'_, DeckLibrary>) -> String {
    library.dir().display().to_string()
}

#[derive(Serialize)]
struct RulesInfo {
    format: String,
    card_data_date: String,
    card_data_source: String,
}

/// Which format decks are checked against, and how fresh the card data is.
#[tauri::command]
fn rules_info() -> RulesInfo {
    let rules = PokemonTcg::standard();
    RulesInfo {
        format: rules.format_name().to_string(),
        card_data_date: rules.card_data().generated.clone(),
        card_data_source: rules.card_data().source.clone(),
    }
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            // Saved decks live in the OS app-data folder, e.g.
            // %APPDATA%\com.deckreveal.app\decks on Windows.
            let dir = app.path().app_data_dir()?.join("decks");
            app.manage(DeckLibrary::open(dir)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            analyze_deck,
            compare_decks,
            export_ptcgl,
            list_decks,
            save_deck,
            load_deck,
            delete_deck,
            library_dir,
            rules_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Deck Reveal");
}
