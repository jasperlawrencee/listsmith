use std::fmt;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

/// The broad category a card belongs to.
///
/// Pokémon TCG Live exports group cards under `Pokémon:`, `Trainer:` and `Energy:`
/// headers, so these three cover it. `Other` leaves room for future TCGs
/// (e.g. "Creature", "Spell", "Leader") without changing this enum.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardCategory {
    Pokemon,
    Trainer,
    Energy,
    Other(String),
}

impl fmt::Display for CardCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CardCategory::Pokemon => write!(f, "Pokémon"),
            CardCategory::Trainer => write!(f, "Trainer"),
            CardCategory::Energy => write!(f, "Energy"),
            CardCategory::Other(name) => write!(f, "{}", name),
        }
    }
}

/// Represents a single printing of a TCG card.
///
/// A card's *identity* is its printing: `name` + `set_code` + `collector_number`.
/// `category` and `unlimited` are descriptive metadata and deliberately
/// do NOT take part in equality or hashing (see the manual impls below), so the
/// same printing always maps to the same `HashMap` key even if two sources
/// disagree on its metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    pub set_code: String,
    pub collector_number: String,
    pub category: CardCategory,
    /// The copy limit doesn't apply (Pokémon Basic Energy, MTG basic lands).
    /// Saved decks from before multi-game support call it `is_basic_energy`.
    #[serde(alias = "is_basic_energy")]
    pub unlimited: bool,
}

impl Card {
    /// Constructor for creating a new Card cleanly.
    pub fn new(
        name: &str,
        set_code: &str,
        collector_number: &str,
        category: CardCategory,
        unlimited: bool,
    ) -> Self {
        Self {
            name: name.to_string(),
            set_code: set_code.to_string(),
            collector_number: collector_number.to_string(),
            category,
            unlimited,
        }
    }
}

impl PartialEq for Card {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && self.set_code == other.set_code
            && self.collector_number == other.collector_number
    }
}

impl Eq for Card {}

/// Must hash exactly the fields compared in `PartialEq`, or `HashMap` breaks.
impl Hash for Card {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
        self.set_code.hash(state);
        self.collector_number.hash(state);
    }
}

/// Implementing `Display` lets us format how a Card prints to the console cleanly.
impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({} {})", self.name, self.set_code, self.collector_number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn identity_ignores_metadata() {
        let a = Card::new("Basic Fire Energy", "SVE", "002", CardCategory::Energy, true);
        let b = Card::new("Basic Fire Energy", "SVE", "002", CardCategory::Other("?".into()), false);
        assert_eq!(a, b);

        let mut map = HashMap::new();
        *map.entry(a).or_insert(0) += 4;
        *map.entry(b).or_insert(0) += 4;
        assert_eq!(map.len(), 1);
        assert_eq!(map.values().sum::<u32>(), 8);
    }

    #[test]
    fn different_printings_are_different_cards() {
        let a = Card::new("Charizard ex", "OBF", "125", CardCategory::Pokemon, false);
        let b = Card::new("Charizard ex", "PAF", "54", CardCategory::Pokemon, false);
        assert_ne!(a, b);
    }
}
