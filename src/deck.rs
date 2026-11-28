use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::card::Card;

/// Represents a Deck of cards, mapping each Card to its quantity.
///
/// `IndexMap` works like `HashMap` but remembers insertion order, so a deck
/// parsed from a decklist keeps the list's original card order (and exports
/// back out in that same order).
///
/// In JSON the cards are stored as an ordered list (see `cards_as_list`),
/// because JSON object keys must be strings and `Card` is a struct.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deck {
    pub name: String,
    #[serde(with = "cards_as_list")]
    pub cards: IndexMap<Card, u32>,
}

impl Deck {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            cards: IndexMap::new(),
        }
    }

    /// Adds a specified quantity of a card to the deck.
    /// A card that is already present keeps its original position.
    pub fn add_card(&mut self, card: Card, quantity: u32) {
        if quantity > 0 {
            *self.cards.entry(card).or_insert(0) += quantity;
        }
    }

    /// Calculates the total number of cards in the deck.
    pub fn total_cards(&self) -> u32 {
        self.cards.values().sum()
    }
}

/// Serialises `IndexMap<Card, u32>` as a list of
/// `{ "name": .., "set_code": .., ..., "quantity": 3 }` entries, in deck order.
mod cards_as_list {
    use indexmap::IndexMap;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::card::Card;

    #[derive(Serialize)]
    struct EntryRef<'a> {
        #[serde(flatten)]
        card: &'a Card,
        quantity: u32,
    }

    #[derive(Deserialize)]
    struct Entry {
        #[serde(flatten)]
        card: Card,
        quantity: u32,
    }

    pub fn serialize<S: Serializer>(cards: &IndexMap<Card, u32>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(cards.iter().map(|(card, &quantity)| EntryRef { card, quantity }))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<IndexMap<Card, u32>, D::Error> {
        let mut cards = IndexMap::new();
        // Same rules as `Deck::add_card`: duplicates merge, zero quantities are dropped.
        for Entry { card, quantity } in Vec::<Entry>::deserialize(d)? {
            if quantity > 0 {
                *cards.entry(card).or_insert(0) += quantity;
            }
        }
        Ok(cards)
    }
}
