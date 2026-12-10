//! Saving and loading decks as JSON files.
//!
//! A saved deck looks like this:
//!
//! ```json
//! {
//!   "format_version": 2,
//!   "name": "Charizard / Pidgeot Turbo",
//!   "game": "Pokemon",
//!   "cards": [
//!     { "name": "Charizard ex", "set_code": "OBF", "collector_number": "125",
//!       "category": "Pokemon", "unlimited": false, "quantity": 3 }
//!   ]
//! }
//! ```
//!
//! `format_version` lets future versions of the app change the layout and
//! still read (or clearly reject) older files. Version 2 added `game` and
//! `sideboard` (left out when empty) and renamed `is_basic_energy` to
//! `unlimited`; version 1 files still load.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::deck::Deck;

/// The file format version this build writes.
pub const FORMAT_VERSION: u32 = 2;

/// Everything that can go wrong while saving or loading a deck.
#[derive(Debug)]
pub enum StorageError {
    Io(io::Error),
    /// The file isn't valid JSON, or isn't shaped like a deck.
    Json(serde_json::Error),
    /// The file was written by a newer version of the app.
    UnsupportedVersion(u32),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageError::Io(err) => write!(f, "file error: {}", err),
            StorageError::Json(err) => write!(f, "invalid deck file: {}", err),
            StorageError::UnsupportedVersion(v) => write!(
                f,
                "deck file uses format version {}, but this app only supports up to {}",
                v, FORMAT_VERSION
            ),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StorageError::Io(err) => Some(err),
            StorageError::Json(err) => Some(err),
            StorageError::UnsupportedVersion(_) => None,
        }
    }
}

impl From<io::Error> for StorageError {
    fn from(err: io::Error) -> Self {
        StorageError::Io(err)
    }
}

impl From<serde_json::Error> for StorageError {
    fn from(err: serde_json::Error) -> Self {
        StorageError::Json(err)
    }
}

/// On-disk wrapper that adds the format version around a `Deck`.
#[derive(Serialize)]
struct DeckFileRef<'a> {
    format_version: u32,
    #[serde(flatten)]
    deck: &'a Deck,
}

impl Deck {
    /// Serialises the deck to pretty-printed JSON.
    pub fn to_json(&self) -> String {
        let file = DeckFileRef { format_version: FORMAT_VERSION, deck: self };
        // Serialising plain strings, numbers and enums into a String can't fail.
        serde_json::to_string_pretty(&file).expect("deck serialisation cannot fail")
    }

    /// Reads a deck from JSON produced by `to_json`.
    pub fn from_json(json: &str) -> Result<Deck, StorageError> {
        // Check the version first, so a newer file gets a clear message
        // instead of a confusing "missing field" error.
        #[derive(Deserialize)]
        struct VersionOnly {
            format_version: u32,
        }
        let VersionOnly { format_version } = serde_json::from_str(json)?;
        if format_version > FORMAT_VERSION {
            return Err(StorageError::UnsupportedVersion(format_version));
        }
        // `Deck` ignores the extra `format_version` field.
        Ok(serde_json::from_str(json)?)
    }
}

/// Saves a deck to `path`, replacing any existing file.
///
/// Writes to a temporary file first and then renames it, so a crash mid-save
/// can't leave a half-written deck behind.
pub fn save_deck(deck: &Deck, path: &Path) -> Result<(), StorageError> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, deck.to_json())?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}

/// Loads a deck saved by `save_deck`.
pub fn load_deck(path: &Path) -> Result<Deck, StorageError> {
    let json = fs::read_to_string(path)?;
    Deck::from_json(&json)
}

/// A folder of saved decks, one `.json` file per deck.
pub struct DeckLibrary {
    dir: PathBuf,
}

/// A deck found in the library.
#[derive(Debug)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub deck: Deck,
}

/// Result of scanning the library folder.
#[derive(Debug, Default)]
pub struct LibraryListing {
    /// Decks that loaded fine, sorted by deck name.
    pub decks: Vec<LibraryEntry>,
    /// `.json` files that couldn't be read, so the GUI can warn about them.
    pub broken: Vec<(PathBuf, StorageError)>,
}

impl DeckLibrary {
    /// Opens (and creates, if needed) a library folder.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self, StorageError> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The file a deck with this name is saved to.
    ///
    /// Note: two names that differ only in characters that aren't allowed in
    /// file names (e.g. "A/B" and "A:B") map to the same file.
    pub fn path_for(&self, deck_name: &str) -> PathBuf {
        self.dir.join(format!("{}.json", file_stem_for(deck_name)))
    }

    /// Saves a deck into the library, replacing an earlier save of the same name.
    pub fn save(&self, deck: &Deck) -> Result<PathBuf, StorageError> {
        let path = self.path_for(&deck.name);
        save_deck(deck, &path)?;
        Ok(path)
    }

    /// Loads the deck with this name.
    pub fn load(&self, deck_name: &str) -> Result<Deck, StorageError> {
        load_deck(&self.path_for(deck_name))
    }

    /// Deletes the deck with this name.
    pub fn delete(&self, deck_name: &str) -> Result<(), StorageError> {
        fs::remove_file(self.path_for(deck_name))?;
        Ok(())
    }

    /// Loads every `.json` deck in the folder.
    pub fn list(&self) -> Result<LibraryListing, StorageError> {
        let mut listing = LibraryListing::default();
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            match load_deck(&path) {
                Ok(deck) => listing.decks.push(LibraryEntry { path, deck }),
                Err(err) => listing.broken.push((path, err)),
            }
        }
        listing.decks.sort_by_key(|e| e.deck.name.to_lowercase());
        Ok(listing)
    }
}

/// Turns a deck name into a safe file name (valid on Windows, macOS and Linux).
fn file_stem_for(deck_name: &str) -> String {
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];

    let cleaned: String = deck_name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    // Windows doesn't allow names ending in a dot or space.
    let cleaned = cleaned.trim().trim_end_matches('.').trim_end().to_string();

    if cleaned.is_empty() {
        "Untitled Deck".to_string()
    } else if RESERVED.contains(&cleaned.to_uppercase().as_str()) {
        format!("{}_", cleaned)
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{Card, CardCategory};

    /// A fresh, empty folder per test, so tests can run in parallel.
    fn temp_dir(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("listsmith_{}_{}", test, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_deck() -> Deck {
        let mut deck = Deck::new("Charizard / Pidgeot");
        deck.add_card(Card::new("Pidgey", "OBF", "162", CardCategory::Pokemon, false), 2);
        deck.add_card(Card::new("Charizard ex", "OBF", "125", CardCategory::Pokemon, false), 3);
        deck.add_card(Card::new("Basic {R} Energy", "SVE", "2", CardCategory::Energy, true), 8);
        deck.add_card(Card::new("Mystery", "XYZ", "1", CardCategory::Other("Custom".into()), false), 1);
        deck.add_sideboard_card(Card::new("Negate", "M20", "69", CardCategory::Other("Instant".into()), false), 2);
        deck
    }

    /// Everything about a deck, in order. (`Card`'s `==` ignores metadata.)
    fn snapshot(deck: &Deck) -> (String, Vec<(Card, CardCategory, bool, u32)>, Vec<(Card, u32)>) {
        let cards = deck
            .cards
            .iter()
            .map(|(c, q)| (c.clone(), c.category.clone(), c.unlimited, *q))
            .collect();
        let sideboard = deck.sideboard.iter().map(|(c, q)| (c.clone(), *q)).collect();
        (deck.name.clone(), cards, sideboard)
    }

    #[test]
    fn json_round_trip_keeps_everything_including_order() {
        let deck = sample_deck();
        let loaded = Deck::from_json(&deck.to_json()).unwrap();
        assert_eq!(snapshot(&deck), snapshot(&loaded));
        // Unlike the PTCGL export, JSON keeps custom `Other` labels.
        assert_eq!(loaded.cards.keys().last().unwrap().category, CardCategory::Other("Custom".into()));
    }

    #[test]
    fn json_layout_is_a_readable_list() {
        let json = sample_deck().to_json();
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["format_version"], FORMAT_VERSION);
        assert_eq!(value["game"], "Pokemon");
        assert_eq!(value["sideboard"][0]["name"], "Negate");
        // Decks without a sideboard (every Pokémon deck) leave the key out.
        let plain: serde_json::Value = serde_json::from_str(&Deck::new("P").to_json()).unwrap();
        assert!(plain.get("sideboard").is_none());
        assert_eq!(value["cards"][0]["name"], "Pidgey");
        assert_eq!(value["cards"][0]["quantity"], 2);
        assert_eq!(value["cards"][0]["category"], "Pokemon");
    }

    #[test]
    fn duplicate_and_zero_entries_are_normalised() {
        let json = r#"{ "format_version": 1, "name": "T", "cards": [
            { "name": "Iono", "set_code": "PAL", "collector_number": "185", "category": "Trainer", "is_basic_energy": false, "quantity": 2 },
            { "name": "Iono", "set_code": "PAL", "collector_number": "185", "category": "Trainer", "is_basic_energy": false, "quantity": 2 },
            { "name": "Arven", "set_code": "SVI", "collector_number": "166", "category": "Trainer", "is_basic_energy": false, "quantity": 0 }
        ]}"#;
        let deck = Deck::from_json(json).unwrap();
        assert_eq!(deck.cards.len(), 1);
        assert_eq!(deck.total_cards(), 4);
    }

    #[test]
    fn version_1_files_load_as_pokemon() {
        let json = r#"{ "format_version": 1, "name": "Old", "cards": [
            { "name": "Basic {R} Energy", "set_code": "SVE", "collector_number": "2", "category": "Energy", "is_basic_energy": true, "quantity": 8 }
        ]}"#;
        let deck = Deck::from_json(json).unwrap();
        assert_eq!(deck.game, crate::game::GameId::Pokemon);
        assert!(deck.cards.keys().next().unwrap().unlimited);
        assert!(deck.sideboard.is_empty());
    }

    #[test]
    fn rejects_newer_format_version() {
        let json = r#"{ "format_version": 99, "something_new": true }"#;
        assert!(matches!(Deck::from_json(json), Err(StorageError::UnsupportedVersion(99))));
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(Deck::from_json("not json"), Err(StorageError::Json(_))));
        assert!(matches!(Deck::from_json(r#"{ "name": "T" }"#), Err(StorageError::Json(_))));
    }

    #[test]
    fn save_and_load_file() {
        let dir = temp_dir("save_and_load_file");
        let path = dir.join("deck.json");
        save_deck(&sample_deck(), &path).unwrap();
        assert!(!dir.join("deck.json.tmp").exists());
        assert_eq!(snapshot(&load_deck(&path).unwrap()), snapshot(&sample_deck()));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn library_save_list_load_delete() {
        let dir = temp_dir("library");
        let library = DeckLibrary::open(&dir).unwrap();

        let mut other = Deck::new("Arceus");
        other.add_card(Card::new("Arceus V", "BRS", "122", CardCategory::Pokemon, false), 4);

        let path = library.save(&sample_deck()).unwrap();
        assert_eq!(path.file_name().unwrap(), "Charizard _ Pidgeot.json");
        library.save(&other).unwrap();
        fs::write(dir.join("broken.json"), "{ oops").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();

        let listing = library.list().unwrap();
        let names: Vec<_> = listing.decks.iter().map(|e| e.deck.name.as_str()).collect();
        assert_eq!(names, vec!["Arceus", "Charizard / Pidgeot"]);
        assert_eq!(listing.broken.len(), 1);

        assert_eq!(library.load("Arceus").unwrap().total_cards(), 4);
        library.delete("Arceus").unwrap();
        assert!(matches!(library.load("Arceus"), Err(StorageError::Io(_))));

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn resaving_replaces_the_old_file() {
        let dir = temp_dir("resave");
        let library = DeckLibrary::open(&dir).unwrap();
        let mut deck = sample_deck();
        library.save(&deck).unwrap();
        deck.add_card(Card::new("Pidgey", "OBF", "162", CardCategory::Pokemon, false), 1);
        library.save(&deck).unwrap();

        assert_eq!(library.list().unwrap().decks.len(), 1);
        assert_eq!(library.load(&deck.name).unwrap().total_cards(), 15);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_stem_for("Charizard / Pidgeot"), "Charizard _ Pidgeot");
        assert_eq!(file_stem_for(r#"a<b>c:d"e\f|g?h*i"#), "a_b_c_d_e_f_g_h_i");
        assert_eq!(file_stem_for("  Lugia...  "), "Lugia");
        assert_eq!(file_stem_for(""), "Untitled Deck");
        assert_eq!(file_stem_for("con"), "con_");
        assert_eq!(file_stem_for("Pokémon ex"), "Pokémon ex");
    }
}
