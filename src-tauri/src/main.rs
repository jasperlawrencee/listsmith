//! Deck Reveal desktop app (Tauri).
//!
//! This file only adapts the `deck_reveal` library to the UI: every command is
//! a thin wrapper that turns library results into JSON-friendly values.

// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod card_data;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use deck_reveal::update::{HttpSource, UpdateSummary, update};
use deck_reveal::{
    Card, CardCategory, Date, Deck, DeckDiff, DeckLibrary, DeckParser, DiffMode, LineError, ParseError, PokemonTcg,
    PtcglParser, RuleIssue, STANDARD_2026, TcgRules,
};

use card_data::CardData;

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
fn analyze_deck(text: &str, name: &str, card_data: State<'_, CardData>) -> DeckReport {
    match PtcglParser.parse_str(text, name) {
        Ok(deck) => {
            let db = card_data.db();
            let validation = PokemonTcg::new(&db, &STANDARD_2026, Date::today()).validate_deck(&deck);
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
struct NewestSet {
    code: String,
    name: String,
    release: Option<String>,
}

#[derive(Serialize)]
struct RulesInfo {
    format: String,
    card_data_date: String,
    card_data_source: String,
    card_count: usize,
    newest_set: Option<NewestSet>,
    /// True when using data downloaded with "Check for new cards".
    downloaded: bool,
    updating: bool,
}

/// Which format decks are checked against, and how fresh the card data is.
#[tauri::command]
fn rules_info(card_data: State<'_, CardData>) -> RulesInfo {
    let db = card_data.db();
    let rules = PokemonTcg::new(&db, &STANDARD_2026, Date::today());
    RulesInfo {
        format: rules.format_name().to_string(),
        card_data_date: db.generated.clone(),
        card_data_source: db.source.clone(),
        card_count: db.len(),
        newest_set: db.newest_set().map(|(code, set)| NewestSet {
            code: code.to_string(),
            name: set.name.clone(),
            release: set.release.clone(),
        }),
        downloaded: card_data.is_downloaded(),
        updating: card_data.is_updating(),
    }
}

#[derive(Serialize)]
struct Print {
    set: String,
    number: String,
    set_name: Option<String>,
    release: Option<String>,
    mark: Option<String>,
    rarity: Option<String>,
    /// Regulation mark is legal in the current Standard format.
    legal: bool,
}

/// Every printing that counts as this card (same name and text), newest set first.
#[tauri::command]
fn card_prints(card: Card, card_data: State<'_, CardData>) -> Vec<Print> {
    let db = card_data.db();
    let records: Vec<_> = match db.printing(&card.set_code, &card.collector_number) {
        Some(record) => db.reprints(record).collect(),
        // Unknown printing: Pokémon can't be matched without their text; others go by name.
        None if card.category == CardCategory::Pokemon => Vec::new(),
        None => db.named(&card.name).filter(|r| !r.is_pokemon()).collect(),
    };
    let mut prints: Vec<Print> = records
        .into_iter()
        .map(|r| {
            let set = db.set(&r.set);
            Print {
                set: r.set.clone(),
                number: r.number.clone(),
                set_name: set.map(|s| s.name.clone()),
                release: set.and_then(|s| s.release.clone()),
                mark: r.mark.clone(),
                rarity: r.rarity.clone(),
                legal: r.mark_letter().is_some_and(|m| m >= STANDARD_2026.first_legal_mark),
            }
        })
        .collect();
    prints.sort_by(|a, b| b.release.cmp(&a.release));
    prints
}

/// Downloads new cards (and missing regulation marks) and switches to the new data.
/// Progress is sent to the window as "card-data-progress" events.
#[tauri::command]
async fn update_card_data(app: AppHandle, card_data: State<'_, CardData>) -> Result<UpdateSummary, String> {
    let Some(_guard) = card_data.begin_update() else {
        return Err("An update is already running.".to_string());
    };
    let existing = card_data.db();
    let events = app.clone();
    let (db, summary) = tauri::async_runtime::spawn_blocking(move || {
        update(&HttpSource::new(), Some(&existing), Date::today(), &|progress| {
            let _ = events.emit("card-data-progress", &progress);
        })
    })
    .await
    .map_err(msg)??;
    card_data.install(db)?;
    Ok(summary)
}

/// Goes back to the card data built into the app.
#[tauri::command]
fn reset_card_data(card_data: State<'_, CardData>) -> Result<(), String> {
    if card_data.is_updating() {
        return Err("Wait for the update to finish first.".to_string());
    }
    card_data.reset()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            // Saved decks and downloaded card data live in the OS app-data folder,
            // e.g. %APPDATA%\com.deckreveal.desktop on Windows.
            let data_dir = app.path().app_data_dir()?;
            app.manage(DeckLibrary::open(data_dir.join("decks"))?);
            app.manage(CardData::load(data_dir.join("card-data").join("cards.json")));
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
            card_prints,
            update_card_data,
            reset_card_data,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Deck Reveal");
}
