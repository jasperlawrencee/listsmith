//! Magic card data (`data/mtg_cards.json`), built from Scryfall's "Oracle cards"
//! bulk file: one entry per card, whatever its printings.
//!
//! In Magic, every card with the same name has the same rules text, and
//! legality belongs to the card, not the printing. So unlike Pokémon, a
//! name lookup is all the rules need.

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::carddb::normalize_name;

/// The 60-card formats Listsmith checks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MtgFormat {
    /// Only recent sets; older ones rotate out.
    #[default]
    Standard,
    /// Every set since Return to Ravnica (2012); never rotates.
    Pioneer,
}

impl MtgFormat {
    pub const ALL: [MtgFormat; 2] = [MtgFormat::Standard, MtgFormat::Pioneer];

    /// Scryfall's key in `legalities`.
    pub fn key(self) -> &'static str {
        match self {
            MtgFormat::Standard => "standard",
            MtgFormat::Pioneer => "pioneer",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            MtgFormat::Standard => "Standard",
            MtgFormat::Pioneer => "Pioneer",
        }
    }
}

/// One card (all its printings).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MtgCard {
    /// Full name; double-faced and split cards are "Front // Back".
    pub name: String,
    /// Main type of the front face: "Creature", "Land", "Instant", ...
    pub category: String,
    /// Status in each checked format ("legal", "banned", "restricted").
    /// Formats where the card isn't legal at all are left out.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub legality: BTreeMap<String, String>,
    /// "A deck can have any number of cards named …" (Relentless Rats).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any_number: bool,
    /// "A deck can have up to seven cards named …" (Seven Dwarves).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_copies: Option<u32>,
}

impl MtgCard {
    /// Copy limit, or `None` for no limit.
    pub fn copy_limit(&self) -> Option<u32> {
        if self.any_number { None } else { Some(self.max_copies.unwrap_or(4)) }
    }

    /// Converts one Scryfall card. Tokens, emblems and other non-deck objects give `None`.
    pub fn from_scryfall(card: ScryfallCard) -> Option<MtgCard> {
        const NOT_CARDS: [&str; 7] =
            ["token", "double_faced_token", "emblem", "art_series", "scheme", "planar", "vanguard"];
        if NOT_CARDS.contains(&card.layout.as_str()) {
            return None;
        }

        let type_line = card.type_line.as_deref().or(card.card_faces.first().and_then(|f| f.type_line.as_deref()));
        let text: String = card
            .oracle_text
            .iter()
            .chain(card.card_faces.iter().filter_map(|f| f.oracle_text.as_ref()))
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");

        Some(MtgCard {
            category: category(type_line.unwrap_or("")),
            legality: MtgFormat::ALL
                .iter()
                .filter_map(|f| card.legalities.get(f.key()).map(|s| (f.key().to_string(), s.clone())))
                .filter(|(_, status)| status != "not_legal")
                .collect(),
            any_number: text.contains("any number of cards named"),
            max_copies: up_to_copies(&text),
            name: card.name,
        })
    }
}

/// Main type of the front face. Land comes first so Dryad Arbor ("Land Creature") is a land.
fn category(type_line: &str) -> String {
    const TYPES: [&str; 9] =
        ["Land", "Creature", "Planeswalker", "Battle", "Instant", "Sorcery", "Artifact", "Enchantment", "Kindred"];
    let front = type_line.split(" // ").next().unwrap_or("");
    let types = front.split('—').next().unwrap_or("");
    TYPES
        .iter()
        .find(|t| types.split_whitespace().any(|w| w == **t))
        .map_or("Unknown", |t| t)
        .to_string()
}

/// "A deck can have up to seven cards named …" -> 7.
fn up_to_copies(text: &str) -> Option<u32> {
    const WORDS: [&str; 11] =
        ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let word = text.split("A deck can have up to ").nth(1)?.split_whitespace().next()?;
    WORDS.iter().position(|w| *w == word).map(|n| n as u32)
}

/// The fields Listsmith reads from a Scryfall card object; the rest are ignored.
#[derive(Debug, Deserialize)]
pub struct ScryfallCard {
    pub name: String,
    pub layout: String,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub card_faces: Vec<ScryfallFace>,
    #[serde(default)]
    pub legalities: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct ScryfallFace {
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct RawMtgDatabase {
    source: String,
    generated: String,
    cards: Vec<MtgCard>,
}

/// The Magic card data built into the library.
pub const MTG_BUNDLED_JSON: &str = include_str!("../data/mtg_cards.json");

static BUNDLED: OnceLock<MtgCardDb> = OnceLock::new();

/// Magic cards, looked up by name.
#[derive(Debug)]
pub struct MtgCardDb {
    pub source: String,
    /// When the data was downloaded (`YYYY-MM-DD`).
    pub generated: String,
    cards: Vec<MtgCard>,
    by_name: HashMap<String, usize>,
}

impl MtgCardDb {
    pub fn bundled() -> &'static MtgCardDb {
        BUNDLED.get_or_init(|| MtgCardDb::from_json(MTG_BUNDLED_JSON).expect("bundled data/mtg_cards.json is invalid"))
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let raw: RawMtgDatabase = serde_json::from_str(json)?;
        Ok(Self::from_cards(raw.source, raw.generated, raw.cards))
    }

    pub fn from_cards(source: String, generated: String, mut cards: Vec<MtgCard>) -> Self {
        cards.sort_by(|a, b| a.name.cmp(&b.name)); // stable file diffs between updates
        let mut by_name = HashMap::new();
        for (i, card) in cards.iter().enumerate() {
            by_name.entry(normalize_name(&card.name)).or_insert(i);
        }
        // Arena lists double-faced cards by their front face only.
        for (i, card) in cards.iter().enumerate() {
            if let Some((front, _)) = card.name.split_once(" // ") {
                by_name.entry(normalize_name(front)).or_insert(i);
            }
        }
        Self { source, generated, cards, by_name }
    }

    pub fn to_json(&self) -> String {
        let raw = RawMtgDatabase {
            source: self.source.clone(),
            generated: self.generated.clone(),
            cards: self.cards.clone(),
        };
        serde_json::to_string(&raw).expect("card data serialisation cannot fail") + "\n"
    }

    pub fn card(&self, name: &str) -> Option<&MtgCard> {
        self.by_name.get(&normalize_name(name)).map(|&i| &self.cards[i])
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scry(json: &str) -> Option<MtgCard> {
        MtgCard::from_scryfall(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn converts_scryfall_cards() {
        let rats = scry(r#"{ "name": "Relentless Rats", "layout": "normal", "type_line": "Creature — Rat",
            "oracle_text": "A deck can have any number of cards named Relentless Rats.",
            "legalities": { "standard": "not_legal", "pioneer": "not_legal", "modern": "legal" } }"#)
        .unwrap();
        assert_eq!(rats.category, "Creature");
        assert!(rats.legality.is_empty());
        assert_eq!(rats.copy_limit(), None);

        let fable = scry(r#"{ "name": "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki", "layout": "transform",
            "type_line": "Enchantment — Saga // Enchantment Creature — Goblin Shaman",
            "card_faces": [{ "oracle_text": "(As this Saga enters…)" }, { "oracle_text": "{1}, {T}: Create a token…" }],
            "legalities": { "standard": "not_legal", "pioneer": "legal" } }"#)
        .unwrap();
        assert_eq!(fable.category, "Enchantment");
        assert_eq!(fable.legality, BTreeMap::from([("pioneer".to_string(), "legal".to_string())]));
        assert_eq!(fable.copy_limit(), Some(4));

        let dwarves = scry(r#"{ "name": "Seven Dwarves", "layout": "normal", "type_line": "Creature — Dwarf",
            "oracle_text": "A deck can have up to seven cards named Seven Dwarves.", "legalities": {} }"#)
        .unwrap();
        assert_eq!(dwarves.copy_limit(), Some(7));

        assert_eq!(scry(r#"{ "name": "Goblin", "layout": "token", "type_line": "Token Creature — Goblin" }"#), None);
        assert_eq!(category("Land Creature — Forest Dryad"), "Land");
        assert_eq!(category("Artifact Creature — Golem"), "Creature");
    }

    #[test]
    fn finds_double_faced_cards_by_front_name() {
        let card = |name: &str| MtgCard {
            name: name.into(),
            category: "Creature".into(),
            legality: BTreeMap::new(),
            any_number: false,
            max_copies: None,
        };
        let db = MtgCardDb::from_cards("t".into(), "t".into(), vec![card("Fire // Ice"), card("Delver of Secrets // Insectile Aberration")]);
        assert_eq!(db.card("Fire // Ice").unwrap().name, "Fire // Ice");
        assert_eq!(db.card("delver of secrets").unwrap().name, "Delver of Secrets // Insectile Aberration");
        assert!(db.card("Insectile Aberration").is_none());
    }

    #[test]
    fn bundled_data_loads() {
        let db = MtgCardDb::bundled();
        assert!(db.len() > 20_000, "only {} cards", db.len());
        let bolt = db.card("Lightning Bolt").unwrap();
        assert_eq!(bolt.category, "Instant");
        assert_eq!(db.card("Island").unwrap().legality.get("standard").map(String::as_str), Some("legal"));
    }
}
