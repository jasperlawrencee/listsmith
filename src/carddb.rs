//! Card metadata needed for legality checks (regulation marks, ACE SPEC,
//! Basic Pokémon...), which decklists themselves don't contain.
//!
//! The data comes from TCGdex and pokemontcg.io and is bundled into the
//! library from `data/cards.json`. Refresh it with `npm run update-cards`,
//! or at runtime with the `update` module (feature "update").

use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::date::Date;

/// One printing of a card, as stored in `data/cards.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRecord {
    /// Set code as used by Pokémon TCG Live (e.g. "MEG", "SVP").
    pub set: String,
    /// Collector number, without leading zeros.
    pub number: String,
    pub name: String,
    /// "Pokemon", "Trainer" or "Energy".
    pub category: String,
    /// Regulation mark letter, if the printing has one.
    pub mark: Option<String>,
    pub rarity: Option<String>,
    /// Pokémon only: "Basic", "Stage1", "Stage2".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Trainer only: "Item", "Supporter", "Stadium", "Tool".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainer_type: Option<String>,
    /// Pokémon only: HP, stage, attacks and abilities. Two printings with the
    /// same name and fingerprint are treated as functionally identical.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
}

impl CardRecord {
    pub fn is_pokemon(&self) -> bool {
        self.category == "Pokemon"
    }

    pub fn is_basic_pokemon(&self) -> bool {
        self.is_pokemon() && self.stage.as_deref() == Some("Basic")
    }

    pub fn is_ace_spec(&self) -> bool {
        self.rarity.as_deref().is_some_and(|r| r.to_ascii_uppercase().contains("ACE SPEC"))
    }

    pub fn mark_letter(&self) -> Option<char> {
        self.mark.as_deref().and_then(|m| m.chars().next())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetInfo {
    pub name: String,
    /// US release date, `YYYY-MM-DD`.
    pub release: Option<String>,
}

impl SetInfo {
    pub fn release_date(&self) -> Option<Date> {
        self.release.as_deref().and_then(Date::parse)
    }

    /// Promo and Energy "sets" aren't released as expansions, so the
    /// second-Friday rule doesn't apply to them.
    pub fn is_expansion(&self) -> bool {
        !(self.name.contains("Promo") || self.name.contains("Energy"))
    }
}

/// The JSON layout of `data/cards.json`.
#[derive(Serialize, Deserialize)]
struct RawDatabase {
    source: String,
    generated: String,
    sets: BTreeMap<String, SetInfo>,
    cards: Vec<CardRecord>,
}

/// The card data built into the library.
pub const BUNDLED_JSON: &str = include_str!("../data/cards.json");

/// Searchable collection of card printings.
#[derive(Debug)]
pub struct CardDatabase {
    /// Where the data came from.
    pub source: String,
    /// When the data was downloaded (`YYYY-MM-DD`).
    pub generated: String,
    sets: HashMap<String, SetInfo>,
    cards: Vec<CardRecord>,
    by_printing: HashMap<(String, String), usize>,
    by_name: HashMap<String, Vec<usize>>,
}

static BUNDLED: OnceLock<CardDatabase> = OnceLock::new();

impl CardDatabase {
    /// The card data built into the library (`data/cards.json`).
    pub fn bundled() -> &'static CardDatabase {
        BUNDLED.get_or_init(|| {
CardDatabase::from_json(BUNDLED_JSON).expect("bundled data/cards.json is invalid")
        })
    }

    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let raw: RawDatabase = serde_json::from_str(json)?;
        Ok(Self::from_parts(raw.source, raw.generated, raw.sets.into_iter().collect(), raw.cards))
    }

    /// Builds a database from already-loaded sets (keyed by set code) and cards.
    pub fn from_parts(
        source: String,
        generated: String,
        sets: HashMap<String, SetInfo>,
        cards: Vec<CardRecord>,
    ) -> Self {
        let mut db = CardDatabase {
            source,
            generated,
            sets: sets.into_iter().map(|(code, info)| (code.to_ascii_uppercase(), info)).collect(),
            cards,
            by_printing: HashMap::new(),
            by_name: HashMap::new(),
        };
        for (i, card) in db.cards.iter().enumerate() {
            db.by_printing
                .entry((card.set.to_ascii_uppercase(), normalize_number(&card.number)))
                .or_insert(i);
            db.by_name.entry(normalize_name(&card.name)).or_default().push(i);
        }
        db
    }

    /// Serialises the database in the `data/cards.json` layout (sets sorted by code).
    pub fn to_json(&self) -> String {
        let raw = RawDatabase {
            source: self.source.clone(),
            generated: self.generated.clone(),
            sets: self.sets.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            cards: self.cards.clone(),
        };
        serde_json::to_string(&raw).expect("card data serialisation cannot fail") + "
"
    }

    pub fn cards(&self) -> &[CardRecord] {
        &self.cards
    }

    /// All sets, keyed by code.
    pub fn sets(&self) -> impl Iterator<Item = (&str, &SetInfo)> {
        self.sets.iter().map(|(k, v)| (k.as_str(), v))
    }

    /// The most recently released set (by release date).
    pub fn newest_set(&self) -> Option<(&str, &SetInfo)> {
        self.sets().filter(|(_, s)| s.release_date().is_some()).max_by_key(|(_, s)| s.release_date())
    }

    /// Finds an exact printing. Set codes are case-insensitive and
    /// collector numbers ignore leading zeros ("MEW 004" == "MEW 4").
    pub fn printing(&self, set_code: &str, number: &str) -> Option<&CardRecord> {
        let set = set_code.to_ascii_uppercase();
        let number = normalize_number(number);
        if let Some(&i) = self.by_printing.get(&(set.clone(), number.clone())) {
            return Some(&self.cards[i]);
        }
        // Sword & Shield promos are numbered "SWSH020"; accept a bare "20" too.
        if set == "PR-SW" && number.bytes().all(|b| b.is_ascii_digit()) {
            return self.by_printing.get(&(set, format!("SWSH{}", number))).map(|&i| &self.cards[i]);
        }
        None
    }

    /// Every printing with this name.
    pub fn named<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a CardRecord> + 'a {
        self.by_name
            .get(&normalize_name(name))
            .into_iter()
            .flatten()
            .map(move |&i| &self.cards[i])
    }

    /// Printings that count as the same card for the reprint rule (Handbook 4.1.3):
    /// same name and category and, for Pokémon, the same fingerprint. Includes `record` itself.
    pub fn reprints<'a>(&'a self, record: &'a CardRecord) -> impl Iterator<Item = &'a CardRecord> + 'a {
        self.named(&record.name).filter(move |r| {
            r.category == record.category && (!record.is_pokemon() || r.fingerprint == record.fingerprint)
        })
    }

    pub fn set(&self, code: &str) -> Option<&SetInfo> {
        self.sets.get(&code.to_ascii_uppercase())
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

/// "004" -> "4", "TG05" -> "TG5", "swsh020" -> "SWSH20": upper-case, with
/// leading zeros dropped from the digits after an optional letter prefix.
/// Must match `normNumber` in `tools/update-card-data.mjs`.
pub fn normalize_number(number: &str) -> String {
    let n = number.trim().to_ascii_uppercase();
    let prefix_len = n.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (prefix, digits) = n.split_at(prefix_len);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return n;
    }
    let stripped = digits.trim_start_matches('0');
    format!("{}{}", prefix, if stripped.is_empty() { "0" } else { stripped })
}

/// Names are compared case-insensitively, treating curly and straight
/// apostrophes as the same ("Boss’s Orders" == "Boss's Orders").
pub fn normalize_name(name: &str) -> String {
    name.trim().replace(['\u{2019}', '\u{2018}'], "'").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_data_loads_and_has_current_sets() {
        let db = CardDatabase::bundled();
        assert!(db.len() > 4000, "only {} cards", db.len());
        for code in ["SVI", "TEF", "MEG", "PFL", "ASC", "SVE", "MEE", "SVP", "MEP"] {
            assert!(db.set(code).is_some(), "set {} missing", code);
        }
    }

    #[test]
    fn looks_up_printings_ignoring_leading_zeros_and_case() {
        let db = CardDatabase::bundled();
        let catcher = db.printing("tef", "0157").unwrap();
        assert_eq!(catcher.name, "Prime Catcher");
        assert!(catcher.is_ace_spec());
        assert_eq!(catcher.mark_letter(), Some('H'));
    }

    #[test]
    fn finds_all_printings_by_name() {
        let db = CardDatabase::bundled();
        let marks: Vec<_> = db.named("ULTRA BALL").filter_map(|c| c.mark_letter()).collect();
        assert!(marks.contains(&'G') && marks.contains(&'I'));
        assert!(db.named("Boss’s Orders").count() > 0, "curly apostrophe should match");
    }

    #[test]
    fn reprints_match_name_and_text() {
        let db = CardDatabase::bundled();
        let ball = db.printing("MEG", "131").unwrap();
        let prints: Vec<_> = db.reprints(ball).collect();
        assert!(prints.len() > 1 && prints.iter().all(|r| r.name == "Ultra Ball"));
        assert!(prints.iter().any(|r| r.set == "SVI"));
    }

    #[test]
    fn number_normalisation() {
        assert_eq!(normalize_number("004"), "4");
        assert_eq!(normalize_number("000"), "0");
        assert_eq!(normalize_number("tg05"), "TG5");
        assert_eq!(normalize_number("SWSH020"), "SWSH20");
        assert_eq!(normalize_number("SV111"), "SV111");
        assert_eq!(normalize_number("1a"), "1A"); // not prefix+digits: left as is
    }
}
