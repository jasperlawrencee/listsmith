//! Refreshes the bundled card data, `data/cards.json`.
//!
//!     npm run update-cards            # incremental: only downloads what's new
//!     npm run update-cards -- --full  # re-download every card
//!
//! Uses the same updater as the desktop app's "Check for new cards" button.

use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Mutex;

use deck_reveal::update::{HttpSource, Progress, update};
use deck_reveal::{CardDatabase, Date};

fn main() -> ExitCode {
    let full = std::env::args().any(|a| a == "--full");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join("cards.json");

    let existing = if full {
        None
    } else {
        fs::read_to_string(&path).ok().and_then(|json| CardDatabase::from_json(&json).ok())
    };
    match &existing {
        Some(db) => println!("Updating {} ({} cards from {})", path.display(), db.len(), db.generated),
        None => println!("Downloading all card data to {}", path.display()),
    }

    let last_printed = Mutex::new(0usize);
    let progress = |p: Progress| match p {
        Progress::ListingSets => println!("  listing sets..."),
        Progress::FetchingCards { done, total } => {
            let mut last = last_printed.lock().unwrap();
            if total > 0 && (done == total || done >= *last + 250) {
                *last = done;
                println!("  {}/{} cards", done, total);
            }
        }
        Progress::FillingGaps { set } => println!("  {}: checking pokemontcg.io for missing regulation marks", set),
    };

    let (db, summary) = match update(&HttpSource::new(), existing.as_ref(), Date::today(), &progress) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("Update failed: {}", err);
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = fs::write(&path, db.to_json()) {
        eprintln!("Couldn't write {}: {}", path.display(), err);
        return ExitCode::FAILURE;
    }

    println!(
        "Wrote {} cards ({} downloaded). New sets: {}. Filled from pokemontcg.io: {}.",
        summary.cards,
        summary.fetched,
        if summary.new_sets.is_empty() { "none".to_string() } else { summary.new_sets.join(", ") },
        if summary.filled_sets.is_empty() { "none".to_string() } else { summary.filled_sets.join(", ") },
    );
    if !summary.unavailable_sets.is_empty() {
        println!("pokemontcg.io was unavailable for: {} (try again later)", summary.unavailable_sets.join(", "));
    }
    ExitCode::SUCCESS
}
