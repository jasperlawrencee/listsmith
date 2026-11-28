use indexmap::IndexMap;

use crate::card::Card;

/// Represents a Deck of cards, mapping each Card to its quantity.
///
/// `IndexMap` works like `HashMap` but remembers insertion order, so a deck
/// parsed from a decklist keeps the list's original card order (and exports
/// back out in that same order).
#[derive(Debug, Clone)]
pub struct Deck {
    pub name: String,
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
