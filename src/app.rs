//! What the UI can ask for, shared by the Tauri app and the self-hosted server.
//!
//! Each function is one UI command: it turns library results into
//! JSON-friendly values. Front ends only pass in the arguments and state.

use serde::Serialize;

use crate::card_data::CardData;
use crate::{
    Card, CardCategory, Date, Deck, DeckDiff, DeckLibrary, DiffMode, Game, GameId, LineError, MagicRules, MtgCardDb,
    MtgFormat, ParseError, PokemonTcg, RuleIssue, STANDARD_2026,
};

/// Result of checking one decklist as the user types.
#[derive(Serialize)]
pub struct DeckReport {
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
pub struct SavedDeck {
    name: String,
    game: GameId,
    total_cards: u32,
}

#[derive(Serialize)]
pub struct LibraryView {
    decks: Vec<SavedDeck>,
    /// File names that couldn't be read.
    broken: Vec<String>,
}

#[derive(Serialize)]
pub struct LoadedDeck {
    name: String,
    /// The deck as its game's decklist text, ready to drop into the editor.
    text: String,
}

/// Turns any error into a message the UI can show.
fn msg(err: impl std::fmt::Display) -> String {
    err.to_string()
}

/// Runs `f` with the parser, exporter and rules of `game`. `format` picks the
/// Magic format (Standard when `None`); Pokémon has only one.
fn with_game<R>(game: GameId, format: Option<MtgFormat>, card_data: &CardData, f: impl FnOnce(&dyn Game) -> R) -> R {
    match game {
        GameId::Pokemon => f(&PokemonTcg::new(&card_data.db(), &STANDARD_2026, Date::today())),
        GameId::Magic => f(&MagicRules::new(MtgCardDb::bundled(), format.unwrap_or_default())),
    }
}

pub fn analyze_deck(text: &str, name: &str, game: GameId, format: Option<MtgFormat>, card_data: &CardData) -> DeckReport {
    with_game(game, format, card_data, |game| analyze(game, text, name))
}

fn analyze(game: &dyn Game, text: &str, name: &str) -> DeckReport {
    match game.parse(text, name) {
        Ok(deck) => {
            let validation = game.validate_deck(&deck);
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

pub fn compare_decks(base: &Deck, variant: &Deck, mode: DiffMode) -> DeckDiff {
    DeckDiff::compare(base, variant, mode)
}

pub fn export_deck(deck: &Deck, card_data: &CardData) -> String {
    with_game(deck.game, None, card_data, |game| game.export(deck))
}

pub fn list_decks(library: &DeckLibrary) -> Result<LibraryView, String> {
    let listing = library.list().map_err(msg)?;
    Ok(LibraryView {
        decks: listing
            .decks
            .into_iter()
            .map(|e| SavedDeck { total_cards: e.deck.total_cards(), game: e.deck.game, name: e.deck.name })
            .collect(),
        broken: listing
            .broken
            .into_iter()
            .map(|(path, _)| path.file_name().unwrap_or_default().to_string_lossy().into_owned())
            .collect(),
    })
}

pub fn save_deck(deck: &Deck, library: &DeckLibrary) -> Result<(), String> {
    library.save(deck).map(|_| ()).map_err(msg)
}

pub fn load_deck(name: &str, library: &DeckLibrary, card_data: &CardData) -> Result<LoadedDeck, String> {
    let deck = library.load(name).map_err(msg)?;
    let text = with_game(deck.game, None, card_data, |game| game.export(&deck));
    Ok(LoadedDeck { text, name: deck.name })
}

pub fn delete_deck(name: &str, library: &DeckLibrary) -> Result<(), String> {
    library.delete(name).map_err(msg)
}

pub fn library_dir(library: &DeckLibrary) -> String {
    library.dir().display().to_string()
}

#[derive(Serialize)]
pub struct NewestSet {
    code: String,
    name: String,
    release: Option<String>,
}

#[derive(Serialize)]
pub struct RulesInfo {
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
/// The card data fields describe the Pokémon card data. Magic's is built in
/// and refreshed with `npm run update-mtg-cards`.
pub fn rules_info(game: GameId, format: Option<MtgFormat>, card_data: &CardData) -> RulesInfo {
    let db = card_data.db();
    RulesInfo {
        format: with_game(game, format, card_data, |game| game.format_name().to_string()),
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
pub struct Print {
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
pub fn card_prints(card: &Card, card_data: &CardData) -> Vec<Print> {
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
/// Blocks until done; `on_progress` hears about each step.
#[cfg(feature = "update")]
pub fn update_card_data(
    card_data: &CardData,
    on_progress: &(dyn Fn(crate::update::Progress) + Sync),
) -> Result<crate::update::UpdateSummary, String> {
    use crate::update::{HttpSource, update};

    let Some(_guard) = card_data.begin_update() else {
        return Err("An update is already running.".to_string());
    };
    let (db, summary) = update(&HttpSource::new(), Some(&card_data.db()), Date::today(), on_progress)?;
    card_data.install(db)?;
    Ok(summary)
}

/// Goes back to the card data built into the app.
pub fn reset_card_data(card_data: &CardData) -> Result<(), String> {
    if card_data.is_updating() {
        return Err("Wait for the update to finish first.".to_string());
    }
    card_data.reset()
}
