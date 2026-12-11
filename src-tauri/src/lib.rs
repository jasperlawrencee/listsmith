//! Listsmith app (Tauri), shared by the desktop and mobile builds.
//!
//! The commands live in `listsmith::app` (shared with the self-hosted server);
//! this file only exposes them to the UI.

use tauri::{AppHandle, Emitter, Manager, State};

use listsmith::app::{self, DeckReport, LibraryView, LoadedDeck, Print, RulesInfo};
use listsmith::update::UpdateSummary;
use listsmith::{Card, CardData, Deck, DeckDiff, DeckLibrary, DiffMode, GameId, MtgFormat};

#[tauri::command]
fn analyze_deck(
    text: &str,
    name: &str,
    game: GameId,
    format: Option<MtgFormat>,
    card_data: State<'_, CardData>,
) -> DeckReport {
    app::analyze_deck(text, name, game, format, &card_data)
}

#[tauri::command]
fn compare_decks(base: Deck, variant: Deck, mode: DiffMode) -> DeckDiff {
    app::compare_decks(&base, &variant, mode)
}

#[tauri::command]
fn export_deck(deck: Deck, card_data: State<'_, CardData>) -> String {
    app::export_deck(&deck, &card_data)
}

#[tauri::command]
fn list_decks(library: State<'_, DeckLibrary>) -> Result<LibraryView, String> {
    app::list_decks(&library)
}

#[tauri::command]
fn save_deck(deck: Deck, library: State<'_, DeckLibrary>) -> Result<(), String> {
    app::save_deck(&deck, &library)
}

#[tauri::command]
fn load_deck(name: &str, library: State<'_, DeckLibrary>, card_data: State<'_, CardData>) -> Result<LoadedDeck, String> {
    app::load_deck(name, &library, &card_data)
}

#[tauri::command]
fn delete_deck(name: &str, library: State<'_, DeckLibrary>) -> Result<(), String> {
    app::delete_deck(name, &library)
}

#[tauri::command]
fn library_dir(library: State<'_, DeckLibrary>) -> String {
    app::library_dir(&library)
}

#[tauri::command]
fn rules_info(game: GameId, format: Option<MtgFormat>, card_data: State<'_, CardData>) -> RulesInfo {
    app::rules_info(game, format, &card_data)
}

#[tauri::command]
fn card_prints(card: Card, card_data: State<'_, CardData>) -> Vec<Print> {
    app::card_prints(&card, &card_data)
}

/// Progress is sent to the window as "card-data-progress" events.
#[tauri::command]
async fn update_card_data(app: AppHandle) -> Result<UpdateSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app::update_card_data(&app.state::<CardData>(), &|progress| {
            let _ = app.emit("card-data-progress", &progress);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn reset_card_data(card_data: State<'_, CardData>) -> Result<(), String> {
    app::reset_card_data(&card_data)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // The web clipboard API is refused in Android and iOS web views, so copy through the OS instead.
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            // Saved decks and downloaded card data live in the OS app-data folder,
            // e.g. %APPDATA%\com.deckreveal.desktop on Windows, or the app's sandbox on mobile.
            let data_dir = app.path().app_data_dir()?;
            app.manage(DeckLibrary::open(data_dir.join("decks"))?);
            app.manage(CardData::load(data_dir.join("card-data").join("cards.json")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            analyze_deck,
            compare_decks,
            export_deck,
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
        .expect("error while running Listsmith");
}
