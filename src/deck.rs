use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::card::Card;
use crate::game::GameId;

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
    #[serde(default)]
    pub game: GameId,
    #[serde(with = "cards_as_list")]
    pub cards: IndexMap<Card, u32>,
    /// Up to 15 extra cards swapped in between games of a match (MTG).
    /// Always empty for Pokémon, and left out of the JSON when empty.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty", with = "cards_as_list")]
    pub sideboard: IndexMap<Card, u32>,
}

impl Deck {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            game: GameId::default(),
            cards: IndexMap::new(),
            sideboard: IndexMap::new(),
        }
    }

    /// Adds a specified quantity of a card to the deck.
    /// A card that is already present keeps its original position.
    pub fn add_card(&mut self, card: Card, quantity: u32) {
        if quantity > 0 {
            *self.cards.entry(card).or_insert(0) += quantity;
        }
    }

    /// Same as `add_card`, for the sideboard.
    pub fn add_sideboard_card(&mut self, card: Card, quantity: u32) {
        if quantity > 0 {
            *self.sideboard.entry(card).or_insert(0) += quantity;
        }
    }

    /// Calculates the total number of cards in the main deck (sideboard not included).
    pub fn total_cards(&self) -> u32 {
        self.cards.values().sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::CardCategory;

    fn iono() -> Card {
        Card::new("Iono", "PAL", "185", CardCategory::Trainer, false)
    }
    fn arven() -> Card {
        Card::new("Arven", "SVI", "166", CardCategory::Trainer, false)
    }

    #[test]
    fn new_deck_is_empty() {
        let deck = Deck::new("Empty");
        assert_eq!(deck.name, "Empty");
        assert_eq!(deck.total_cards(), 0);
        assert!(deck.cards.is_empty());
    }

    #[test]
    fn adding_zero_does_nothing() {
        let mut deck = Deck::new("T");
        deck.add_card(iono(), 0);
        assert!(deck.cards.is_empty());
    }

    #[test]
    fn adding_again_merges_and_keeps_position() {
        let mut deck = Deck::new("T");
        deck.add_card(iono(), 2);
        deck.add_card(arven(), 4);
        deck.add_card(iono(), 2);

        let order: Vec<_> = deck.cards.iter().map(|(c, q)| (c.name.as_str(), *q)).collect();
        assert_eq!(order, vec![("Iono", 4), ("Arven", 4)]);
        assert_eq!(deck.total_cards(), 8);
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
