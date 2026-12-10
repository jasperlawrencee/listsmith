//! Refreshes the bundled Magic card data, `data/mtg_cards.json`.
//!
//!     npm run update-mtg-cards
//!
//! Downloads Scryfall's "Oracle cards" bulk file (one entry per card, about
//! 25 MB gzipped) and keeps only what the rules need.

use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use flate2::read::GzDecoder;
use listsmith::Date;
use listsmith::mtgdb::{MtgCard, MtgCardDb, ScryfallCard};

const BULK_INFO: &str = "https://api.scryfall.com/bulk-data/oracle-cards";

fn main() -> ExitCode {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join("mtg_cards.json");
    match run(&path) {
        Ok(db) => {
            println!("Wrote {} cards to {}", db.len(), path.display());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Update failed: {}", err);
            ExitCode::FAILURE
        }
    }
}

fn run(path: &Path) -> Result<MtgCardDb, Box<dyn Error>> {
    // Scryfall asks API clients to send a User-Agent and an Accept header.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .user_agent("listsmith-card-data-updater")
        .build()
        .into();

    let info: serde_json::Value =
        agent.get(BULK_INFO).header("Accept", "application/json").call()?.body_mut().read_json()?;
    let uri = info["jsonl_download_uri"].as_str().ok_or("Scryfall's bulk-data listing has no jsonl_download_uri")?;
    println!("Downloading {}", uri);

    let body = agent.get(uri).call()?.into_body().into_reader();
    let mut cards = Vec::new();
    for line in BufReader::new(GzDecoder::new(body)).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let card: ScryfallCard = serde_json::from_str(&line)?;
        cards.extend(MtgCard::from_scryfall(card));
    }
    if cards.len() < 20_000 {
        return Err(format!("only {} cards downloaded; not replacing the existing data", cards.len()).into());
    }

    let db = MtgCardDb::from_cards("Scryfall (Oracle cards)".to_string(), Date::today().to_string(), cards);
    fs::write(path, db.to_json())?;
    Ok(db)
}
